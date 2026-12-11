//! Content-addressed thumbnail cache (SDS §6.1).

use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageReader, Limits, RgbImage};

use crate::identity::sha1_hex;

pub const SIZES: [u32; 3] = [64, 300, 640];

pub(crate) const MAX_BYTES: usize = 20 * 1024 * 1024;
const MAX_DIMENSION: u32 = 10_000;
const MAX_ALLOC: u64 = 256 * 1024 * 1024;
/// White text stays at AA contrast (4.5:1) on anything this dark.
const MAX_LUMINANCE: f32 = 0.18;

#[derive(Debug, Clone, PartialEq)]
pub struct Artwork {
    pub id: String,
    pub dominant_color: String,
}

pub fn file_name(id: &str, size: u32) -> String {
    format!("{id}_{size}.jpg")
}

/// Thumbnails written during one scan. Each distinct image is decoded once.
pub struct ArtworkCache {
    dir: PathBuf,
    done: Mutex<HashMap<String, Option<Artwork>>>,
}

impl ArtworkCache {
    pub fn new(dir: &Path) -> Self {
        Self {
            dir: dir.to_owned(),
            done: Mutex::new(HashMap::new()),
        }
    }

    /// `None` when the image cannot be decoded or stored.
    pub fn store(&self, bytes: &[u8]) -> Option<Artwork> {
        if bytes.len() > MAX_BYTES {
            return None;
        }
        let id = sha1_hex(bytes);
        let lock = || self.done.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(known) = lock().get(&id) {
            return known.clone();
        }
        let artwork = self.write(&id, bytes);
        lock().insert(id, artwork.clone());
        artwork
    }

    fn write(&self, id: &str, bytes: &[u8]) -> Option<Artwork> {
        let paths = SIZES.map(|size| self.dir.join(file_name(id, size)));
        if paths.iter().all(|path| path.exists()) {
            let small = image::open(&paths[0]).ok()?.to_rgb8();
            return Some(Artwork {
                id: id.to_owned(),
                dominant_color: dominant_color(&small),
            });
        }
        let image = decode(bytes)?;
        std::fs::create_dir_all(&self.dir).ok()?;
        let large = shrink(&image, SIZES[2]);
        let medium = shrink(&large, SIZES[1]);
        let small = shrink(&medium, SIZES[0]);
        for (thumbnail, path) in [&small, &medium, &large].into_iter().zip(&paths) {
            let mut jpeg = Vec::new();
            JpegEncoder::new_with_quality(&mut jpeg, 85)
                .encode_image(&thumbnail.to_rgb8())
                .ok()?;
            // Written aside and renamed, so a reader never sees half a file.
            let partial = path.with_extension(format!("{:?}.part", std::thread::current().id()));
            std::fs::write(&partial, jpeg).ok()?;
            std::fs::rename(&partial, path).ok()?;
        }
        Some(Artwork {
            id: id.to_owned(),
            dominant_color: dominant_color(&small.to_rgb8()),
        })
    }
}

fn decode(bytes: &[u8]) -> Option<DynamicImage> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_DIMENSION);
    limits.max_image_height = Some(MAX_DIMENSION);
    limits.max_alloc = Some(MAX_ALLOC);
    reader.limits(limits);
    reader.decode().ok()
}

/// Fits the image inside `size` × `size` without enlarging it.
fn shrink(image: &DynamicImage, size: u32) -> DynamicImage {
    if image.width() <= size && image.height() <= size {
        image.clone()
    } else {
        image.thumbnail(size, size)
    }
}

/// The most common colour, favouring saturated ones, darkened for white text.
fn dominant_color(image: &RgbImage) -> String {
    let mut buckets: HashMap<[u8; 3], (f32, [f32; 3])> = HashMap::new();
    for pixel in image.pixels() {
        let [r, g, b] = pixel.0;
        let (high, low) = (r.max(g).max(b), r.min(g).min(b));
        let saturation = f32::from(high - low) / f32::from(high.max(1));
        let weight = 0.1 + saturation * f32::from(high) / 255.0;
        let bucket = buckets.entry([r >> 5, g >> 5, b >> 5]).or_default();
        bucket.0 += weight;
        for (sum, channel) in bucket.1.iter_mut().zip([r, g, b]) {
            *sum += weight * f32::from(channel);
        }
    }
    let mut colour = buckets
        .into_iter()
        .max_by(|a, b| a.1.0.total_cmp(&b.1.0).then(a.0.cmp(&b.0)))
        .map_or([0.0; 3], |(_, (weight, sums))| sums.map(|sum| sum / weight));
    while luminance(colour.map(f32::floor)) > MAX_LUMINANCE {
        colour = colour.map(|channel| channel * 0.9);
    }
    let [r, g, b] = colour.map(|channel| channel as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// WCAG relative luminance.
fn luminance(colour: [f32; 3]) -> f32 {
    let [r, g, b] = colour.map(|channel| {
        let channel = channel / 255.0;
        if channel <= 0.03928 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

#[cfg(test)]
pub(crate) fn png(width: u32, height: u32, colour: [u8; 3]) -> Vec<u8> {
    let image = RgbImage::from_pixel(width, height, image::Rgb(colour));
    let mut bytes = Cursor::new(Vec::new());
    image.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    bytes.into_inner()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_every_size_without_enlarging() {
        let dir = tempfile::tempdir().unwrap();
        let cache = ArtworkCache::new(dir.path());
        let artwork = cache.store(&png(400, 400, [255, 0, 0])).unwrap();
        let width = |size| {
            image::open(dir.path().join(file_name(&artwork.id, size)))
                .unwrap()
                .width()
        };
        assert_eq!((width(64), width(300), width(640)), (64, 300, 400));
        // A fresh cache finds the same files again.
        let again = ArtworkCache::new(dir.path()).store(&png(400, 400, [255, 0, 0]));
        assert_eq!(again.unwrap().id, artwork.id);
    }

    #[test]
    fn header_colour_keeps_white_text_readable() {
        for colour in [[255, 255, 255], [255, 255, 0], [10, 20, 30]] {
            let image = RgbImage::from_pixel(8, 8, image::Rgb(colour));
            let hex = dominant_color(&image);
            let channel = |at| f32::from(u8::from_str_radix(&hex[at..at + 2], 16).unwrap());
            let contrast = 1.05 / (luminance([channel(1), channel(3), channel(5)]) + 0.05);
            assert!(contrast >= 4.5, "{hex}");
        }
    }

    #[test]
    fn refuses_what_is_not_an_image() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(ArtworkCache::new(dir.path()).store(b"not an image"), None);
    }
}
