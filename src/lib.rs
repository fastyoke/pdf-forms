#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]
#![deny(clippy::all)]

pub mod acroform;
pub mod content;
pub mod encryption;
pub mod filters;
pub mod overlay;
pub mod sanitize;
pub mod signature;
pub mod xobject;
pub mod xref;

pub use acroform::{AcroField, AcroFont, AcroFormFiller, FieldMap, FieldValue, WidgetType};
pub use overlay::{OverlayComposite, OverlayContent, OverlayRegion};
pub use signature::SignatureStamp;

#[macro_use]
mod object;
mod lopdf_document;
mod document;
mod incremental_document;

mod compress;
mod image;
mod bookmarks;
mod cmap_section;
mod common_data_structures;
mod creator;
mod datetime;
mod destinations;
mod encodings;
mod error;
mod lopdf_error;
mod outlines;
mod processor;
mod toc;
mod writer;

mod load_options;
mod object_stream;
mod parser;
mod parser_aux;
mod reader;
mod save_options;

mod font;
mod resources;

pub(crate) use lopdf_document::Document;
pub use document::{PageSize, PdfDocument, Rect};
pub use object::{Dictionary, Object, ObjectId, Stream, StringFormat};

pub use error::PdfError;
pub use sanitize::Sanitizer;
pub use bookmarks::Bookmark;
pub use common_data_structures::{decode_text_string, text_string};
pub use destinations::Destination;
pub use encodings::{Encoding, encode_utf8, encode_utf16_be};
pub use encryption::{EncryptionState, EncryptionVersion, Permissions};
pub(crate) use lopdf_error::{Error, Result};
pub use incremental_document::IncrementalDocument;
pub use load_options::{FilterFunc, LoadOptions};
pub use object_stream::{ObjectStream, ObjectStreamBuilder, ObjectStreamConfig};
pub use outlines::Outline;
pub use reader::{PdfMetadata, Reader};
pub use save_options::{SaveOptions, SaveOptionsBuilder};
pub use toc::Toc;

pub use parser_aux::substr;
pub use parser_aux::substring;

pub use font::FontData;

/// Internal lopdf types exposed for integration-test fixture generation.
///
/// This module is `#[doc(hidden)]` and unstable. Do not depend on it in
/// production code — it may be removed in any release.
#[doc(hidden)]
pub mod _lopdf {
    pub use crate::lopdf_document::Document;
    pub use crate::object::{Dictionary, Object, ObjectId, Stream, StringFormat};
    pub use crate::lopdf_error::Error;
}
