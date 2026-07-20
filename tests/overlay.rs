use pdf_forms::{OverlayComposite, OverlayContent, OverlayRegion, PdfDocument, Rect};

/// Build a minimal blank one-page PDF using the internal lopdf bindings.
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
    doc.trailer.set(b"Root".to_vec(), Object::Reference(catalog_id));
    let mut buf = Vec::new();
    doc.save_to(&mut buf).unwrap();
    buf
}

/// Build a minimal 1×1 red pixel PNG.
fn red_png() -> Vec<u8> {
    use image::{ImageBuffer, Rgb};
    let mut img: ImageBuffer<Rgb<u8>, _> = ImageBuffer::new(1, 1);
    img.put_pixel(0, 0, Rgb([255u8, 0, 0]));
    let mut buf = Vec::new();
    img.write_to(
        &mut std::io::Cursor::new(&mut buf),
        image::ImageFormat::Png,
    )
    .unwrap();
    buf
}

#[test]
fn overlay_image_on_blank_pdf() {
    let pdf = clean_pdf_bytes();
    let mut doc = PdfDocument::open(&pdf).unwrap();
    let regions = vec![OverlayRegion {
        page: 1,
        rect: Rect {
            x: 50.0,
            y: 50.0,
            width: 100.0,
            height: 100.0,
        },
        content: OverlayContent::Image(red_png()),
    }];
    OverlayComposite::new(&regions).apply(&mut doc).unwrap();
    // Must serialize and re-parse cleanly.
    let bytes = doc.to_bytes().unwrap();
    let _ = PdfDocument::open(&bytes).unwrap();
}

#[test]
fn overlay_rendered_page_on_blank_pdf() {
    let pdf = clean_pdf_bytes();
    let overlay_pdf = clean_pdf_bytes(); // use another blank PDF as the overlay
    let mut doc = PdfDocument::open(&pdf).unwrap();
    let regions = vec![OverlayRegion {
        page: 1,
        rect: Rect {
            x: 0.0,
            y: 0.0,
            width: 612.0,
            height: 792.0,
        },
        content: OverlayContent::RenderedPage(overlay_pdf),
    }];
    OverlayComposite::new(&regions).apply(&mut doc).unwrap();
    let bytes = doc.to_bytes().unwrap();
    let _ = PdfDocument::open(&bytes).unwrap();
}

#[test]
fn overlay_page_not_found_returns_error() {
    use pdf_forms::PdfError;
    let pdf = clean_pdf_bytes();
    let mut doc = PdfDocument::open(&pdf).unwrap();
    let regions = vec![OverlayRegion {
        page: 99,
        rect: Rect {
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 100.0,
        },
        content: OverlayContent::Image(red_png()),
    }];
    let result = OverlayComposite::new(&regions).apply(&mut doc);
    assert!(
        matches!(result, Err(PdfError::PageNotFound(99))),
        "expected PageNotFound(99), got: {:?}",
        result
    );
}

#[test]
fn multiple_overlays_on_same_page() {
    let pdf = clean_pdf_bytes();
    let mut doc = PdfDocument::open(&pdf).unwrap();
    let regions = vec![
        OverlayRegion {
            page: 1,
            rect: Rect {
                x: 0.0,
                y: 0.0,
                width: 50.0,
                height: 50.0,
            },
            content: OverlayContent::Image(red_png()),
        },
        OverlayRegion {
            page: 1,
            rect: Rect {
                x: 100.0,
                y: 100.0,
                width: 50.0,
                height: 50.0,
            },
            content: OverlayContent::Image(red_png()),
        },
    ];
    OverlayComposite::new(&regions).apply(&mut doc).unwrap();
    let bytes = doc.to_bytes().unwrap();
    let _ = PdfDocument::open(&bytes).unwrap();
}
