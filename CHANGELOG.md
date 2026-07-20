# Changelog

All notable changes are documented here.
Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
Versioning: [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0] — 2026-07-19

### Added

- **`PdfDocument`** — high-level PDF handle with `open`, `to_bytes`, `page_count`,
  and `page_size` (MediaBox walks the parent tree, depth-capped at 32).
- **`Sanitizer`** — two-pass JS/external-action stripper. Covers catalog `/OpenAction`,
  `/AA` triggers, `/Names/JavaScript`, and AcroForm field `/A` + `/AA` entries.
  Fail-open by default; configurable via builder.
- **`AcroFormFiller`** — AcroForm fill and flatten. `inspect()` enumerates fields
  without mutation. Supports text, checkbox, radio, and choice fields. Flatten
  removes `/AcroForm` from the catalog and strips widget annotations from pages.
- **`OverlayComposite`** — composites pre-rendered PDF pages (as Form XObjects) or
  raster images (as Image XObjects) onto existing pages with a placement rect.
- **`SignatureStamp`** — embeds PNG/JPEG as an Image XObject visual signature stamp.
  Alpha channels are composited onto white. Auto-generates non-colliding XObject names.
- **`PdfError`** — `#[non_exhaustive]` public error enum with variants for parse,
  serialize, invalid-field, image-decode, page-not-found, and internal errors.
- Forked from [lopdf](https://github.com/J-F-Liu/lopdf) 0.42.0 (MIT). lopdf
  internals are vendored as `pub(crate)` with three consolidated utilities:
  `compress::deflate` (unified FlateDecode), `image::decode_to_rgb` (unified alpha
  compositing), and `resources` (page Resources navigation + cross-doc object import).
