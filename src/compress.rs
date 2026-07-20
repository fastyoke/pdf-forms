use flate2::{Compression, write::ZlibEncoder};
use std::io::Write as _;

/// Deflate `content` at the default compression level.
///
/// Returns `(compressed_bytes, filter_name)`.
/// Callers set `dict[b"Filter"] = Object::Name(filter_name.to_vec())`.
pub(crate) fn deflate(content: &[u8]) -> (Vec<u8>, &'static [u8]) {
    let mut encoder = ZlibEncoder::new(
        Vec::with_capacity(content.len() / 2 + 16),
        Compression::default(),
    );
    encoder.write_all(content).expect("in-memory write");
    let compressed = encoder.finish().expect("in-memory finish");
    (compressed, b"FlateDecode")
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::read::ZlibDecoder;
    use std::io::Read as _;

    #[test]
    fn deflate_round_trips() {
        let input = b"hello world hello world hello world";
        let (compressed, filter) = deflate(input);
        assert_eq!(filter, b"FlateDecode");
        assert!(
            compressed.len() < input.len(),
            "compressible input should compress"
        );

        // Verify round-trip by decompressing
        let mut decoder = ZlibDecoder::new(compressed.as_slice());
        let mut decoded = Vec::new();
        decoder.read_to_end(&mut decoded).unwrap();
        assert_eq!(decoded, input);
    }

    #[test]
    fn deflate_empty_input() {
        let (compressed, filter) = deflate(b"");
        assert_eq!(filter, b"FlateDecode");
        assert!(!compressed.is_empty(), "zlib header is always present");

        // Verify round-trip
        let mut decoder = ZlibDecoder::new(compressed.as_slice());
        let mut decoded = Vec::new();
        decoder.read_to_end(&mut decoded).unwrap();
        assert!(decoded.is_empty());
    }

    #[test]
    fn deflate_incompressible_input() {
        // Random-ish bytes that don't compress well
        let input: Vec<u8> = (0u8..255).collect();
        let (compressed, _) = deflate(&input);
        // We don't assert it's smaller (it won't be), just that it round-trips
        let mut decoder = ZlibDecoder::new(compressed.as_slice());
        let mut decoded = Vec::new();
        decoder.read_to_end(&mut decoded).unwrap();
        assert_eq!(decoded, input);
    }
}
