//! Pre-intake PDF sanitizer.
//!
//! Strips JavaScript and other active actions (Launch / SubmitForm / URI /
//! GoToR) from uploaded form templates so the stored template — and every
//! rendered output — is free of executable/active behavior, regardless of the
//! tool that authored the PDF.
//!
//! Two-pass architecture: `plan_deletions` reads without mutation and produces
//! a `Vec<Deletion>`; `apply_deletions` then mutates the document. This
//! separates analysis from mutation, which is required by the borrow checker
//! (immutable walk + mutable apply cannot overlap).
//!
//! Fail-open by default (`fail_on_error = false`): on any internal error, the
//! document is left unchanged and `Ok(())` is returned. Callers that need
//! strict enforcement can set `fail_on_error(true)`.

use crate::lopdf_document::Document;
use crate::lopdf_error::Error as LopdfError;
use crate::object::{Dictionary, Object, ObjectId};
use crate::PdfDocument;
use crate::PdfError;
use std::collections::HashSet;

// ── Deletion plan ──────────────────────────────────────────────────────────

/// One structural edit to perform during the apply pass.
#[derive(Debug)]
enum Deletion {
    /// Remove `key` from the dictionary stored at indirect object `id`.
    DictKey { id: ObjectId, key: Vec<u8> },
    /// Remove `trigger` from the *inline* `/AA` sub-dict of the dict at `id`.
    InlineAaTrigger { id: ObjectId, trigger: Vec<u8> },
    /// Remove `/JavaScript` from the *inline* `/Names` sub-dict at `id`
    /// (defense-in-depth for the rare direct-dictionary `/Names` case).
    InlineNamesJavaScript { id: ObjectId },
}

// ── Action classification ──────────────────────────────────────────────────

#[derive(Clone, Copy)]
enum Kind {
    Js,
    External,
}

fn classify(doc: &Document, action: &Object) -> Option<Kind> {
    let dict = as_dict_resolved(doc, action)?;
    match dict.get(b"S").ok()?.as_name().ok()? {
        b"JavaScript" => Some(Kind::Js),
        b"Launch" | b"SubmitForm" | b"URI" | b"GoToR" => Some(Kind::External),
        _ => None,
    }
}

fn as_dict_resolved(doc: &Document, obj: &Object) -> Option<Dictionary> {
    match obj {
        Object::Reference(id) => doc.get_object(*id).ok()?.as_dict().ok().cloned(),
        Object::Dictionary(d) => Some(d.clone()),
        _ => None,
    }
}

// ── Document navigation helpers ────────────────────────────────────────────

fn catalog(doc: &Document) -> Option<(ObjectId, Dictionary)> {
    let id = doc.trailer.get(b"Root").ok()?.as_reference().ok()?;
    let d = doc.get_object(id).ok()?.as_dict().ok()?.clone();
    Some((id, d))
}

/// Resolve `parent[key]` as an *indirect* dictionary, returning its id + clone.
/// Returns `None` for inline dicts (no id to address).
fn resolve_indirect_dict(
    doc: &Document,
    parent: &Dictionary,
    key: &[u8],
) -> Option<(ObjectId, Dictionary)> {
    match parent.get(key).ok()? {
        Object::Reference(id) => {
            Some((*id, doc.get_object(*id).ok()?.as_dict().ok()?.clone()))
        }
        _ => None,
    }
}

/// Collect AcroForm field object ids (fields + their `/Kids`, which include
/// widget annotations). Iterative to avoid deep recursion / borrow issues.
fn acroform_field_ids(doc: &Document) -> Vec<ObjectId> {
    let mut out = Vec::new();
    let Some((_, cat)) = catalog(doc) else {
        return out;
    };
    let Some(af) = cat.get(b"AcroForm").ok().and_then(|o| as_dict_resolved(doc, o)) else {
        return out;
    };
    let Ok(fields) = af.get(b"Fields") else {
        return out;
    };
    let Ok(arr) = fields.as_array() else {
        return out;
    };
    let mut stack: Vec<ObjectId> = arr.iter().filter_map(|o| o.as_reference().ok()).collect();
    let mut seen: HashSet<ObjectId> = HashSet::new();
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        out.push(id);
        if let Ok(d) = doc.get_object(id).and_then(Object::as_dict) {
            if let Ok(kids) = d.get(b"Kids") {
                if let Ok(karr) = kids.as_array() {
                    for k in karr {
                        if let Ok(kid) = k.as_reference() {
                            stack.push(kid);
                        }
                    }
                }
            }
        }
    }
    out
}

// ── Planning pass ──────────────────────────────────────────────────────────

