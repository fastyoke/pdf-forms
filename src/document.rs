use crate::lopdf_document::Document;
use crate::PdfError;

/// A parsed PDF document. All pdf-forms operations work through this type.
///
/// lopdf's `Document` is never exposed in the public API.
pub struct PdfDocument(pub(crate) Document);

/// Page dimensions in PDF user units (points; 1pt = 1/72 inch).
/// Origin is at the bottom-left of the page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageSize {
    pub width_pt: f32,
    pub height_pt: f32,
}

/// An axis-aligned rectangle in PDF user units.
/// Origin is at the bottom-left of the page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl PdfDocument {
    /// Parse a PDF from raw bytes.
    pub fn open(bytes: impl AsRef<[u8]>) -> Result<Self, PdfError> {
        Document::load_mem(bytes.as_ref())
            .map(PdfDocument)
            .map_err(|e| PdfError::Parse(e.to_string()))
    }

    /// Serialize the document back to bytes.
    pub fn to_bytes(&mut self) -> Result<Vec<u8>, PdfError> {
        let mut out = Vec::new();
        self.0
            .save_to(&mut out)
            .map_err(|e| PdfError::Serialize(e.to_string()))?;
        Ok(out)
    }

    /// Number of pages in the document (1-based count).
    pub fn page_count(&self) -> u32 {
        self.0.get_pages().len() as u32
    }

    /// Dimensions of the given page (1-based page number).
    ///
    /// Resolves the MediaBox by walking the Parent chain (depth-capped at 32)
    /// before falling back to an error. Correct for multi-page PDFs where the
    /// MediaBox lives on the page tree root node.
    pub fn page_size(&self, page: u32) -> Result<PageSize, PdfError> {
        let pages = self.0.get_pages();
        let page_id = pages
            .get(&page)
            .copied()
            .ok_or(PdfError::PageNotFound(page))?;

        // Walk up the page tree to find MediaBox (depth-capped at 32)
        let mut current_id = page_id;
        for _ in 0..32 {
            let obj = self
                .0
                .get_object(current_id)
                .map_err(|e| PdfError::Internal(e.to_string()))?;
            let dict = obj
                .as_dict()
                .map_err(|e| PdfError::Internal(e.to_string()))?;

            if let Ok(media_box) = dict.get(b"MediaBox") {
                let arr = media_box
                    .as_array()
                    .map_err(|e| PdfError::Internal(e.to_string()))?;
                if arr.len() == 4 {
                    let w = arr[2].as_float().unwrap_or(0.0)
                        - arr[0].as_float().unwrap_or(0.0);
                    let h = arr[3].as_float().unwrap_or(0.0)
                        - arr[1].as_float().unwrap_or(0.0);
                    return Ok(PageSize {
                        width_pt: w,
                        height_pt: h,
                    });
                }
            }

            // Climb to parent
            match dict.get(b"Parent").and_then(|o| o.as_reference()) {
                Ok(parent_id) => current_id = parent_id,
                Err(_) => break,
            }
        }

        Err(PdfError::Internal(format!(
            "page {page}: no MediaBox found in page tree"
        )))
    }
}
