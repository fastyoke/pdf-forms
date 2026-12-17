//! Integration tests for [`pdf_forms::AcroFormFiller`].

use pdf_forms::{AcroFormFiller, FieldMap, FieldValue, PdfDocument, PdfError, WidgetType};
use std::collections::HashMap;

// ---------------------------------------------------------------------------
// Test-fixture builder
// ---------------------------------------------------------------------------

/// Build a minimal in-memory PDF with:
/// - One text widget field named "FirstName"
/// - One checkbox widget field named "Agree"
///
/// Both widgets are in the page's /Annots array and listed in /AcroForm/Fields.
fn simple_acroform_pdf() -> Vec<u8> {
    use pdf_forms::_lopdf::{Dictionary, Document, Object, StringFormat};

    let mut doc = Document::with_version("1.4");

    // Pre-reserve the /Pages object ID so the page can reference its parent
    // before the pages dict itself is inserted.
    let pages_id = doc.new_object_id();

    // Text widget annotation — "FirstName"
    let text_field_id = doc.add_object(Object::Dictionary({
        let mut d = Dictionary::new();
        d.set("Type", Object::Name(b"Annot".to_vec()));
        d.set("Subtype", Object::Name(b"Widget".to_vec()));
        d.set("FT", Object::Name(b"Tx".to_vec()));
        d.set(
            "T",
            Object::String(b"FirstName".to_vec(), StringFormat::Literal),
        );
        d.set(
            "Rect",
            Object::Array(vec![
                Object::Real(100.0),
                Object::Real(700.0),
                Object::Real(300.0),
                Object::Real(720.0),
            ]),
        );
        d
    }));

    // Checkbox widget annotation — "Agree"
    let checkbox_id = doc.add_object(Object::Dictionary({
        let mut d = Dictionary::new();
        d.set("Type", Object::Name(b"Annot".to_vec()));
        d.set("Subtype", Object::Name(b"Widget".to_vec()));
        d.set("FT", Object::Name(b"Btn".to_vec()));
        d.set(
            "T",
            Object::String(b"Agree".to_vec(), StringFormat::Literal),
        );
        d.set("V", Object::Name(b"Off".to_vec()));
        d.set("AS", Object::Name(b"Off".to_vec()));
        d.set(
            "Rect",
            Object::Array(vec![
                Object::Real(100.0),
                Object::Real(660.0),
                Object::Real(120.0),
                Object::Real(680.0),
            ]),
        );
        d
    }));

    // Page with both annotations.
    let page_id = doc.add_object(Object::Dictionary({
        let mut d = Dictionary::new();
        d.set("Type", Object::Name(b"Page".to_vec()));
        d.set("Parent", Object::Reference(pages_id));
        d.set(
            "MediaBox",
            Object::Array(vec![
                Object::Integer(0),
                Object::Integer(0),
                Object::Integer(612),
                Object::Integer(792),
            ]),
        );
        d.set(
            "Annots",
            Object::Array(vec![
                Object::Reference(text_field_id),
                Object::Reference(checkbox_id),
            ]),
        );
        d
    }));

    // Pages tree root.
    doc.objects.insert(
        pages_id,
        Object::Dictionary({
            let mut d = Dictionary::new();
            d.set("Type", Object::Name(b"Pages".to_vec()));
            d.set("Kids", Object::Array(vec![Object::Reference(page_id)]));
            d.set("Count", Object::Integer(1));
            d
        }),
    );

    // AcroForm pointing at both field dicts.
    let acroform_id = doc.add_object(Object::Dictionary({
        let mut d = Dictionary::new();
        d.set(
            "Fields",
            Object::Array(vec![
                Object::Reference(text_field_id),
                Object::Reference(checkbox_id),
            ]),
        );
        d
    }));

    // Catalog.
    let catalog_id = doc.add_object(Object::Dictionary({
        let mut d = Dictionary::new();
        d.set("Type", Object::Name(b"Catalog".to_vec()));
        d.set("Pages", Object::Reference(pages_id));
        d.set("AcroForm", Object::Reference(acroform_id));
        d
    }));

    doc.trailer.set("Root", Object::Reference(catalog_id));

    let mut buf = Vec::new();
    doc.save_to(&mut buf).expect("save_to should not fail");
    buf
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[test]
fn inspect_returns_field_list() {
    let pdf = simple_acroform_pdf();
    let doc = PdfDocument::open(&pdf).unwrap();
    let fields = AcroFormFiller::inspect(&doc).unwrap();
    assert!(
        !fields.is_empty(),
        "should find at least one field; got empty"
    );
    assert!(
        fields.iter().any(|f| f.widget_type == WidgetType::Text),
        "should have a text field; got: {:?}",
        fields.iter().map(|f| &f.widget_type).collect::<Vec<_>>()
    );
    assert!(
        fields.iter().any(|f| f.widget_type == WidgetType::Checkbox),
        "should have a checkbox field; got: {:?}",
        fields.iter().map(|f| &f.widget_type).collect::<Vec<_>>()
    );
}

#[test]
fn inspect_returns_field_names() {
    let pdf = simple_acroform_pdf();
    let doc = PdfDocument::open(&pdf).unwrap();
    let fields = AcroFormFiller::inspect(&doc).unwrap();
    let names: Vec<&str> = fields.iter().map(|f| f.name.as_str()).collect();
    assert!(
        names.contains(&"FirstName"),
        "should find 'FirstName' field; got: {:?}",
        names
    );
    assert!(
        names.contains(&"Agree"),
        "should find 'Agree' field; got: {:?}",
        names
    );
}

#[test]
fn unknown_field_name_returns_error() {
    let pdf = simple_acroform_pdf();
    let mut doc = PdfDocument::open(&pdf).unwrap();
    let mut map: FieldMap = HashMap::new();
    map.insert(
        "nonexistent_field_xyz_abc".into(),
        FieldValue::Text("x".into()),
    );
    let result = AcroFormFiller::new(&map).apply(&mut doc);
    assert!(
        matches!(result, Err(PdfError::InvalidField { .. })),
        "expected InvalidField, got: {result:?}"
    );
}

#[test]
fn fill_text_field_no_flatten() {
    let pdf = simple_acroform_pdf();
    let mut doc = PdfDocument::open(&pdf).unwrap();
    let mut map: FieldMap = HashMap::new();
    map.insert("FirstName".into(), FieldValue::Text("Ada".into()));

    AcroFormFiller::new(&map)
        .flatten(false)
        .apply(&mut doc)
        .unwrap();

    // Fields must still be present (not flattened).
    let bytes = doc.to_bytes().unwrap();
    let doc2 = PdfDocument::open(&bytes).unwrap();
    let fields = AcroFormFiller::inspect(&doc2).unwrap();
    assert!(
        !fields.is_empty(),
        "fields should still exist after fill without flatten"
    );
}

#[test]
fn fill_and_flatten_removes_acroform() {
    let pdf = simple_acroform_pdf();
    let mut doc = PdfDocument::open(&pdf).unwrap();
    let mut map: FieldMap = HashMap::new();
    map.insert("FirstName".into(), FieldValue::Text("Ada".into()));
    map.insert("Agree".into(), FieldValue::Checkbox(true));

    AcroFormFiller::new(&map)
        .flatten(true)
        .apply(&mut doc)
        .unwrap();

    let bytes = doc.to_bytes().unwrap();
    let doc2 = PdfDocument::open(&bytes).unwrap();
    // AcroForm should be gone — inspect should return an empty list.
    let fields = AcroFormFiller::inspect(&doc2).unwrap();
    assert!(
        fields.is_empty(),
        "AcroForm should be removed after flatten; got {} field(s): {:?}",
        fields.len(),
        fields.iter().map(|f| &f.name).collect::<Vec<_>>()
    );
}

#[test]
fn empty_field_map_is_ok() {
    let pdf = simple_acroform_pdf();
    let mut doc = PdfDocument::open(&pdf).unwrap();
    let map: FieldMap = HashMap::new();
    // An empty map with flatten=false is a no-op and must succeed.
    let result = AcroFormFiller::new(&map).flatten(false).apply(&mut doc);
    assert!(result.is_ok(), "empty field map should succeed: {result:?}");
}

#[test]
fn empty_field_map_with_flatten_clears_acroform() {
    let pdf = simple_acroform_pdf();
    let mut doc = PdfDocument::open(&pdf).unwrap();
    let map: FieldMap = HashMap::new();
    // Flatten with no fills should still strip the AcroForm.
    AcroFormFiller::new(&map)
        .flatten(true)
        .apply(&mut doc)
        .unwrap();

    let bytes = doc.to_bytes().unwrap();
    let doc2 = PdfDocument::open(&bytes).unwrap();
    let fields = AcroFormFiller::inspect(&doc2).unwrap();
    assert!(
        fields.is_empty(),
        "AcroForm should be removed even with empty field map; got {} fields",
        fields.len()
    );
}

#[test]
fn inspect_does_not_mutate() {
    let pdf = simple_acroform_pdf();
    let doc = PdfDocument::open(&pdf).unwrap();
    // Call inspect twice — the field list must be stable.
    let fields1 = AcroFormFiller::inspect(&doc).unwrap();
    let fields2 = AcroFormFiller::inspect(&doc).unwrap();
    assert_eq!(
        fields1.len(),
        fields2.len(),
        "inspect must be idempotent: first={}, second={}",
        fields1.len(),
        fields2.len()
    );
}

// ---------------------------------------------------------------------------
// Non-ASCII text
// ---------------------------------------------------------------------------

/// Every stream in `bytes`, decompressed where possible.
fn all_stream_bytes(bytes: &[u8]) -> Vec<Vec<u8>> {
    use pdf_forms::_lopdf::Document;
    let doc = Document::load_mem(bytes).unwrap();
    doc.objects
        .values()
        .filter_map(|o| o.as_stream().ok())
        .map(|s| {
            s.decompressed_content()
                .unwrap_or_else(|_| s.content.clone())
        })
        .collect()
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

#[test]
fn flatten_draws_latin_text_in_winansi() {
    let pdf = simple_acroform_pdf();
    let mut doc = PdfDocument::open(&pdf).unwrap();
    let mut map: FieldMap = HashMap::new();
    map.insert(
        "FirstName".into(),
        FieldValue::Text("Zoë “Brontë” – 5 €".into()),
    );
    AcroFormFiller::new(&map)
        .flatten(true)
        .apply(&mut doc)
        .unwrap();
    let bytes = doc.to_bytes().unwrap();

    // ë = 0xEB, “ = 0x93, ” = 0x94, – = 0x96, € = 0x80 in /WinAnsiEncoding.
    let want: &[u8] = b"(Zo\xEB \x93Bront\xEB\x94 \x96 5 \x80) Tj";
    assert!(
        all_stream_bytes(&bytes).iter().any(|s| contains(s, want)),
        "flattened content should carry the WinAnsi bytes"
    );
}

#[test]
fn flatten_replaces_text_the_fonts_cannot_draw() {
    let pdf = simple_acroform_pdf();
    let mut doc = PdfDocument::open(&pdf).unwrap();
    let mut map: FieldMap = HashMap::new();
    map.insert("FirstName".into(), FieldValue::Text("Ada 李 (Ω)".into()));
    AcroFormFiller::new(&map)
        .flatten(true)
        .apply(&mut doc)
        .unwrap();
    let bytes = doc.to_bytes().unwrap();
    assert!(
        all_stream_bytes(&bytes)
            .iter()
            .any(|s| contains(s, b"(Ada ? \\(?\\)) Tj")),
        "CJK and Greek become '?', parentheses stay escaped"
    );
}

#[test]
fn unflattened_value_is_a_pdf_text_string() {
    use pdf_forms::_lopdf::Document;

    let pdf = simple_acroform_pdf();
    let mut doc = PdfDocument::open(&pdf).unwrap();
    let mut map: FieldMap = HashMap::new();
    map.insert("FirstName".into(), FieldValue::Text("Zoë 李".into()));
    AcroFormFiller::new(&map)
        .flatten(false)
        .apply(&mut doc)
        .unwrap();
    let bytes = doc.to_bytes().unwrap();

    let doc2 = Document::load_mem(&bytes).unwrap();
    let v = doc2
        .objects
        .values()
        .filter_map(|o| o.as_dict().ok())
        .find(|d| d.get(b"T").ok().and_then(|t| t.as_str().ok()) == Some(b"FirstName".as_slice()))
        .and_then(|d| d.get(b"V").ok().cloned())
        .expect("FirstName has a /V");
    assert_eq!(pdf_forms::decode_text_string(&v).unwrap(), "Zoë 李");
}
