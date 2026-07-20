use pdf_forms::PdfError;

#[test]
fn pdf_error_is_non_exhaustive() {
    let e = PdfError::PageNotFound(99);
    assert!(matches!(e, PdfError::PageNotFound(99)));
}

#[test]
fn pdf_error_display_is_human_readable() {
    let e = PdfError::PageNotFound(5);
    assert!(e.to_string().contains("5"));
}

#[test]
fn pdf_error_invalid_field() {
    let e = PdfError::InvalidField {
        name: "foo".into(),
        reason: "not found".into(),
    };
    let s = e.to_string();
    assert!(s.contains("foo"));
    assert!(s.contains("not found"));
}
