//! AcroForm field tree walker.
//!
//! Ported from FastYoke's `forms_pdf/acroform/intake.rs` and the widget-walk
//! logic in `forms_pdf/acroform/render.rs`, with all DB/async/metering
//! concerns stripped.

use std::collections::BTreeMap;

use crate::document::Rect;
use crate::lopdf_document::Document;
use crate::object::{Dictionary, Object, ObjectId};
use crate::PdfError;

// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

/// Classification of an AcroForm widget field by its `/FT` and `/Ff` values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WidgetType {
    Text,
    Checkbox,
    Radio,
    Choice,
    Signature,
}

/// A single AcroForm field as returned by [`super::AcroFormFiller::inspect`].
#[derive(Debug, Clone)]
pub struct AcroField {
    /// Fully-qualified field name (parent.child dotted hierarchy from `/T`).
    pub name: String,
    pub widget_type: WidgetType,
    /// 1-based page number the widget annotation lives on. `0` if the field's
    /// annotation was not found in any page's `/Annots` array.
    pub page: u32,
    /// Bounding box in PDF user-space points (origin = bottom-left).
    pub rect: Rect,
    /// PDF object ID of the widget annotation dict (the one in `/Annots`).
    pub object_id: ObjectId,
    /// Export values for `/Ch` (Choice) fields; empty for all other types.
    pub options: Vec<String>,
}

// ---------------------------------------------------------------------------
// Internal struct shared with render.rs
// ---------------------------------------------------------------------------

/// Internal metadata collected from the AcroForm tree, used by `render.rs`.
#[derive(Debug, Clone)]
pub(crate) struct WidgetInfo {
    /// Object ID of the dict that holds `/V` (the field dict; equals `annot_id`
    /// for merged field+widget records, which is the common case).
    pub(crate) field_id: ObjectId,
    /// Object ID of the widget annotation that appears in a page's `/Annots`.
    pub(crate) annot_id: ObjectId,
    /// Fully-qualified field name.
    pub(crate) name: String,
    /// `/FT` value as bytes: `b"Tx"`, `b"Btn"`, `b"Ch"`, `b"Sig"`, or empty.
    pub(crate) ft: Vec<u8>,
    /// `/Ff` flags integer (needed to distinguish Radio from Checkbox).
    pub(crate) ff: i64,
    /// Widget bounding box `[llx, lly, urx, ury]` in PDF user-space points.
    pub(crate) rect: [f64; 4],
}

// ---------------------------------------------------------------------------
// Public entry point
// ---------------------------------------------------------------------------

