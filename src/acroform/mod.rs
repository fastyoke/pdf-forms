//! AcroForm fill and flatten builder.
//!
//! Use [`AcroFormFiller`] to fill AcroForm field values and optionally flatten
//! them to a static page (removing the interactive form layer).

mod fields;
mod render;

pub use fields::{AcroField, WidgetType};

use std::collections::HashMap;

use crate::{PdfDocument, PdfError};

// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

/// Maps AcroForm field names to their intended fill values.
pub type FieldMap = HashMap<String, FieldValue>;

/// Value to write into an AcroForm field.
#[derive(Debug, Clone)]
pub enum FieldValue {
    /// Text value for `/Tx` (text) or `/Ch` (choice) fields.
    Text(String),
    /// Boolean tick for `/Btn` checkbox fields.
    Checkbox(bool),
    /// Selected export name for `/Btn` radio-button groups.
    Radio(String),
    /// Selected export value for `/Ch` (list-box / combo-box) fields.
    Choice(String),
}

/// PDF Standard Type 1 font family used when rendering text-field overlays.
#[derive(Debug, Clone, Copy, Default)]
pub enum AcroFont {
    /// Helvetica (the default).
    #[default]
    Helvetica,
    /// Helvetica Bold.
    HelveticaBold,
    /// Courier.
    Courier,
    /// Times Roman.
    TimesRoman,
}

impl AcroFont {
    /// The `/BaseFont` name bytes for this font, as used in the PDF font dict.
    pub(crate) fn base_font_name(self) -> &'static str {
        match self {
            AcroFont::Helvetica => "Helvetica",
            AcroFont::HelveticaBold => "Helvetica-Bold",
            AcroFont::Courier => "Courier",
            AcroFont::TimesRoman => "Times-Roman",
        }
    }
}

// ---------------------------------------------------------------------------
// Builder
// ---------------------------------------------------------------------------

/// Builder for filling and optionally flattening AcroForm fields.
///
/// # Example
///
/// ```ignore,no_run
/// use pdf_forms::{AcroFormFiller, FieldMap, FieldValue, PdfDocument};
///
/// # fn main() -> Result<(), pdf_forms::PdfError> {
/// let mut doc = PdfDocument::open(std::fs::read("form.pdf")?)?;
/// let mut fields = FieldMap::new();
/// fields.insert("FirstName".into(), FieldValue::Text("Ada".into()));
/// fields.insert("Agree".into(), FieldValue::Checkbox(true));
///
/// AcroFormFiller::new(&fields).flatten(true).apply(&mut doc)?;
/// std::fs::write("filled.pdf", doc.to_bytes()?)?;
/// # Ok(())
/// # }
/// ```
pub struct AcroFormFiller<'a> {
    fields: &'a FieldMap,
    font: AcroFont,
    flatten: bool,
    font_size: f32,
}

impl<'a> AcroFormFiller<'a> {
    /// Create a new filler with the given field map.
    ///
    /// Defaults: Helvetica font, `flatten = true`, `font_size = 10.0`.
    pub fn new(fields: &'a FieldMap) -> Self {
        Self {
            fields,
            font: AcroFont::Helvetica,
            flatten: true,
            font_size: 10.0,
        }
    }

    /// Override the font used for text-field overlay rendering.
    pub fn font(mut self, font: AcroFont) -> Self {
        self.font = font;
        self
    }

    /// Whether to flatten (remove the AcroForm layer) after filling.
    /// Defaults to `true`.
    pub fn flatten(mut self, v: bool) -> Self {
        self.flatten = v;
        self
    }

    /// Override the font size for text-field overlay rendering.
    /// When set to `0.0` (or negative), the size is auto-computed from the
    /// widget's bounding-box height (same behaviour as the default).
    pub fn font_size(mut self, size: f32) -> Self {
        self.font_size = size;
        self
    }

    /// Fill the document's AcroForm fields with the configured values,
    /// optionally flattening afterwards.
    ///
    /// Returns `Err(PdfError::InvalidField)` if any key in the `FieldMap`
    /// does not correspond to a field in the document.
    pub fn apply(&self, doc: &mut PdfDocument) -> Result<(), PdfError> {
        render::fill_and_flatten(
            &mut doc.0,
            self.fields,
            self.font,
            self.flatten,
            self.font_size,
        )
    }

    /// List all AcroForm fields in `doc` without mutating it.
    ///
    /// Returns an empty `Vec` when the document has no AcroForm dictionary.
    pub fn inspect(doc: &PdfDocument) -> Result<Vec<AcroField>, PdfError> {
        fields::collect_fields(&doc.0)
    }
}
