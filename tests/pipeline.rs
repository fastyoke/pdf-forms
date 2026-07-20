//! End-to-end pipeline: open → sanitize → fill+flatten → stamp → serialize → re-open.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use pdf_forms::{
    AcroFormFiller, FieldMap, FieldValue, OverlayComposite, OverlayContent, OverlayRegion,
    PdfDocument, Rect, Sanitizer, SignatureStamp, WidgetType,
};
use std::collections::HashMap;

// ── helpers ──────────────────────────────────────────────────────────────────

/// Build a minimal 1-page PDF with a text field ("FullName") and a checkbox
/// ("Agree"). Both widgets appear in the page's /Annots array and in
/// /AcroForm/Fields.
fn make_acroform_pdf() -> Vec<u8> {
    use pdf_forms::_lopdf::{Dictionary, Document, Object, StringFormat};

    let mut doc = Document::with_version("1.4");
    let pages_id = doc.new_object_id();

    let text_field_id = doc.add_object(Object::Dictionary({
        let mut d = Dictionary::new();
        d.set("Type", Object::Name(b"Annot".to_vec()));
        d.set("Subtype", Object::Name(b"Widget".to_vec()));
        d.set("FT", Object::Name(b"Tx".to_vec()));
        d.set(
            "T",
            Object::String(b"FullName".to_vec(), StringFormat::Literal),
        );
        d.set(
            "Rect",
            Object::Array(vec![
                Object::Real(100.0),
                Object::Real(700.0),
                Object::Real(400.0),
                Object::Real(720.0),
            ]),
        );
        d
    }));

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

/// Minimal 1×1 red pixel PNG.
fn red_png() -> Vec<u8> {
    use image::{ImageBuffer, Rgb};
    let mut img: ImageBuffer<Rgb<u8>, _> = ImageBuffer::new(1, 1);
    img.put_pixel(0, 0, Rgb([255u8, 0, 0]));
    let mut buf = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)
        .unwrap();
    buf
}

// ── tests ─────────────────────────────────────────────────────────────────────

#[test]
fn sanitize_is_no_op_on_clean_acroform() {
    let pdf = make_acroform_pdf();
    let mut doc = PdfDocument::open(&pdf).unwrap();
    Sanitizer::new().apply(&mut doc).unwrap();
    // Fields should still be there after sanitize.
    let fields = AcroFormFiller::inspect(&doc).unwrap();
    assert!(
        !fields.is_empty(),
        "sanitizer must not remove AcroForm fields"
    );
}

#[test]
fn fill_flatten_stamp_round_trip() {
    let pdf = make_acroform_pdf();
    let initial_page_count = {
        let doc = PdfDocument::open(&pdf).unwrap();
        doc.page_count()
    };

    // Step 1: Open
    let mut doc = PdfDocument::open(&pdf).unwrap();

    // Step 2: Sanitize
    Sanitizer::new().apply(&mut doc).unwrap();

    // Step 3: Inspect fields, then fill + flatten
    let fields = AcroFormFiller::inspect(&doc).unwrap();
    assert!(!fields.is_empty(), "fixture must have at least one field");

    let mut map: FieldMap = HashMap::new();
    for f in &fields {
        match f.widget_type {
            WidgetType::Text => {
                map.insert(f.name.clone(), FieldValue::Text("Ada Lovelace".into()));
            }
            WidgetType::Checkbox => {
                map.insert(f.name.clone(), FieldValue::Checkbox(true));
            }
            _ => {}
        }
    }
    AcroFormFiller::new(&map)
        .flatten(true)
        .apply(&mut doc)
        .unwrap();

    // Step 4: Stamp a signature image in the bottom-right corner of page 1
    let page_size = doc.page_size(1).unwrap();
    SignatureStamp::new(red_png())
        .at_page(1)
        .at_rect(Rect {
            x: page_size.width_pt - 160.0,
            y: 30.0,
            width: 130.0,
            height: 50.0,
        })
        .apply(&mut doc)
        .unwrap();

    // Step 5: Serialize
    let bytes = doc.to_bytes().unwrap();

    // Step 6: Re-open and verify invariants
    let doc2 = PdfDocument::open(&bytes).unwrap();
    assert_eq!(
        doc2.page_count(),
        initial_page_count,
        "page count must not change through the pipeline"
    );

    // AcroForm should be gone after flattening.
    let remaining = AcroFormFiller::inspect(&doc2).unwrap();
    assert!(
        remaining.is_empty(),
        "AcroForm must be removed after flatten; got {} field(s): {:?}",
        remaining.len(),
        remaining.iter().map(|f| &f.name).collect::<Vec<_>>()
    );
}

#[test]
fn overlay_after_fill_no_flatten() {
    let pdf = make_acroform_pdf();
    let mut doc = PdfDocument::open(&pdf).unwrap();

    // Fill without flatten — fields must survive.
    let fields = AcroFormFiller::inspect(&doc).unwrap();
    let mut map: FieldMap = HashMap::new();
    for f in &fields {
        if f.widget_type == WidgetType::Text {
            map.insert(f.name.clone(), FieldValue::Text("Test".into()));
        }
    }
    AcroFormFiller::new(&map)
        .flatten(false)
        .apply(&mut doc)
        .unwrap();

    // Overlay a red image on page 1.
    let regions = vec![OverlayRegion {
        page: 1,
        rect: Rect {
            x: 200.0,
            y: 200.0,
            width: 100.0,
            height: 50.0,
        },
        content: OverlayContent::Image(red_png()),
    }];
    OverlayComposite::new(&regions).apply(&mut doc).unwrap();

    let bytes = doc.to_bytes().unwrap();
    let doc2 = PdfDocument::open(&bytes).unwrap();
    // Fields still present (not flattened).
    let fields2 = AcroFormFiller::inspect(&doc2).unwrap();
    assert!(
        !fields2.is_empty(),
        "fields should still exist after fill-without-flatten + overlay"
    );
}

#[test]
fn page_size_is_consistent() {
    let pdf = make_acroform_pdf();
    let doc = PdfDocument::open(&pdf).unwrap();
    let size = doc.page_size(1).unwrap();
    // We built a 612×792 pt page.
    assert!(
        (size.width_pt - 612.0).abs() < 1.0,
        "width should be ~612 pt, got {}",
        size.width_pt
    );
    assert!(
        (size.height_pt - 792.0).abs() < 1.0,
        "height should be ~792 pt, got {}",
        size.height_pt
    );
}
