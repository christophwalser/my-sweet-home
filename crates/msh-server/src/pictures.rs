//! Smaller pictures for the viewer on the phone: most of what a home sends are photos of
//! materials, much finer than a small screen shows.

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageEncoder, ImageFormat, ImageReader, Limits};
use std::io::Cursor;

/// Longest side of a small picture in pixels, for a phone.
const LONGEST_SIDE: u32 = 1024;
/// Smaller files are sent as they are.
const WORTH_IT: usize = 64 * 1024;
const QUALITY: u8 = 80;
/// Memory for the pixels of a picture that is read.
const MAX_MEMORY: u64 = 256 * 1024 * 1024;

pub struct Small {
    pub data: Vec<u8>,
    pub content_type: &'static str,
}

/// The format of a file that can become smaller, at a glance.
pub fn picture(data: &[u8]) -> Option<ImageFormat> {
    let format = image::guess_format(data).ok()?;
    let known = matches!(format, ImageFormat::Jpeg | ImageFormat::Png);
    (known && data.len() >= WORTH_IT).then_some(format)
}

/// A smaller version of a picture; `None` if the file itself is the best to send: it is small,
/// no picture, or cannot be read.
pub fn small(data: &[u8]) -> Option<Small> {
    fitted(data, LONGEST_SIDE)
}

/// Like [`small`], with at most `longest_side` pixels.
pub fn fitted(data: &[u8], longest_side: u32) -> Option<Small> {
    let format = picture(data)?;
    let mut reader = ImageReader::with_format(Cursor::new(data), format);
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_MEMORY);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    // Not all kinds of files keep to the limits by themselves
    if decoder.total_bytes() > MAX_MEMORY {
        return None;
    }
    let (width, height) = decoder.dimensions();
    let is_large = width.max(height) > longest_side;
    // Making a photo of the same size again would only make it worse
    if !is_large && format == ImageFormat::Jpeg {
        return None;
    }
    // Not all kinds of files can say it
    let orientation = decoder.orientation().ok()?;
    let profile = decoder.icc_profile().ok()?;
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    if is_large {
        image = image.resize(longest_side, longest_side, FilterType::Triangle);
    }
    image.apply_orientation(orientation);
    let is_transparent =
        image.color().has_alpha() && image.to_rgba8().pixels().any(|p| p.0[3] < 255);
    let has_color = image.color().has_color();
    let image: DynamicImage = match (is_transparent, has_color) {
        (true, _) => image.to_rgba8().into(),
        (false, true) => image.to_rgb8().into(),
        (false, false) => image.to_luma8().into(),
    };
    // Colors described in another way than the pixels are now, e.g. for printing
    let fits = |p: &Vec<u8>| p.get(16..20) == Some(if has_color { b"RGB " } else { b"GRAY" });
    if !profile.as_ref().is_none_or(fits) {
        return None;
    }
    let mut out = Vec::new();
    let content_type = if is_transparent {
        write(&image, PngEncoder::new(&mut out), profile)?;
        "image/png"
    } else {
        write(
            &image,
            JpegEncoder::new_with_quality(&mut out, QUALITY),
            profile,
        )?;
        "image/jpeg"
    };
    (out.len() < data.len()).then_some(Small {
        data: out,
        content_type,
    })
}

