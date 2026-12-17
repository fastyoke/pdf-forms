# pdf-forms

Filling PDF forms in Rust has no ergonomic answer. `pdf-forms` fixes that.

A high-level Rust library for PDF form manipulation — built and maintained by
[FastYoke](https://fastyoke.io). Forked from [lopdf](https://github.com/J-F-Liu/lopdf)
at v0.42.0, with a clean builder API layered on top.

## Features

- **Fill AcroForms** — text, checkbox, radio, and choice fields
- **Flatten** — convert interactive fields to static page content
- **Composite overlays** — embed pre-rendered PDF pages or images as Form/Image XObjects
- **Stamp signatures** — embed PNG/JPEG images as visual signature marks
- **Sanitize** — strip JavaScript and external actions from uploaded PDFs

## Quick start

Add to `Cargo.toml`:

```toml
[dependencies]
fastyoke-pdf-forms = "0.1"
```

```rust,no_run
use pdf_forms::{AcroFormFiller, FieldMap, FieldValue, PdfDocument, Rect, Sanitizer, SignatureStamp};
use std::collections::HashMap;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let input = std::fs::read("form.pdf")?;
    let mut doc = PdfDocument::open(&input)?;

    // Strip JavaScript from the uploaded PDF
    Sanitizer::new().apply(&mut doc)?;

    // Inspect fields and fill them
    let fields = AcroFormFiller::inspect(&doc)?;
    let mut map: FieldMap = HashMap::new();
    map.insert("FirstName".into(), FieldValue::Text("Ada".into()));
    map.insert("Agree".into(), FieldValue::Checkbox(true));

    // Fill and flatten (converts widgets to static content)
    AcroFormFiller::new(&map).flatten(true).apply(&mut doc)?;

    // Embed a signature image
    let sig_png = std::fs::read("signature.png")?;
    SignatureStamp::new(sig_png)
        .at_page(1)
        .at_rect(Rect { x: 400.0, y: 50.0, width: 150.0, height: 60.0 })
        .apply(&mut doc)?;

    std::fs::write("filled.pdf", doc.to_bytes()?)?;
    Ok(())
}
```

## API

| Type | Purpose |
|------|---------|
| `PdfDocument` | Core document handle — `open`, `to_bytes`, `page_count`, `page_size` |
| `Sanitizer` | Strip JS and external actions from uploaded PDFs |
| `AcroFormFiller` | Inspect, fill, and optionally flatten AcroForm fields |
| `OverlayComposite` | Composite pre-rendered PDF pages or images onto pages |
| `SignatureStamp` | Embed PNG/JPEG as a visual signature Image XObject |
| `PdfError` | All errors returned by the public API (`#[non_exhaustive]`) |

## Prefer not to write PDF code?

FastYoke's [free form builder](https://www.fastyoke.io/free-forms) lets you
build forms in the browser and generates a PDF of every submission, with no
code. This crate is for when you need to fill an existing PDF form from your
own Rust code.

## Attribution

`pdf-forms` is a fork of [lopdf](https://github.com/J-F-Liu/lopdf) by
Junfeng Liu and contributors, used under the MIT license. The lopdf source is
vendored and maintained as part of this crate.

## License

MIT — see [LICENSE](LICENSE).
