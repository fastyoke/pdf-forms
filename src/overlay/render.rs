use std::collections::{BTreeMap, HashMap};

use crate::compress::deflate;
use crate::image::decode_to_rgb;
use crate::lopdf_document::Document;
use crate::object::{Dictionary, Object, ObjectId, Stream};
use crate::resources::{import_object, upsert_xobject_in_page};
use crate::{overlay::OverlayContent, overlay::OverlayRegion, PdfError};

/// Composite all `regions` onto the given document, one page at a time.
pub(crate) fn composite(
    doc: &mut Document,
    regions: &[OverlayRegion],
) -> Result<(), PdfError> {
    // Group regions by destination page for efficiency.
    // BTreeMap keeps deterministic iteration order.
    let mut by_page: BTreeMap<u32, Vec<&OverlayRegion>> = BTreeMap::new();
    for region in regions {
        by_page.entry(region.page).or_default().push(region);
    }

    let pages = doc.get_pages();
    let mut xobj_counter = 0u32;

    for (page_num, page_regions) in by_page {
        let page_id = pages
            .get(&page_num)
            .copied()
            .ok_or(PdfError::PageNotFound(page_num))?;

        for region in page_regions {
            xobj_counter += 1;
            let xobj_name = format!("Ov{xobj_counter}");

            let xobj_id = match &region.content {
                OverlayContent::RenderedPage(pdf_bytes) => {
                    build_form_xobject(doc, pdf_bytes)?
                }
                OverlayContent::Image(img_bytes) => {
                    build_image_xobject(doc, img_bytes)?
                }
            };

            upsert_xobject_in_page(doc, page_id, xobj_name.as_bytes(), xobj_id)?;

            // Append content stream operator: q <CTM> cm /Name Do Q
            // The CTM scales a 1×1 unit square to the target rect.
            let r = &region.rect;
            let content = format!(
                "q {w} 0 0 {h} {x} {y} cm /{name} Do Q\n",
                w = r.width,
                h = r.height,
                x = r.x,
                y = r.y,
                name = xobj_name,
            );

            doc.add_page_contents(page_id, content.into_bytes())
                .map_err(|e| PdfError::Internal(e.to_string()))?;
        }
    }
    Ok(())
}

/// Build a Form XObject from the first page of `pdf_bytes`.
///
/// Imports all resources from the source page via `import_object` so that
/// fonts, images, and other XObjects embedded in the overlay are available
/// in the destination document.
fn build_form_xobject(
    into_doc: &mut Document,
    pdf_bytes: &[u8],
) -> Result<ObjectId, PdfError> {
    let from_doc = Document::load_mem(pdf_bytes)
        .map_err(|e| PdfError::Parse(e.to_string()))?;

    // Locate the first page.
    let pages = from_doc.get_pages();
    let first_page_id = pages
        .get(&1)
        .copied()
        .ok_or_else(|| PdfError::Internal("overlay PDF has no pages".into()))?;

    // Read MediaBox for the Form XObject's BBox.
    let bbox: Vec<Object> = {
        let page_dict = from_doc
            .get_object(first_page_id)
            .and_then(Object::as_dict)
            .map_err(|e| PdfError::Internal(e.to_string()))?;
        page_dict
            .get(b"MediaBox")
            .ok()
            .and_then(|o| o.as_array().ok().cloned())
            .unwrap_or_else(|| {
                vec![
                    Object::Integer(0),
                    Object::Integer(0),
                    Object::Integer(612),
                    Object::Integer(792),
                ]
            })
    };

    // Import the page's resources into the destination document.
    let mut visited: HashMap<ObjectId, ObjectId> = HashMap::new();
    let imported_resources: Option<ObjectId> = {
        let page_dict = from_doc
            .get_object(first_page_id)
            .and_then(Object::as_dict)
            .map_err(|e| PdfError::Internal(e.to_string()))?;
        match page_dict.get(b"Resources") {
            Ok(res_obj) => {
                let res_clone = res_obj.clone();
                Some(import_object(into_doc, &from_doc, &res_clone, &mut visited)?)
            }
            Err(_) => None,
        }
    };

    // Extract decoded page content bytes from the source document.
    let content_bytes = from_doc
        .get_page_content(first_page_id)
        .map_err(|e| PdfError::Internal(e.to_string()))?;

    // Build the Form XObject stream.
    let (compressed, filter) = deflate(&content_bytes);
    let mut xobj_dict = Dictionary::new();
    xobj_dict.set(b"Type".to_vec(), Object::Name(b"XObject".to_vec()));
    xobj_dict.set(b"Subtype".to_vec(), Object::Name(b"Form".to_vec()));
    xobj_dict.set(b"FormType".to_vec(), Object::Integer(1));
    xobj_dict.set(b"BBox".to_vec(), Object::Array(bbox));
    xobj_dict.set(b"Filter".to_vec(), Object::Name(filter.to_vec()));
    if let Some(res_id) = imported_resources {
        xobj_dict.set(b"Resources".to_vec(), Object::Reference(res_id));
    }

    Ok(into_doc.add_object(Object::Stream(Stream::new(xobj_dict, compressed))))
}

/// Build an Image XObject from PNG/JPEG/WEBP bytes.
///
/// The image is decoded to RGB24 and FlateDecode-compressed before embedding.
fn build_image_xobject(
    doc: &mut Document,
    image_bytes: &[u8],
) -> Result<ObjectId, PdfError> {
    let img = decode_to_rgb(image_bytes)?;
    let (compressed, filter) = deflate(&img.data);

    let mut img_dict = Dictionary::new();
    img_dict.set(b"Type".to_vec(), Object::Name(b"XObject".to_vec()));
    img_dict.set(b"Subtype".to_vec(), Object::Name(b"Image".to_vec()));
    img_dict.set(b"ColorSpace".to_vec(), Object::Name(b"DeviceRGB".to_vec()));
    img_dict.set(b"BitsPerComponent".to_vec(), Object::Integer(8));
    img_dict.set(b"Width".to_vec(), Object::Integer(img.width as i64));
    img_dict.set(b"Height".to_vec(), Object::Integer(img.height as i64));
    img_dict.set(b"Filter".to_vec(), Object::Name(filter.to_vec()));

    Ok(doc.add_object(Object::Stream(Stream::new(img_dict, compressed))))
}
