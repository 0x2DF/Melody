//! Profile pictures: a small square JPEG, made before upload and again after
//! download, so nothing but pixels is ever stored or shown.

use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageReader, Limits};

use crate::error::{AppError, Result};

/// The largest picture accepted from the user.
pub const MAX_INPUT: u64 = 10 * 1024 * 1024;
/// The bucket's own limit.
pub const MAX_STORED: usize = 1024 * 1024;

const SIZE: u32 = 256;
const MAX_DIMENSION: u32 = 10_000;
const MAX_ALLOC: u64 = 256 * 1024 * 1024;

fn unreadable() -> AppError {
    AppError::new(
        "AVATAR_UNREADABLE",
        "That picture could not be read. Choose a PNG or JPEG file.",
    )
}

pub fn prepare(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| unreadable())?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_DIMENSION);
    limits.max_image_height = Some(MAX_DIMENSION);
    limits.max_alloc = Some(MAX_ALLOC);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|_| unreadable())?;
    let orientation = decoder.orientation().map_err(|_| unreadable())?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(|_| unreadable())?;
    image.apply_orientation(orientation);

    let side = image.width().min(image.height());
    let square = image.crop_imm(
        (image.width() - side) / 2,
        (image.height() - side) / 2,
        side,
        side,
    );
    let small = square.resize_exact(SIZE.min(side), SIZE.min(side), FilterType::Triangle);
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, 85)
        .encode_image(&small.to_rgb8())
        .map_err(|_| unreadable())?;
    Ok(jpeg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crops_and_shrinks_to_a_square_jpeg() {
        let mut png = Vec::new();
        DynamicImage::new_rgb8(800, 400)
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let jpeg = prepare(&png).unwrap();
        let out = image::load_from_memory_with_format(&jpeg, image::ImageFormat::Jpeg).unwrap();
        assert_eq!((out.width(), out.height()), (256, 256));
    }

    #[test]
    fn refuses_what_is_not_a_picture() {
        assert_eq!(prepare(b"<svg/>").unwrap_err().code, "AVATAR_UNREADABLE");
    }
}
