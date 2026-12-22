# Changelog

All notable changes are documented here.
Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
Versioning: [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.3] — 2026-12-22

### Fixed

- **LICENSE** — includes the copyright notice of lopdf (Copyright (c) 2016
  Junfeng Liu), which this crate is forked from. Earlier versions left it out.
  The license is still MIT. No code change.

## [0.1.2] — 2026-12-17

### Changed

- **README** — a short "Prefer not to write PDF code?" section points readers
  who don't need a library to FastYoke's free form builder, which generates a
  PDF of every submission. No code change.

## [0.1.1] — 2026-12-17

### Fixed

- **Flattened text keeps accented letters.** Text drawn into a flattened field
  is now encoded as `/WinAnsiEncoding`, the encoding of the Standard-14 fonts it
  uses, so Latin-1 letters (`é`, `ñ`, `ß`) and WinAnsi punctuation (`€`, `–`,
  curly quotes) are drawn. Before, every character outside printable ASCII
  became `?`. Characters those fonts cannot draw (CJK, Cyrillic, Greek, emoji)
  still become `?`.
- **Unflattened field values are proper PDF text strings.** `/V` is written as
  PDFDocEncoding for ASCII and UTF-16BE (with BOM) otherwise. Before, it was the
  raw UTF-8 bytes, which viewers misread for any non-ASCII value.
- **`Sanitizer` no longer leaves removed scripts in the file.** Removing an
  `/OpenAction`, `/AA` trigger or field `/A` dropped only the reference; the
  action object, and a `/JS` stream it pointed to, were still written by
  `to_bytes`. Objects that sanitizing makes unreachable are now deleted.
  Objects that were already unreachable are left alone.

### Changed

- Clippy and rustfmt cleanup in vendored lopdf code, with no behaviour change.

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