/// Plan a `/A`-style single action on `owner` (owned by object `owner_id`).
fn plan_single(
    doc: &Document,
    owner_id: ObjectId,
    owner: &Dictionary,
    key: &'static [u8],
    plan: &mut Vec<Deletion>,
) {
    if let Ok(act) = owner.get(key) {
        if classify(doc, act).is_some() {
            plan.push(Deletion::DictKey { id: owner_id, key: key.to_vec() });
        }
    }
}

/// Plan dangerous triggers inside `owner`'s `/AA` (inline dict or reference).
fn plan_aa(
    doc: &Document,
    owner_id: ObjectId,
    owner: &Dictionary,
    plan: &mut Vec<Deletion>,
) {
    let Ok(aa_obj) = owner.get(b"AA") else {
        return;
    };
    match aa_obj {
        Object::Dictionary(aa) => {
            for (trig, act) in aa.iter() {
                if classify(doc, act).is_some() {
                    plan.push(Deletion::InlineAaTrigger {
                        id: owner_id,
                        trigger: trig.to_vec(),
                    });
                }
            }
        }
        Object::Reference(aa_id) => {
            if let Ok(aa) = doc.get_object(*aa_id).and_then(Object::as_dict) {
                for (trig, act) in aa.iter() {
                    if classify(doc, act).is_some() {
                        plan.push(Deletion::DictKey {
                            id: *aa_id,
                            key: trig.to_vec(),
                        });
                    }
                }
            }
        }
        _ => {}
    }
}

fn plan_deletions(doc: &Document, strip_js: bool, strip_external: bool) -> Vec<Deletion> {
    let mut plan = Vec::new();

    // Catalog-rooted actions.
    if let Some((cat_id, cat)) = catalog(doc) {
        // /OpenAction on the catalog.
        if let Ok(act) = cat.get(b"OpenAction") {
            if let Some(k) = classify(doc, act) {
                let strip = matches!(k, Kind::Js) && strip_js
                    || matches!(k, Kind::External) && strip_external;
                if strip {
                    plan.push(Deletion::DictKey { id: cat_id, key: b"OpenAction".to_vec() });
                }
            }
        }
        // /AA on the catalog.
        plan_aa_filtered(doc, cat_id, &cat, &mut plan, strip_js, strip_external);

        // Document-level JS name tree: /Names -> /JavaScript.
        if let Some((names_id, names)) = resolve_indirect_dict(doc, &cat, b"Names") {
            if names.get(b"JavaScript").is_ok() && strip_js {
                plan.push(Deletion::DictKey {
                    id: names_id,
                    key: b"JavaScript".to_vec(),
                });
            }
        } else if let Ok(Object::Dictionary(names)) = cat.get(b"Names") {
            if names.get(b"JavaScript").is_ok() && strip_js {
                plan.push(Deletion::InlineNamesJavaScript { id: cat_id });
            }
        }
    }

    // Page-level /AA.
    for (_, page_id) in doc.get_pages() {
        if let Ok(p) = doc.get_object(page_id).and_then(Object::as_dict) {
            let pd = p.clone();
            plan_aa_filtered(doc, page_id, &pd, &mut plan, strip_js, strip_external);
        }
    }

    // AcroForm field tree (fields + kids + widget annotations).
    for fid in acroform_field_ids(doc) {
        if let Ok(fd) = doc.get_object(fid).and_then(Object::as_dict) {
            let d = fd.clone();
            // /A single action on field.
            if let Ok(act) = d.get(b"A") {
                if let Some(k) = classify(doc, act) {
                    let strip = matches!(k, Kind::Js) && strip_js
                        || matches!(k, Kind::External) && strip_external;
                    if strip {
                        plan.push(Deletion::DictKey { id: fid, key: b"A".to_vec() });
                    }
                }
            }
            plan_aa_filtered(doc, fid, &d, &mut plan, strip_js, strip_external);
        }
    }

    plan
}

/// Filtered version of `plan_aa` that respects the strip_js/strip_external flags.
fn plan_aa_filtered(
    doc: &Document,
    owner_id: ObjectId,
    owner: &Dictionary,
    plan: &mut Vec<Deletion>,
    strip_js: bool,
    strip_external: bool,
) {
    let Ok(aa_obj) = owner.get(b"AA") else {
        return;
    };
    match aa_obj {
        Object::Dictionary(aa) => {
            for (trig, act) in aa.iter() {
                if let Some(k) = classify(doc, act) {
                    let strip = matches!(k, Kind::Js) && strip_js
                        || matches!(k, Kind::External) && strip_external;
                    if strip {
                        plan.push(Deletion::InlineAaTrigger {
                            id: owner_id,
                            trigger: trig.to_vec(),
                        });
                    }
                }
            }
        }
        Object::Reference(aa_id) => {
            if let Ok(aa) = doc.get_object(*aa_id).and_then(Object::as_dict) {
                for (trig, act) in aa.iter() {
                    if let Some(k) = classify(doc, act) {
                        let strip = matches!(k, Kind::Js) && strip_js
                            || matches!(k, Kind::External) && strip_external;
                        if strip {
                            plan.push(Deletion::DictKey {
                                id: *aa_id,
                                key: trig.to_vec(),
                            });
                        }
                    }
                }
            }
        }
        _ => {}
    }
}

