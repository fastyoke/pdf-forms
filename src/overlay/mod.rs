mod render;

use crate::{PdfDocument, PdfError, document::Rect};

/// A region to composite onto a page.
pub struct OverlayRegion {
    /// 1-based page number in the destination document.
    pub page: u32,
    /// Where to place the overlay (in destination page coordinates, PDF units).
    pub rect: Rect,
    /// Content to composite.
    pub content: OverlayContent,
}

/// Content for an overlay region.
pub enum OverlayContent {
    /// A single-page PDF to import as a Form XObject.
    ///
    /// The first page of the provided PDF bytes is used. The content is
    /// scaled to fill `rect` exactly.
    RenderedPage(Vec<u8>),
    /// PNG, JPEG, or WEBP image bytes to embed as an Image XObject.
    ///
    /// Decoded to RGB24 before embedding.
    Image(Vec<u8>),
}

/// Builder for compositing content onto existing PDF pages.
pub struct OverlayComposite<'a> {
    regions: &'a [OverlayRegion],
}

impl<'a> OverlayComposite<'a> {
    pub fn new(regions: &'a [OverlayRegion]) -> Self {
        Self { regions }
    }

    pub fn apply(&self, doc: &mut PdfDocument) -> Result<(), PdfError> {
        render::composite(&mut doc.0, self.regions)
    }
}
