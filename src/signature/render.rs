use std::collections::HashSet;

use crate::compress::deflate;
use crate::image::decode_to_rgb;
use crate::lopdf_document::Document;
use crate::object::{Dictionary, Object, ObjectId, Stream};
use crate::resources::upsert_xobject_in_page;
use crate::{PdfError, document::Rect};

pub(crate) fn embed_signature(
    doc: &mut Document,
    image_bytes: &[u8],
    page_num: u32,
    rect: Rect,
    name_hint: Option<&str>,
) -> Result<(), PdfError> {
    // 1. Verify page exists
    let pages = doc.get_pages();
    let page_id = pages
        .get(&page_num)
        .copied()
        .ok_or(PdfError::PageNotFound(page_num))?;

    // 2. Decode image → packed RGB with alpha composited onto white
    let img = decode_to_rgb(image_bytes)?;

    // 3. Compress RGB bytes
    let (compressed, filter) = deflate(&img.data);

    // 4. Build Image XObject
    let mut img_dict = Dictionary::new();
    img_dict.set(b"Type".to_vec(), Object::Name(b"XObject".to_vec()));
    img_dict.set(b"Subtype".to_vec(), Object::Name(b"Image".to_vec()));
    img_dict.set(b"ColorSpace".to_vec(), Object::Name(b"DeviceRGB".to_vec()));
    img_dict.set(b"BitsPerComponent".to_vec(), Object::Integer(8));
    img_dict.set(b"Width".to_vec(), Object::Integer(img.width as i64));
    img_dict.set(b"Height".to_vec(), Object::Integer(img.height as i64));
    img_dict.set(b"Filter".to_vec(), Object::Name(filter.to_vec()));

    let xobj_id = doc.add_object(Object::Stream(Stream::new(img_dict, compressed)));

    // 5. Pick a non-colliding XObject name
    let xobj_name = if let Some(hint) = name_hint {
        hint.to_string()
    } else {
        pick_unique_name(doc, page_id, "Sig")
    };

    // 6. Register in page Resources/XObject
    upsert_xobject_in_page(doc, page_id, xobj_name.as_bytes(), xobj_id)?;

    // 7. Append content stream: q w 0 0 h x y cm /name Do Q
    let content = format!(
        "q {w} 0 0 {h} {x} {y} cm /{name} Do Q\n",
        w = rect.width,
        h = rect.height,
        x = rect.x,
        y = rect.y,
        name = xobj_name,
    );
    doc.add_page_contents(page_id, content.into_bytes())
        .map_err(|e| PdfError::Internal(e.to_string()))?;

    Ok(())
}

/// Pick a name like "Sig1", "Sig2", … that doesn't collide with existing XObjects on the page.
fn pick_unique_name(doc: &Document, page_id: ObjectId, prefix: &str) -> String {
    let existing = collect_existing_xobject_names(doc, page_id);
    (1u32..)
        .map(|n| format!("{prefix}{n}"))
        .find(|n| !existing.contains(n))
        .unwrap()
}

/// Collect the names of all XObjects already registered on this page's Resources.
fn collect_existing_xobject_names(doc: &Document, page_id: ObjectId) -> HashSet<String> {
    let mut names = HashSet::new();

    // Resolve page dict
    let page = match doc.get_object(page_id).and_then(Object::as_dict) {
        Ok(d) => d,
        Err(_) => return names,
    };

    // Resolve Resources (may be inline or indirect)
    let resources_obj = match page.get(b"Resources") {
        Ok(obj) => obj,
        Err(_) => return names,
    };

    let resources: &Dictionary = match resources_obj {
        Object::Reference(id) => match doc.get_object(*id).and_then(Object::as_dict) {
            Ok(d) => d,
            Err(_) => return names,
        },
        Object::Dictionary(d) => d,
        _ => return names,
    };

    // Resolve XObject sub-dict (may be inline or indirect)
    let xobject_obj = match resources.get(b"XObject") {
        Ok(obj) => obj,
        Err(_) => return names,
    };

    let xobjects: &Dictionary = match xobject_obj {
        Object::Reference(id) => match doc.get_object(*id).and_then(Object::as_dict) {
            Ok(d) => d,
            Err(_) => return names,
        },
        Object::Dictionary(d) => d,
        _ => return names,
    };

    for (key, _) in xobjects.iter() {
        names.insert(String::from_utf8_lossy(key).into_owned());
    }
    names
}
