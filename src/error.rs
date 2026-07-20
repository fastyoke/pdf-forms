use thiserror::Error;

/// All errors returned by the pdf-forms public API.
///
/// `#[non_exhaustive]` allows adding variants in minor releases.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum PdfError {
    /// The PDF bytes could not be parsed.
    #[error("PDF parse error: {0}")]
    Parse(String),

    /// The document could not be serialized to bytes.
    #[error("PDF serialize error: {0}")]
    Serialize(String),

    /// A field name in the FieldMap was not found in the document's AcroForm.
    #[error("invalid field '{name}': {reason}")]
    InvalidField { name: String, reason: String },

    /// An AcroForm field has a widget type not supported by pdf-forms.
    #[error("unsupported widget type: {0}")]
    UnsupportedWidget(String),

    /// Image bytes could not be decoded.
    #[error("image decode error: {0}")]
    ImageDecode(String),

    /// The requested page number does not exist in the document.
    #[error("page {0} not found")]
    PageNotFound(u32),

    /// An internal lopdf operation failed.
    #[error("internal PDF error: {0}")]
    Internal(String),
}

impl From<crate::lopdf_error::Error> for PdfError {
    fn from(e: crate::lopdf_error::Error) -> Self {
        PdfError::Internal(e.to_string())
    }
}
