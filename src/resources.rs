use std::collections::HashMap;

use crate::lopdf_document::Document;
use crate::object::{Dictionary, Object, ObjectId, Stream};
use crate::PdfError;

// ---------------------------------------------------------------------------
// XObject registration
// ---------------------------------------------------------------------------

/// Register an XObject under `/Resources/XObject/<name>` on a page.
///
/// Handles both inline and indirect-reference Resources and XObject sub-dicts.
/// Creates missing dicts rather than erroring.
pub(crate) fn upsert_xobject_in_page(
    doc: &mut Document,
    page_id: ObjectId,
    name: &[u8],
    xobj_id: ObjectId,
) -> Result<(), PdfError> {
    upsert_in_resources(doc, page_id, b"XObject", name, xobj_id)
}

/// Register a font under `/Resources/Font/<name>` on a page.
pub(crate) fn upsert_font_in_page(
    doc: &mut Document,
    page_id: ObjectId,
    name: &[u8],
    font_id: ObjectId,
) -> Result<(), PdfError> {
    upsert_in_resources(doc, page_id, b"Font", name, font_id)
}

/// Register `obj_id` under `/Resources/<sub_dict_key>/<name>` on `page_id`.
///
/// Both the page `/Resources` entry and the named sub-dict may each be stored
/// as an inline `Dictionary` or as an `Object::Reference`. We resolve both
/// layers correctly so entries are never dropped into a stale clone.
fn upsert_in_resources(
    doc: &mut Document,
    page_id: ObjectId,
    sub_dict_key: &[u8],
    name: &[u8],
    obj_id: ObjectId,
) -> Result<(), PdfError> {
    // ---- Phase 1: classify how Resources is stored (read-only borrow) ----
    let res_kind = classify_resources(doc, page_id)?;

    // ---- Phase 2: if Resources is entirely missing, create it inline ----
    if matches!(res_kind, ResourcesKind::Missing) {
        let page = doc
            .get_object_mut(page_id)
            .and_then(Object::as_dict_mut)
            .map_err(|e| PdfError::Internal(e.to_string()))?;
        page.set(b"Resources".to_vec(), Object::Dictionary(Dictionary::new()));
    }

    // ---- Phase 3: re-classify after possible creation ----
    let res_kind = classify_resources(doc, page_id)?;

    // ---- Phase 4: classify the sub-dict (read-only borrow) ----
    let sub_kind = classify_sub_dict(doc, page_id, &res_kind, sub_dict_key)?;

    // ---- Phase 5: insert the reference into the correct sub-dict ----
    match sub_kind {
        SubDictKind::Indirect(sub_id) => {
            // Sub-dict is an independent object; mutate it directly.
            let sub = doc
                .get_object_mut(sub_id)
                .and_then(Object::as_dict_mut)
                .map_err(|e| PdfError::Internal(e.to_string()))?;
            sub.set(name.to_vec(), Object::Reference(obj_id));
        }

        SubDictKind::Inline | SubDictKind::Missing => {
            match &res_kind {
                ResourcesKind::Indirect(res_id) => {
                    let res_id = *res_id;

                    // Ensure the sub-dict exists inline inside the resources object.
                    {
                        let res = doc
                            .get_object_mut(res_id)
                            .and_then(Object::as_dict_mut)
                            .map_err(|e| PdfError::Internal(e.to_string()))?;
                        if !res.has(sub_dict_key) {
                            res.set(
                                sub_dict_key.to_vec(),
                                Object::Dictionary(Dictionary::new()),
                            );
                        }
                    }

                    // Re-check whether the sub-dict became an indirect ref
                    // (e.g. another code path may have stored it that way).
                    let sub_is_ref = {
                        let res = doc
                            .get_object(res_id)
                            .and_then(Object::as_dict)
                            .map_err(|e| PdfError::Internal(e.to_string()))?;
                        matches!(res.get(sub_dict_key), Ok(Object::Reference(_)))
                    };

                    if sub_is_ref {
                        let sub_ref_id = doc
                            .get_object(res_id)
                            .and_then(Object::as_dict)
                            .map_err(|e| PdfError::Internal(e.to_string()))?
                            .get(sub_dict_key)
                            .and_then(Object::as_reference)
                            .map_err(|e| PdfError::Internal(e.to_string()))?;
                        let sub = doc
                            .get_object_mut(sub_ref_id)
                            .and_then(Object::as_dict_mut)
                            .map_err(|e| PdfError::Internal(e.to_string()))?;
                        sub.set(name.to_vec(), Object::Reference(obj_id));
                    } else {
                        let res = doc
                            .get_object_mut(res_id)
                            .and_then(Object::as_dict_mut)
                            .map_err(|e| PdfError::Internal(e.to_string()))?;
                        let sub = res
                            .get_mut(sub_dict_key)
                            .and_then(Object::as_dict_mut)
                            .map_err(|e| PdfError::Internal(e.to_string()))?;
                        sub.set(name.to_vec(), Object::Reference(obj_id));
                    }
                }

                ResourcesKind::Inline | ResourcesKind::Missing => {
                    let page = doc
                        .get_object_mut(page_id)
                        .and_then(Object::as_dict_mut)
                        .map_err(|e| PdfError::Internal(e.to_string()))?;
                    let res = page
                        .get_mut(b"Resources")
                        .and_then(Object::as_dict_mut)
                        .map_err(|e| PdfError::Internal(e.to_string()))?;
                    if !res.has(sub_dict_key) {
                        res.set(sub_dict_key.to_vec(), Object::Dictionary(Dictionary::new()));
                    }
                    let sub = res
                        .get_mut(sub_dict_key)
                        .and_then(Object::as_dict_mut)
                        .map_err(|e| PdfError::Internal(e.to_string()))?;
                    sub.set(name.to_vec(), Object::Reference(obj_id));
                }
            }
        }
    }

    Ok(())
}