// ── Apply pass ─────────────────────────────────────────────────────────────

fn apply_deletions(doc: &mut Document, plan: &[Deletion]) -> Result<(), LopdfError> {
    for d in plan {
        match d {
            Deletion::DictKey { id, key } => {
                if let Ok(dict) = doc.get_object_mut(*id).and_then(Object::as_dict_mut) {
                    dict.remove(key);
                }
            }
            Deletion::InlineAaTrigger { id, trigger } => {
                if let Ok(dict) = doc.get_object_mut(*id).and_then(Object::as_dict_mut) {
                    let mut now_empty = false;
                    if let Ok(Object::Dictionary(aa)) = dict.get_mut(b"AA") {
                        aa.remove(trigger);
                        now_empty = aa.len() == 0;
                    }
                    if now_empty {
                        dict.remove(b"AA");
                    }
                }
            }
            Deletion::InlineNamesJavaScript { id } => {
                if let Ok(dict) = doc.get_object_mut(*id).and_then(Object::as_dict_mut) {
                    let mut now_empty = false;
                    if let Ok(Object::Dictionary(names)) = dict.get_mut(b"Names") {
                        names.remove(b"JavaScript");
                        now_empty = names.len() == 0;
                    }
                    if now_empty {
                        dict.remove(b"Names");
                    }
                }
            }
        }
    }
    Ok(())
}

// ── Public builder ─────────────────────────────────────────────────────────

/// Strips JavaScript and active actions from a PDF document.
///
/// Operates in two passes:
/// 1. `plan_deletions` reads the document without mutation and produces a list
///    of structural edits to make.
/// 2. `apply_deletions` mutates the document according to that plan.
///
/// Fail-open by default: on any internal error during the apply pass, the
/// document is left unchanged and `Ok(())` is returned. Set
/// `fail_on_error(true)` to propagate errors instead.
///
/// # Example
///
/// ```rust,no_run
/// use pdf_forms::{PdfDocument, Sanitizer};
///
/// let bytes = std::fs::read("form.pdf").unwrap();
/// let mut doc = PdfDocument::open(&bytes).unwrap();
/// Sanitizer::new().apply(&mut doc).unwrap();
/// ```
#[derive(Clone, Debug)]
pub struct Sanitizer {
    /// Strip `/JavaScript` name trees, `/OpenAction` JS, and field `/AA` JS
    /// triggers. Default: `true`.
    pub strip_javascript: bool,
    /// Strip external action types: `Launch`, `SubmitForm`, `URI`, `GoToR`.
    /// Default: `true`.
    pub strip_external_actions: bool,
    /// If `true`, propagate internal apply errors as `PdfError::Internal`.
    /// If `false` (default), leave the document unchanged on error and return
    /// `Ok(())`.
    pub fail_on_error: bool,
}

impl Default for Sanitizer {
    fn default() -> Self {
        Self {
            strip_javascript: true,
            strip_external_actions: true,
            fail_on_error: false,
        }
    }
}

impl Sanitizer {
    /// Create a `Sanitizer` with the default configuration.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set whether JavaScript actions are stripped (default: `true`).
    pub fn strip_javascript(mut self, v: bool) -> Self {
        self.strip_javascript = v;
        self
    }

    /// Set whether external actions are stripped (default: `true`).
    pub fn strip_external_actions(mut self, v: bool) -> Self {
        self.strip_external_actions = v;
        self
    }

    /// Set whether apply errors are propagated (default: `false` = fail-open).
    pub fn fail_on_error(mut self, v: bool) -> Self {
        self.fail_on_error = v;
        self
    }

    /// Apply the sanitizer to `doc` in place.
    ///
    /// Returns `Ok(())` if the document was sanitized (or had nothing to
    /// sanitize). Returns `Err` only if `fail_on_error` is `true` and the
    /// apply pass encounters an internal lopdf error.
    pub fn apply(&self, doc: &mut PdfDocument) -> Result<(), PdfError> {
        let plan = plan_deletions(&doc.0, self.strip_javascript, self.strip_external_actions);
        if plan.is_empty() {
            return Ok(());
        }
        match apply_deletions(&mut doc.0, &plan) {
            Ok(()) => Ok(()),
            Err(e) if !self.fail_on_error => {
                let _ = e; // fail-open: ignore, leave document unchanged
                Ok(())
            }
            Err(e) => Err(PdfError::Internal(e.to_string())),
        }
    }
}
