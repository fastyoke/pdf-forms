use crate::PdfError;

/// Decoded image ready for embedding in a PDF Image XObject.
pub(crate) struct RgbImage {
    pub width: u32,
    pub height: u32,
    /// Packed RGB bytes (3 bytes/pixel). Always exactly 3 * width * height bytes.
    pub data: Vec<u8>,
}

/// Decode PNG, JPEG, or WEBP bytes to packed RGB.
///
/// RGBA alpha channels are composited onto a white background before the alpha
/// channel is dropped. This is the correct behavior for embedding transparent
/// signature images into PDF — without compositing, the alpha byte is silently
/// dropped and images appear dark on viewers that don't honor transparency groups.
pub(crate) fn decode_to_rgb(bytes: &[u8]) -> Result<RgbImage, PdfError> {
    use image::ImageReader;
    use std::io::Cursor;

    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| PdfError::ImageDecode(e.to_string()))?;

    let img = reader
        .decode()
        .map_err(|e| PdfError::ImageDecode(e.to_string()))?;

    let rgba = img.into_rgba8();
    let (width, height) = rgba.dimensions();

    let mut rgb_data = Vec::with_capacity((width * height * 3) as usize);
    for pixel in rgba.pixels() {
        let [r, g, b, a] = pixel.0;
        let alpha = a as f32 / 255.0;
        rgb_data.push((alpha * r as f32 + (1.0 - alpha) * 255.0).round() as u8);
        rgb_data.push((alpha * g as f32 + (1.0 - alpha) * 255.0).round() as u8);
        rgb_data.push((alpha * b as f32 + (1.0 - alpha) * 255.0).round() as u8);
    }

    Ok(RgbImage {
        width,
        height,
        data: rgb_data,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_nonsense_bytes() {
        let result = decode_to_rgb(b"not an image");
        assert!(result.is_err());
        assert!(matches!(result, Err(PdfError::ImageDecode(_))));
    }

    #[test]
    fn decodes_tiny_rgb_png() {
        use image::{ImageBuffer, Rgb};
        let mut img: ImageBuffer<Rgb<u8>, _> = ImageBuffer::new(1, 1);
        img.put_pixel(0, 0, Rgb([255u8, 0, 0]));
        let mut png_bytes = Vec::new();
        img.write_to(
            &mut std::io::Cursor::new(&mut png_bytes),
            image::ImageFormat::Png,
        )
        .unwrap();

        let result = decode_to_rgb(&png_bytes).unwrap();
        assert_eq!(result.width, 1);
        assert_eq!(result.height, 1);
        assert_eq!(result.data.len(), 3);
        assert_eq!(result.data[0], 255); // red
        assert_eq!(result.data[1], 0); // green
        assert_eq!(result.data[2], 0); // blue
    }

    #[test]
    fn alpha_composited_on_white() {
        use image::{ImageBuffer, Rgba};
        let mut img: ImageBuffer<Rgba<u8>, _> = ImageBuffer::new(1, 1);
        img.put_pixel(0, 0, Rgba([255u8, 0, 0, 128])); // ~50% alpha red

        let mut png_bytes = Vec::new();
        img.write_to(
            &mut std::io::Cursor::new(&mut png_bytes),
            image::ImageFormat::Png,
        )
        .unwrap();

        let result = decode_to_rgb(&png_bytes).unwrap();
        assert_eq!(result.width, 1);
        assert_eq!(result.height, 1);

        // alpha=128/255≈0.502; composited on white:
        // R = 0.502*255 + 0.498*255 = 255 (red and white are both 255 in R)
        // G = 0.502*0   + 0.498*255 ≈ 127
        // B = 0.502*0   + 0.498*255 ≈ 127
        assert!(
            result.data[0] > 200,
            "R should be high (was {})",
            result.data[0]
        );
        assert!(
            result.data[1] > 50 && result.data[1] < 200,
            "G should be mid (was {})",
            result.data[1]
        );
        assert!(
            result.data[2] > 50 && result.data[2] < 200,
            "B should be mid (was {})",
            result.data[2]
        );
    }

    #[test]
    fn output_size_is_3_bytes_per_pixel() {
        use image::{ImageBuffer, Rgba};
        let mut img: ImageBuffer<Rgba<u8>, _> = ImageBuffer::new(2, 3);
        for pixel in img.pixels_mut() {
            *pixel = Rgba([100, 150, 200, 255]);
        }
        let mut png_bytes = Vec::new();
        img.write_to(
            &mut std::io::Cursor::new(&mut png_bytes),
            image::ImageFormat::Png,
        )
        .unwrap();

        let result = decode_to_rgb(&png_bytes).unwrap();
        assert_eq!(result.width, 2);
        assert_eq!(result.height, 3);
        assert_eq!(result.data.len(), 2 * 3 * 3); // 18 bytes
    }
}