#[derive(Clone)]
enum ResourcesKind {
    Indirect(ObjectId),
    Inline,
    Missing,
}

#[derive(Clone)]
enum SubDictKind {
    Indirect(ObjectId),
    Inline,
    Missing,
}

fn classify_resources(doc: &Document, page_id: ObjectId) -> Result<ResourcesKind, PdfError> {
    let page = doc
        .get_object(page_id)
        .and_then(Object::as_dict)
        .map_err(|e| PdfError::Internal(e.to_string()))?;
    Ok(match page.get(b"Resources") {
        Ok(Object::Reference(id)) => ResourcesKind::Indirect(*id),
        Ok(_) => ResourcesKind::Inline,
        Err(_) => ResourcesKind::Missing,
    })
}

fn classify_sub_dict(
    doc: &Document,
    page_id: ObjectId,
    res_kind: &ResourcesKind,
    key: &[u8],
) -> Result<SubDictKind, PdfError> {
    let res: &Dictionary = match res_kind {
        ResourcesKind::Indirect(id) => doc
            .get_object(*id)
            .and_then(Object::as_dict)
            .map_err(|e| PdfError::Internal(e.to_string()))?,
        ResourcesKind::Inline => {
            let page = doc
                .get_object(page_id)
                .and_then(Object::as_dict)
                .map_err(|e| PdfError::Internal(e.to_string()))?;
            page.get(b"Resources")
                .and_then(Object::as_dict)
                .map_err(|e| PdfError::Internal(e.to_string()))?
        }
        ResourcesKind::Missing => return Ok(SubDictKind::Missing),
    };
    Ok(match res.get(key) {
        Ok(Object::Reference(id)) => SubDictKind::Indirect(*id),
        Ok(_) => SubDictKind::Inline,
        Err(_) => SubDictKind::Missing,
    })
}

// ---------------------------------------------------------------------------
// Cross-document object import (used by OverlayComposite)
// ---------------------------------------------------------------------------