/// Collect all leaf AcroForm fields from `doc`.
///
/// Returns an empty `Vec` when the document has no AcroForm dictionary.
/// Never mutates the document.
pub(crate) fn collect_fields(doc: &Document) -> Result<Vec<AcroField>, PdfError> {
    let widgets = collect_widgets(doc);

    // Build a map from annot ObjectId → 1-based page number.
    let page_map = build_annot_page_map(doc);

    let fields = widgets
        .into_iter()
        .map(|w| {
            let page = page_map.get(&w.annot_id).copied().unwrap_or(0);
            let [llx, lly, urx, ury] = w.rect;
            let rect = Rect {
                x: llx as f32,
                y: lly as f32,
                width: (urx - llx) as f32,
                height: (ury - lly) as f32,
            };
            let widget_type = classify_widget_type(&w.ft, w.ff);
            AcroField {
                name: w.name,
                widget_type,
                page,
                rect,
                object_id: w.annot_id,
                options: collect_choice_options(doc, w.field_id),
            }
        })
        .collect();

    Ok(fields)
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

/// Walk the `/AcroForm/Fields` tree and collect one `WidgetInfo` per widget.
pub(crate) fn collect_widgets(doc: &Document) -> Vec<WidgetInfo> {
    let mut out = Vec::new();

    let Ok(catalog_id) = doc.trailer.get(b"Root").and_then(|o| o.as_reference()) else {
        return out;
    };
    let Ok(cat) = doc.get_object(catalog_id).and_then(Object::as_dict) else {
        return out;
    };
    let Ok(af_obj) = cat.get(b"AcroForm") else {
        return out;
    };
    let af_dict: &Dictionary = match af_obj {
        Object::Reference(id) => match doc.get_object(*id).and_then(Object::as_dict) {
            Ok(d) => d,
            Err(_) => return out,
        },
        Object::Dictionary(d) => d,
        _ => return out,
    };
    let Ok(fields_obj) = af_dict.get(b"Fields") else {
        return out;
    };
    let Ok(fields_arr) = fields_obj.as_array() else {
        return out;
    };

    for f in fields_arr {
        if let Some(id) = as_ref_id(f) {
            walk_field(doc, id, "", &mut out);
        }
    }
    out
}

/// Recursively walk a single field node, emitting one `WidgetInfo` per widget.
fn walk_field(doc: &Document, field_id: ObjectId, parent_name: &str, out: &mut Vec<WidgetInfo>) {
    let Ok(field_dict) = doc.get_object(field_id).and_then(Object::as_dict) else {
        return;
    };

    // Build the full dotted name from the parent prefix and this node's `/T`.
    let partial = field_dict
        .get(b"T")
        .ok()
        .and_then(|o| match o {
            Object::String(b, _) => Some(String::from_utf8_lossy(b).into_owned()),
            _ => None,
        })
        .unwrap_or_default();
    let full_name = if parent_name.is_empty() {
        partial.clone()
    } else if partial.is_empty() {
        parent_name.to_string()
    } else {
        format!("{parent_name}.{partial}")
    };

    let ft = field_dict
        .get(b"FT")
        .ok()
        .and_then(|o| o.as_name().ok())
        .map(<[u8]>::to_vec)
        .unwrap_or_default();

    let ff = field_dict
        .get(b"Ff")
        .ok()
        .and_then(|o| o.as_i64().ok())
        .unwrap_or(0);

    // If this node has `/Kids`, check each kid: pure widget kids (Subtype=Widget,
    // no /T of their own) are direct annotation objects for the same logical
    // field; child field nodes (with /T) are recursed into.
    if let Ok(kids_obj) = field_dict.get(b"Kids") {
        if let Ok(kids) = kids_obj.as_array() {
            let mut any_widget_kid = false;
            for k in kids {
                let Some(kid_id) = as_ref_id(k) else {
                    continue;
                };
                let Ok(kid_dict) = doc.get_object(kid_id).and_then(Object::as_dict) else {
                    continue;
                };
                let kid_subtype = kid_dict
                    .get(b"Subtype")
                    .and_then(|o| o.as_name())
                    .unwrap_or(b"");
                let kid_has_t = kid_dict.get(b"T").is_ok();

                if kid_subtype == b"Widget" && !kid_has_t {
                    // Pure widget kid — same field name, distinct annotation.
                    any_widget_kid = true;
                    out.push(WidgetInfo {
                        field_id,
                        annot_id: kid_id,
                        name: full_name.clone(),
                        ft: ft.clone(),
                        ff,
                        rect: read_rect(kid_dict),
                    });
                } else {
                    // Child field — recurse.
                    walk_field(doc, kid_id, &full_name, out);
                }
            }
            if any_widget_kid {
                return;
            }
        }
    }

    // No widget kids — this field IS the widget (merged field+annotation).
    out.push(WidgetInfo {
        field_id,
        annot_id: field_id,
        name: full_name,
        ft,
        ff,
        rect: read_rect(field_dict),
    });
}

/// Build a map from annotation `ObjectId` → 1-based page number by scanning
/// each page's `/Annots` array.
fn build_annot_page_map(doc: &Document) -> BTreeMap<ObjectId, u32> {
    let mut map = BTreeMap::new();
    for (page_num, page_id) in doc.get_pages() {
        let Ok(page_dict) = doc.get_object(page_id).and_then(Object::as_dict) else {
            continue;
        };
        let Ok(annots_obj) = page_dict.get(b"Annots") else {
            continue;
        };
        // /Annots may be a direct array or an indirect reference.
        let annots_arr = match annots_obj {
            Object::Array(a) => a,
            Object::Reference(id) => {
                match doc.get_object(*id).and_then(Object::as_array) {
                    Ok(a) => a,
                    Err(_) => continue,
                }
            }
            _ => continue,
        };
        for a in annots_arr {
            if let Object::Reference(id) = a {
                map.insert(*id, page_num);
            }
        }
    }
    map
}

/// Read the `/Rect` array from a dictionary, returning `[0.0; 4]` on failure.
pub(crate) fn read_rect(d: &Dictionary) -> [f64; 4] {
    let Ok(arr) = d.get(b"Rect").and_then(Object::as_array) else {
        return [0.0; 4];
    };
    let mut r = [0.0f64; 4];
    for (i, slot) in r.iter_mut().enumerate() {
        if let Some(v) = arr.get(i) {
            *slot = v
                .as_float()
                .map(f64::from)
                .unwrap_or_else(|_| v.as_i64().map(|n| n as f64).unwrap_or(0.0));
        }
    }
    r
}

/// Classify an AcroForm widget type from its `/FT` and `/Ff` values.
fn classify_widget_type(ft: &[u8], ff: i64) -> WidgetType {
    match ft {
        b"Tx" => WidgetType::Text,
        b"Ch" => WidgetType::Choice,
        b"Btn" => {
            // PDF spec: bit 16 (0-indexed bit 15) of /Ff set → Radio.
            if ff & (1 << 15) != 0 {
                WidgetType::Radio
            } else {
                WidgetType::Checkbox
            }
        }
        b"Sig" => WidgetType::Signature,
        _ => WidgetType::Text, // safe default for unknown field types
    }
}

/// Collect export values from a Choice field's `/Opt` array.
/// Returns empty vec for non-Choice fields or when `/Opt` is absent.
fn collect_choice_options(doc: &Document, field_id: ObjectId) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(field_dict) = doc.get_object(field_id).and_then(Object::as_dict) else {
        return out;
    };
    let Ok(opt_obj) = field_dict.get(b"Opt") else {
        return out;
    };
    let Ok(arr) = opt_obj.as_array() else {
        return out;
    };
    for item in arr {
        match item {
            // /Opt entry may be a string (export value = display value) or
            // a two-element array [export, display]; we take the export value.
            Object::String(b, _) => {
                out.push(String::from_utf8_lossy(b).into_owned());
            }
            Object::Array(pair) => {
                if let Some(Object::String(b, _)) = pair.first() {
                    out.push(String::from_utf8_lossy(b).into_owned());
                }
            }
            _ => {}
        }
    }
    out
}

/// Extract an `ObjectId` from an `Object::Reference`, returning `None`
/// for any other variant.
pub(crate) fn as_ref_id(o: &Object) -> Option<ObjectId> {
    if let Object::Reference(id) = o {
        Some(*id)
    } else {
        None
    }
}