fn write(image: &DynamicImage, mut to: impl ImageEncoder, profile: Option<Vec<u8>>) -> Option<()> {
    if let Some(profile) = profile {
        to.set_icc_profile(profile).ok()?;
    }
    image.write_with_encoder(to).ok()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use image::codecs::jpeg::JpegEncoder;
    use image::{DynamicImage, GenericImageView, ImageEncoder, ImageFormat, Rgb, Rgba, RgbaImage};
    use std::io::Cursor;

    /// A photo-like pattern: neither format can compress it to nothing. The left upper quarter
    /// is red.
    fn photo(width: u32, height: u32) -> DynamicImage {
        let mut seed = 1_u32;
        DynamicImage::ImageRgb8(image::RgbImage::from_fn(width, height, |x, y| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = (seed >> 27) as u8;
            if x < width / 2 && y < height / 2 {
                Rgb([220, noise, noise])
            } else {
                Rgb([noise, 100 + noise, 200])
            }
        }))
    }

    fn png(image: &DynamicImage) -> Vec<u8> {
        let mut data = Vec::new();
        image
            .write_to(&mut Cursor::new(&mut data), ImageFormat::Png)
            .unwrap();
        data
    }

    fn jpeg(image: &DynamicImage) -> Vec<u8> {
        let mut data = Vec::new();
        let encoder = JpegEncoder::new_with_quality(&mut data, 95);
        image.write_with_encoder(encoder).unwrap();
        data
    }

    pub(crate) fn large_jpeg() -> Vec<u8> {
        jpeg(&photo(2048, 1024))
    }

    fn read(small: &Small) -> DynamicImage {
        let format = ImageFormat::from_mime_type(small.content_type).unwrap();
        image::load_from_memory_with_format(&small.data, format).unwrap()
    }

    #[test]
    fn a_large_photo_becomes_small() {
        let data = large_jpeg();
        let s = small(&data).unwrap();
        assert_eq!(s.content_type, "image/jpeg");
        assert_eq!(read(&s).dimensions(), (1024, 512));
        assert!(s.data.len() < data.len() / 2);
    }

    #[test]
    fn transparent_pictures_stay_transparent() {
        let mut image: RgbaImage = photo(1500, 1500).to_rgba8();
        for (x, _, pixel) in image.enumerate_pixels_mut() {
            if x > 1000 {
                *pixel = Rgba([0, 0, 0, 0]);
            }
        }
        let s = small(&png(&DynamicImage::ImageRgba8(image))).unwrap();
        assert_eq!(s.content_type, "image/png");
        let image = read(&s);
        assert_eq!(image.dimensions(), (1024, 1024));
        assert_eq!(image.get_pixel(1000, 500)[3], 0);
        assert_eq!(image.get_pixel(100, 500)[3], 255);
    }

    #[test]
    fn a_png_without_transparency_becomes_a_photo() {
        // Many files have a channel for transparency that says "opaque" everywhere
        let image = DynamicImage::ImageRgba8(photo(800, 600).to_rgba8());
        let data = png(&image);
        let s = small(&data).unwrap();
        assert_eq!(s.content_type, "image/jpeg");
        assert_eq!(read(&s).dimensions(), (800, 600));
        assert!(s.data.len() < data.len());
    }

    #[test]
    fn a_photo_of_a_turned_camera_is_upright() {
        let mut data = Vec::new();
        let mut encoder = JpegEncoder::new_with_quality(&mut data, 95);
        // EXIF with one entry: orientation 6, the camera was turned by a quarter
        let exif = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
        encoder.set_exif_metadata(exif.to_vec()).unwrap();
        photo(2048, 1024).write_with_encoder(encoder).unwrap();
        let image = read(&small(&data).unwrap());
        assert_eq!(image.dimensions(), (512, 1024));
        // What was at the left top is at the right top
        assert!(image.get_pixel(400, 100)[0] > 150);
        assert!(image.get_pixel(100, 100)[0] < 100);
    }

    #[test]
    fn the_color_profile_is_kept_if_it_fits() {
        let mut profile = vec![0_u8; 200];
        profile[16..20].copy_from_slice(b"RGB ");
        let with = |profile: &[u8]| {
            let mut data = Vec::new();
            let mut encoder = JpegEncoder::new_with_quality(&mut data, 95);
            encoder.set_icc_profile(profile.to_vec()).unwrap();
            photo(1400, 1400).write_with_encoder(encoder).unwrap();
            data
        };
        let s = small(&with(&profile)).unwrap();
        assert!(s.data.windows(profile.len()).any(|w| w == profile));
        // Colors for printing: better the file as it is than wrong colors
        profile[16..20].copy_from_slice(b"CMYK");
        assert!(small(&with(&profile)).is_none());
    }

    #[test]
    fn other_files_are_sent_as_they_are() {
        let photo = photo(1024, 700);
        assert!(small(&jpeg(&photo)).is_none());
        let icon = png(&photo.crop_imm(0, 0, 64, 64));
        assert!(small(&icon).is_none());
        let large = large_jpeg();
        assert!(small(&large[..large.len() / 200]).is_none());
        assert!(small(b"v 0 0 0").is_none());
        assert!(small(b"").is_none());
    }

    #[test]
    fn a_picture_that_claims_to_be_huge_is_not_read() {
        let mut data = png(&photo(300, 300));
        assert!(small(&data).is_some());
        // Width and height of the header, with its checksum
        data[16..24].copy_from_slice(&[0, 0, 0xFF, 0xFF, 0, 0, 0xFF, 0xFF]);
        let crc = !data[12..29].iter().fold(!0_u32, |crc, byte| {
            (0..8).fold(crc ^ u32::from(*byte), |c, _| {
                (c >> 1) ^ (0xEDB8_8320 & (c & 1).wrapping_neg())
            })
        });
        data[29..33].copy_from_slice(&crc.to_be_bytes());
        let read = |limit: Option<u64>| {
            let mut limits = Limits::default();
            limits.max_alloc = limit;
            let mut reader = ImageReader::with_format(Cursor::new(&data), ImageFormat::Png);
            reader.limits(limits);
            reader.into_decoder().map(|d| d.dimensions())
        };
        // The header is fine: it is the limit that stops it
        assert_eq!(read(Some(u64::MAX)).unwrap(), (0xFFFF, 0xFFFF));
        assert!(small(&data).is_none());
    }

    #[test]
    fn a_photo_with_too_many_pixels_is_not_read() {
        let mut data = jpeg(&photo(600, 600));
        // Height and width in the header of the frame, 8000 and 12000: 288 MB of pixels
        let frame = data.windows(2).position(|w| w == [0xFF, 0xC0]).unwrap();
        data[frame + 5..frame + 9].copy_from_slice(&[0x1F, 0x40, 0x2E, 0xE0]);
        let reader = ImageReader::with_format(Cursor::new(&data), ImageFormat::Jpeg);
        assert_eq!(reader.into_dimensions().unwrap(), (12000, 8000));
        assert!(small(&data).is_none());
    }
}
