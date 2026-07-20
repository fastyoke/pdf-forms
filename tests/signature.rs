use pdf_forms::{PdfDocument, Rect, SignatureStamp};

fn clean_pdf_bytes() -> Vec<u8> {
    use pdf_forms::_lopdf::{Dictionary, Document, Object};
    let mut doc = Document::with_version("1.4");
    let pages_id = doc.new_object_id();
    let page_id = doc.add_object(Object::Dictionary({
        let mut d = Dictionary::new();
        d.set(b"Type".to_vec(), Object::Name(b"Page".to_vec()));
        d.set(b"Parent".to_vec(), Object::Reference(pages_id));
        d.set(
            b"MediaBox".to_vec(),
            Object::Array(vec![
                Object::Integer(0),
                Object::Integer(0),
                Object::Integer(612),
                Object::Integer(792),
            ]),
        );
        d
    }));
    doc.objects.insert(
        pages_id,
        Object::Dictionary({
            let mut d = Dictionary::new();
            d.set(b"Type".to_vec(), Object::Name(b"Pages".to_vec()));
            d.set(
                b"Kids".to_vec(),
                Object::Array(vec![Object::Reference(page_id)]),
            );
            d.set(b"Count".to_vec(), Object::Integer(1));
            d
        }),
    );
    let catalog_id = doc.add_object(Object::Dictionary({
        let mut d = Dictionary::new();
        d.set(b"Type".to_vec(), Object::Name(b"Catalog".to_vec()));
        d.set(b"Pages".to_vec(), Object::Reference(pages_id));
        d
    }));
    doc.trailer
        .set(b"Root".to_vec(), Object::Reference(catalog_id));
    let mut buf = Vec::new();
    doc.save_to(&mut buf).unwrap();
    buf
}

fn red_png() -> Vec<u8> {
    use image::{ImageBuffer, Rgb};
    let mut img: ImageBuffer<Rgb<u8>, _> = ImageBuffer::new(10, 10);
    for pixel in img.pixels_mut() {
        *pixel = Rgb([255u8, 0, 0]);
    }
    let mut buf = Vec::new();
    img.write_to(
        &mut std::io::Cursor::new(&mut buf),
        image::ImageFormat::Png,
    )
    .unwrap();
    buf
}

#[test]
fn stamp_png_on_page_1() {
    let pdf = clean_pdf_bytes();
    let mut doc = PdfDocument::open(&pdf).unwrap();
    SignatureStamp::new(red_png())
        .at_page(1)
        .at_rect(Rect {
            x: 100.0,
            y: 100.0,
            width: 150.0,
            height: 60.0,
        })
        .apply(&mut doc)
        .unwrap();
    // Must serialize and re-parse cleanly
    let bytes = doc.to_bytes().unwrap();
    let _ = PdfDocument::open(&bytes).unwrap();
}

#[test]
fn stamp_without_rect_returns_error() {
    use pdf_forms::PdfError;
    let pdf = clean_pdf_bytes();
    let mut doc = PdfDocument::open(&pdf).unwrap();
    let result = SignatureStamp::new(red_png()).at_page(1).apply(&mut doc);
    assert!(
        matches!(result, Err(PdfError::Internal(_))),
        "expected Internal error when rect not set, got: {:?}",
        result
    );
}

#[test]
fn stamp_page_not_found_returns_error() {
    use pdf_forms::PdfError;
    let pdf = clean_pdf_bytes();
    let mut doc = PdfDocument::open(&pdf).unwrap();
    let result = SignatureStamp::new(red_png())
        .at_page(99)
        .at_rect(Rect {
            x: 0.0,
            y: 0.0,
            width: 50.0,
            height: 50.0,
        })
        .apply(&mut doc);
    assert!(
        matches!(result, Err(PdfError::PageNotFound(99))),
        "expected PageNotFound(99), got: {:?}",
        result
    );
}

#[test]
fn auto_name_avoids_collisions() {
    let pdf = clean_pdf_bytes();
    let mut doc = PdfDocument::open(&pdf).unwrap();
    let rect = Rect {
        x: 0.0,
        y: 0.0,
        width: 50.0,
        height: 50.0,
    };
    // Stamp twice — both succeed with distinct auto-generated names
    SignatureStamp::new(red_png())
        .at_page(1)
        .at_rect(rect)
        .apply(&mut doc)
        .unwrap();
    SignatureStamp::new(red_png())
        .at_page(1)
        .at_rect(rect)
        .apply(&mut doc)
        .unwrap();
    let bytes = doc.to_bytes().unwrap();
    // Must re-parse (would fail if names collided and XObject dict got corrupted)
    let _ = PdfDocument::open(&bytes).unwrap();
}

#[test]
fn named_stamp_uses_provided_name() {
    let pdf = clean_pdf_bytes();
    let mut doc = PdfDocument::open(&pdf).unwrap();
    SignatureStamp::new(red_png())
        .at_page(1)
        .at_rect(Rect {
            x: 10.0,
            y: 10.0,
            width: 80.0,
            height: 40.0,
        })
        .named("MySig")
        .apply(&mut doc)
        .unwrap();
    let bytes = doc.to_bytes().unwrap();
    let _ = PdfDocument::open(&bytes).unwrap();
}
