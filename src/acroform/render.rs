//! AcroForm fill + flatten render pipeline.
//!
//! Ported from FastYoke's `forms_pdf/acroform/render.rs` (Stages 3 + 4),
//! with all DB/async/metering/powered-by-footer concerns stripped.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::lopdf_document::Document;
use crate::object::{Object, ObjectId};
use crate::PdfError;
use crate::dictionary;

use super::fields::{as_ref_id, collect_widgets, WidgetInfo};
use super::{AcroFont, FieldValue};

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

/// Fill AcroForm fields from `field_map` and optionally flatten the result.
///
/// # Steps
/// 1. Walk the document's `/AcroForm/Fields` tree.
/// 2. Validate that every key in `field_map` corresponds to a known field.
/// 3. Write `/V` (and `/AS` for checkboxes) into each matched field dict.
/// 4. If `flatten`:
///    a. Render text/checkbox appearances onto page content streams.
///    b. Remove `/AcroForm` from the document catalog.
///    c. Strip all widget annotations from every page's `/Annots` array.
pub(crate) fn fill_and_flatten(
    doc: &mut Document,
    field_map: &HashMap<String, FieldValue>,
    font: AcroFont,
    flatten: bool,
    font_size: f32,
) -> Result<(), PdfError> {
    // 1. Collect all widgets from the AcroForm tree.
    let widgets = collect_widgets(doc);

    // 2. Validate all keys in field_map exist as known field names.
    if !field_map.is_empty() {
        let known: HashSet<&str> = widgets.iter().map(|w| w.name.as_str()).collect();
        for name in field_map.keys() {
            if !known.contains(name.as_str()) {
                return Err(PdfError::InvalidField {
                    name: name.clone(),
                    reason: "field not found in document AcroForm".to_string(),
                });
            }
        }
    }

    // 3. Write /V (and /AS for checkboxes/radio) into each matched field dict.
    write_field_values(doc, &widgets, field_map)?;

    // 4. Optionally render appearances and strip AcroForm structures.
    if flatten {
        overlay_appearances(doc, &widgets, field_map, font, font_size)?;
        remove_acroform_and_annots(doc, &widgets)?;
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Stage 3 — write /V (and /AS) into field dicts
// ---------------------------------------------------------------------------

fn write_field_values(
    doc: &mut Document,
    widgets: &[WidgetInfo],
    field_map: &HashMap<String, FieldValue>,
) -> Result<(), PdfError> {
    for w in widgets {
        let Some(val) = field_map.get(&w.name) else {
            continue;
        };
        let Ok(field) = doc.get_object_mut(w.field_id).and_then(|o| o.as_dict_mut()) else {
            continue;
        };
        match (val, w.ft.as_slice()) {
            (FieldValue::Text(s), b"Tx") | (FieldValue::Text(s), b"Ch") => {
                field.set(b"V".to_vec(), Object::string_literal(s.as_bytes().to_vec()));
            }
            (FieldValue::Choice(s), b"Ch") => {
                field.set(b"V".to_vec(), Object::string_literal(s.as_bytes().to_vec()));
            }
            (FieldValue::Checkbox(b), b"Btn") => {
                let name_bytes: &[u8] = if *b { b"Yes" } else { b"Off" };
                field.set(b"V".to_vec(), Object::Name(name_bytes.to_vec()));
                field.set(b"AS".to_vec(), Object::Name(name_bytes.to_vec()));
            }
            (FieldValue::Radio(s), b"Btn") => {
                // Radio: /V is the export name of the selected option.
                field.set(b"V".to_vec(), Object::Name(s.as_bytes().to_vec()));
            }
            _ => {
                // Best-effort fallback: stringify a Text value into /V.
                if let FieldValue::Text(s) = val {
                    field.set(b"V".to_vec(), Object::string_literal(s.as_bytes().to_vec()));
                }
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Stage 4a — render overlay appearances onto page content streams
// ---------------------------------------------------------------------------

fn overlay_appearances(
    doc: &mut Document,
    widgets: &[WidgetInfo],
    field_map: &HashMap<String, FieldValue>,
    font: AcroFont,
    font_size_override: f32,
) -> Result<(), PdfError> {
    // Map page_id → widgets whose annotation lives on that page.
    let pages: BTreeMap<u32, ObjectId> = doc.get_pages();
    let widget_annot_ids: HashSet<ObjectId> = widgets.iter().map(|w| w.annot_id).collect();

    let mut page_widgets: BTreeMap<ObjectId, Vec<&WidgetInfo>> = BTreeMap::new();
    for (_, page_id) in &pages {
        let Ok(page_dict) = doc.get_object(*page_id).and_then(Object::as_dict) else {
            continue;
        };
        let Ok(annots_obj) = page_dict.get(b"Annots") else {
            continue;
        };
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
            if let Some(id) = as_ref_id(a) {
                if widget_annot_ids.contains(&id) {
                    if let Some(w) = widgets.iter().find(|w| w.annot_id == id) {
                        page_widgets.entry(*page_id).or_default().push(w);
                    }
                }
            }
        }
    }

    for (page_id, ws) in page_widgets {
        // Ensure a Standard-14 font is registered on the page.
        let font_name = ensure_font(doc, page_id, font)?;

        let mut buf: Vec<u8> = Vec::with_capacity(256 * ws.len());
        for w in ws {
            let Some(val) = field_map.get(&w.name) else {
                continue;
            };
            let [llx, lly, urx, ury] = w.rect;
            let height = (ury - lly).max(1.0);
            let fs: f64 = if font_size_override > 0.0 {
                f64::from(font_size_override)
            } else {
                (height * 0.7).clamp(6.0, 24.0)
            };
            let tx = llx + 2.0;
            let ty = lly + (height - fs) * 0.5 + 1.0;

            match val {
                FieldValue::Text(s) | FieldValue::Choice(s) | FieldValue::Radio(s) => {
                    draw_text(&mut buf, &font_name, fs, tx, ty, s);
                }
                FieldValue::Checkbox(true) => {
                    // Draw an ASCII "X" — sidesteps WinAnsi/✓ encoding issues.
                    let cx = (llx + urx) * 0.5 - fs * 0.25;
                    let cy = lly + (height - fs) * 0.5 + 1.0;
                    draw_text(&mut buf, &font_name, fs, cx, cy, "X");
                }
                FieldValue::Checkbox(false) => {
                    // Unticked — draw nothing.
                }
            }
        }

        if !buf.is_empty() {
            doc.add_page_contents(page_id, buf)
                .map_err(|e| PdfError::Internal(format!("add_page_contents: {e}")))?;
        }
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Stage 4b — remove /AcroForm + widget annotations
// ---------------------------------------------------------------------------

fn remove_acroform_and_annots(
    doc: &mut Document,
    widgets: &[WidgetInfo],
) -> Result<(), PdfError> {
    // Remove /AcroForm from the catalog.
    if let Ok(cat) = doc.catalog_mut() {
        cat.remove(b"AcroForm");
    }

    // Strip widget annotations from every page's /Annots array.
    let widget_annot_ids: HashSet<ObjectId> = widgets.iter().map(|w| w.annot_id).collect();
    let pages: Vec<ObjectId> = doc.get_pages().into_values().collect();
    for page_id in pages {
        let Ok(page_dict) = doc.get_object_mut(page_id).and_then(|o| o.as_dict_mut()) else {
            continue;
        };
        let Ok(annots_obj) = page_dict.get_mut(b"Annots") else {
            continue;
        };
        if let Ok(arr) = annots_obj.as_array_mut() {
            arr.retain(|a| match a {
                Object::Reference(id) => !widget_annot_ids.contains(id),
                Object::Dictionary(d) => {
                    // Inline widget annotation — drop if Subtype = /Widget.
                    d.get(b"Subtype")
                        .and_then(|o| o.as_name())
                        .map(|n| n != b"Widget")
                        .unwrap_or(true)
                }
                _ => true,
            });
        }
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Font registration helpers
// ---------------------------------------------------------------------------

/// Ensure a Standard Type 1 font is registered on the page's
/// `/Resources/Font` sub-dict under the name `"FYHelv"`, then return that
/// name so it can be referenced in content-stream operators.
fn ensure_font(
    doc: &mut Document,
    page_id: ObjectId,
    font: AcroFont,
) -> Result<String, PdfError> {
    const NAME: &[u8] = b"FYHelv";

    let font_id = doc.add_object(dictionary! {
        "Type"     => "Font",
        "Subtype"  => "Type1",
        "BaseFont" => font.base_font_name(),
        "Encoding" => "WinAnsiEncoding",
    });

    crate::resources::upsert_font_in_page(doc, page_id, NAME, font_id)?;

    Ok(String::from_utf8_lossy(NAME).into_owned())
}

// ---------------------------------------------------------------------------
// PDF content-stream helpers
// ---------------------------------------------------------------------------

/// Append a `q BT /FYHelv <size> Tf 0 0 0 rg <x> <y> Td (text) Tj ET Q`
/// block to `buf`.
fn draw_text(buf: &mut Vec<u8>, font_name: &str, size: f64, x: f64, y: f64, text: &str) {
    buf.extend_from_slice(b"\nq\nBT\n/");
    buf.extend_from_slice(font_name.as_bytes());
    buf.extend_from_slice(format!(" {size:.2} Tf\n0 0 0 rg\n{x:.2} {y:.2} Td\n").as_bytes());
    buf.push(b'(');
    buf.extend_from_slice(&escape_pdf_string(text));
    buf.extend_from_slice(b") Tj\nET\nQ\n");
}

/// Escape a UTF-8 string for embedding inside a PDF `(...)` literal string.
///
/// Characters outside printable ASCII are replaced with `'?'` to avoid
/// encoding mismatches with the Standard-14 Helvetica WinAnsi encoding.
fn escape_pdf_string(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    for ch in s.chars() {
        let c = ch as u32;
        let b: u8 = if (0x20..=0x7E).contains(&c) {
            c as u8
        } else {
            b'?'
        };
        match b {
            b'(' | b')' | b'\\' => {
                out.push(b'\\');
                out.push(b);
            }
            _ => out.push(b),
        }
    }
    out
}