/// Import `obj` from `from_doc` into `into_doc`, remapping all object IDs.
///
/// Shared indirect objects are imported exactly once (`visited` cache).
/// Cycle-safe: reserves a `Null` placeholder before recursing, so cyclic
/// graphs (e.g. `Page → Parent → Kids → Page`) do not infinite-loop.
pub(crate) fn import_object(
    into_doc: &mut Document,
    from_doc: &Document,
    obj: &Object,
    visited: &mut HashMap<ObjectId, ObjectId>,
) -> Result<ObjectId, PdfError> {
    let (orig_id_opt, resolved) = from_doc
        .dereference(obj)
        .map_err(|e| PdfError::Internal(e.to_string()))?;

    if let Some(orig_id) = orig_id_opt {
        if let Some(&existing) = visited.get(&orig_id) {
            return Ok(existing);
        }
    }

    // Reserve a fresh ID and insert a Null placeholder BEFORE recursing so
    // cycles don't produce unbounded recursion.
    let new_id = into_doc.new_object_id();
    into_doc.objects.insert(new_id, Object::Null);
    if let Some(orig_id) = orig_id_opt {
        visited.insert(orig_id, new_id);
    }

    let cloned = clone_remapping_refs(into_doc, from_doc, resolved, visited)?;
    into_doc.objects.insert(new_id, cloned);
    Ok(new_id)
}

/// Deep-clone `obj` while remapping every `Object::Reference` from
/// `from_doc`'s ID space into fresh IDs in `into_doc`.
pub(crate) fn clone_remapping_refs(
    into_doc: &mut Document,
    from_doc: &Document,
    obj: &Object,
    visited: &mut HashMap<ObjectId, ObjectId>,
) -> Result<Object, PdfError> {
    Ok(match obj {
        Object::Reference(_) => {
            let new_id = import_object(into_doc, from_doc, obj, visited)?;
            Object::Reference(new_id)
        }
        Object::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for it in items {
                out.push(clone_remapping_refs(into_doc, from_doc, it, visited)?);
            }
            Object::Array(out)
        }
        Object::Dictionary(d) => {
            let mut out = Dictionary::new();
            for (k, v) in d.iter() {
                out.set(
                    k.to_vec(),
                    clone_remapping_refs(into_doc, from_doc, v, visited)?,
                );
            }
            Object::Dictionary(out)
        }
        Object::Stream(s) => {
            let mut new_dict = Dictionary::new();
            for (k, v) in s.dict.iter() {
                new_dict.set(
                    k.to_vec(),
                    clone_remapping_refs(into_doc, from_doc, v, visited)?,
                );
            }
            let mut new_stream = Stream::new(new_dict, s.content.clone());
            // Preserve the flag so downstream serialization doesn't re-encode
            // an already-compressed stream.
            new_stream.allows_compression = s.allows_compression;
            Object::Stream(new_stream)
        }
        other => other.clone(),
    })
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::lopdf_document::Document;
    use crate::object::{Object, StringFormat};

    fn minimal_page_doc() -> (Document, ObjectId) {
        let mut doc = Document::with_version("1.4");
        let pages_id = doc.new_object_id();
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![
                Object::Integer(0), Object::Integer(0),
                Object::Integer(612), Object::Integer(792),
            ],
        });
        doc.objects.insert(
            pages_id,
            dictionary! {
                "Type" => "Pages",
                "Kids" => vec![Object::Reference(page_id)],
                "Count" => 1i64,
            }
            .into(),
        );
        (doc, page_id)
    }

    #[test]
    fn creates_missing_xobject_resources() {
        let (mut doc, page_id) = minimal_page_doc();
        let xobj_id = doc.add_object(dictionary! {
            "Type" => "XObject",
            "Subtype" => "Form",
        });

        upsert_xobject_in_page(&mut doc, page_id, b"Xo1", xobj_id).unwrap();

        let page = doc.get_object(page_id).unwrap().as_dict().unwrap();
        assert!(page.has(b"Resources"), "page should have Resources");
        let res = page.get(b"Resources").unwrap().as_dict().unwrap();
        assert!(res.has(b"XObject"), "Resources should have XObject");
        let xobjs = res.get(b"XObject").unwrap().as_dict().unwrap();
        assert!(xobjs.has(b"Xo1"), "XObject should have Xo1");
    }

    #[test]
    fn import_object_round_trips() {
        let (mut src, _) = minimal_page_doc();
        let (mut dst, _) = minimal_page_doc();

        let obj_id = src.add_object(Object::String(
            b"test".to_vec(),
            StringFormat::Literal,
        ));

        let mut visited = HashMap::new();
        let new_id =
            import_object(&mut dst, &src, &Object::Reference(obj_id), &mut visited).unwrap();

        let imported = dst.get_object(new_id).unwrap();
        assert!(matches!(imported, Object::String(..)));
    }
}
