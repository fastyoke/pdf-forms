use pdf_forms::{PdfDocument, PdfError};

#[test]
fn open_invalid_bytes_returns_parse_error() {
    let result = PdfDocument::open(b"not a pdf");
    assert!(matches!(result, Err(PdfError::Parse(_))));
}

#[test]
fn open_returns_pdf_document() {
    // Verify the type signature compiles — we'll test with a real PDF in later tasks
    let _: Result<PdfDocument, PdfError> = PdfDocument::open(b"not a pdf");
}
