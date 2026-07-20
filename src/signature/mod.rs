mod render;

use crate::{document::Rect, PdfDocument, PdfError};

/// Embeds an image as a visual signature mark on a PDF page.
///
/// The image is composited onto a white background (alpha → white)
/// before embedding, matching PDF viewer expectations for signature imagery.
pub struct SignatureStamp {
    image_bytes: Vec<u8>,
    page: u32,
    rect: Option<Rect>,
    name_hint: Option<String>,
}

impl SignatureStamp {
    /// Create a new stamp from image bytes (PNG, JPEG, or WEBP).
    pub fn new(image_bytes: Vec<u8>) -> Self {
        Self {
            image_bytes,
            page: 1,
            rect: None,
            name_hint: None,
        }
    }

    /// Set the 1-based page number to stamp (default: 1).
    pub fn at_page(mut self, page: u32) -> Self {
        self.page = page;
        self
    }

    /// Set the placement rect in PDF user units.
    ///
    /// Required — `apply()` will return `Err(PdfError::Internal)` if not called.
    pub fn at_rect(mut self, rect: Rect) -> Self {
        self.rect = Some(rect);
        self
    }

    /// Override the auto-generated XObject name (default: `Sig1`, `Sig2`, …).
    pub fn named(mut self, name: impl Into<String>) -> Self {
        self.name_hint = Some(name.into());
        self
    }

    /// Embed the signature image into `doc`.
    pub fn apply(&self, doc: &mut PdfDocument) -> Result<(), PdfError> {
        let rect = self.rect.ok_or_else(|| {
            PdfError::Internal(
                "SignatureStamp: must call .at_rect() before .apply()".into(),
            )
        })?;
        render::embed_signature(
            &mut doc.0,
            &self.image_bytes,
            self.page,
            rect,
            self.name_hint.as_deref(),
        )
    }
}
