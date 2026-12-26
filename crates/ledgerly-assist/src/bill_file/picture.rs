//! The picture of a scanned page: taking it out of the PDF and turning it upright.

use image::metadata::Orientation;
use image::{DynamicImage, GrayImage, ImageFormat, RgbImage};
use lopdf::{Document, Object, Stream};

use super::font::entry;
use super::matrix::Matrix;
use super::{BillFileError, MAX_IMAGE_PIXELS, as_png, check_size, decode_picture};

/// How a picture's pixels are laid out in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Colour {
    Grey,
    Rgb,
}

/// The page's picture as an upright PNG. `place` takes the unit square to the page, y down.
pub(super) fn upright(
    doc: &Document,
    stream: &Stream,
    place: Matrix,
    page: u32,
) -> Result<Vec<u8>, BillFileError> {
    let unreadable = |reason: &str| BillFileError::UnreadablePage {
        page,
        reason: reason.to_owned(),
    };
    let turn = turn_of(place).ok_or_else(|| unreadable("its picture is set at an angle"))?;
    let filters = if stream.dict.has(b"Filter") {
        stream
            .filters()
            .map_err(|_| unreadable("its picture is damaged"))?
    } else {
        Vec::new()
    };
    let mut image = match filters.as_slice() {
        // A PDF shows a JPEG as it is stored, whatever its EXIF orientation says.
        [b"DCTDecode" | b"DCT"] => decode_picture(&stream.content, ImageFormat::Jpeg, false)?,
        [] | [b"FlateDecode" | b"Fl" | b"LZWDecode" | b"LZW" | b"RunLengthDecode"] => {
            raw(doc, stream, page)?
        }
        [b"CCITTFaxDecode" | b"CCF" | b"JBIG2Decode" | b"JPXDecode"] => {
            return Err(unreadable(
                "its picture is in a fax or JPEG 2000 form the reader does not open; save the \
                 page as a PNG or JPEG",
            ));
        }
        _ => {
            return Err(unreadable(
                "its picture is packed in a way the reader does not open",
            ));
        }
    };
    image.apply_orientation(turn);
    as_png(&image)
}

/// How to turn the stored picture so that it stands as the page shows it. `None` for a picture
/// that is neither level nor upright.
fn turn_of(place: Matrix) -> Option<Orientation> {
    let (across, down) = ((place.a, place.b), (-place.c, -place.d));
    // A side may lean by a hundredth.
    let level = |(along, side): (i64, i64)| side.abs() <= along.abs() / 100;
    let flat = level(across) && level((down.1, down.0));
    let stood = level((across.1, across.0)) && level(down);
    Some(match (flat, stood) {
        (true, false) => match (across.0 > 0, down.1 > 0) {
            (true, true) => Orientation::NoTransforms,
            (false, false) => Orientation::Rotate180,
            (false, true) => Orientation::FlipHorizontal,
            (true, false) => Orientation::FlipVertical,
        },
        (false, true) => match (across.1 > 0, down.0 > 0) {
            (true, false) => Orientation::Rotate90,
            (false, true) => Orientation::Rotate270,
            (true, true) => Orientation::Rotate90FlipH,
            (false, false) => Orientation::Rotate270FlipH,
        },
        (true, true) | (false, false) => return None,
    })
}

/// A picture stored as plain pixels: grey or RGB of eight bits, or black and white.
fn raw(doc: &Document, stream: &Stream, page: u32) -> Result<DynamicImage, BillFileError> {
    let unreadable = |reason: &str| BillFileError::UnreadablePage {
        page,
        reason: reason.to_owned(),
    };
    let whole = |key: &[u8]| {
        entry(doc, &stream.dict, key)
            .and_then(|o| o.as_i64().ok())
            .and_then(|v| u32::try_from(v).ok())
    };
    let (Some(width), Some(height)) = (whole(b"Width"), whole(b"Height")) else {
        return Err(unreadable("its picture has no size"));
    };
    check_size(width, height)?;
    let mask = entry(doc, &stream.dict, b"ImageMask")
        .and_then(|o| o.as_bool().ok())
        .unwrap_or(false);
    let bits = if mask {
        1
    } else {
        whole(b"BitsPerComponent").unwrap_or(8)
    };
    let colour = if mask {
        Some(Colour::Grey)
    } else {
        entry(doc, &stream.dict, b"ColorSpace").and_then(|o| colour_of(doc, o))
    };
    let (Some(colour), 1 | 8) = (colour, bits) else {
        return Err(unreadable(
            "its picture is in a colour form the reader does not open",
        ));
    };
    let most = usize::try_from(MAX_IMAGE_PIXELS)
        .unwrap_or(usize::MAX)
        .saturating_mul(3)
        .saturating_add(1024 * 1024);
    let data = if stream.dict.has(b"Filter") {
        stream.decompressed_content_with_limit(most)
    } else {
        Ok(stream.content.clone())
    }
    .map_err(|_| unreadable("its picture is damaged or unpacks to too much"))?;
    // `Decode [1 0]` swaps black and white. In a mask a 0 is where ink goes.
    let swapped = entry(doc, &stream.dict, b"Decode")
        .and_then(|o| o.as_array().ok())
        .and_then(|a| a.first())
        .and_then(super::matrix::number)
        .is_some_and(|v| v > 0);
    build(&data, (width, height), colour, bits, swapped)
        .ok_or_else(|| unreadable("its picture is shorter than its size says"))
}

fn build(
    data: &[u8],
    (width, height): (u32, u32),
    colour: Colour,
    bits: u32,
    swapped: bool,
) -> Option<DynamicImage> {
    let swap = |v: u8| if swapped { 255 - v } else { v };
    let pixels = usize::try_from(u64::from(width) * u64::from(height)).ok()?;
    match (colour, bits) {
        (Colour::Rgb, 8) => {
            let data = data.get(..pixels.checked_mul(3)?)?;
            RgbImage::from_raw(width, height, data.iter().map(|v| swap(*v)).collect())
                .map(DynamicImage::ImageRgb8)
        }
        (Colour::Grey, 8) => {
            let data = data.get(..pixels)?;
            GrayImage::from_raw(width, height, data.iter().map(|v| swap(*v)).collect())
                .map(DynamicImage::ImageLuma8)
        }
        (Colour::Grey, 1) => {
            let across = usize::try_from(width).ok()?;
            let stride = across.div_ceil(8);
            let data = data.get(..stride.checked_mul(usize::try_from(height).ok()?)?)?;
            let mut out = Vec::with_capacity(pixels);
            for row in data.chunks(stride) {
                let bits = row
                    .iter()
                    .flat_map(|byte| (0..8).rev().map(move |n| byte >> n & 1));
                out.extend(bits.take(across).map(|b| swap(b * 255)));
            }
            GrayImage::from_raw(width, height, out).map(DynamicImage::ImageLuma8)
        }
        _ => None,
    }
}

fn colour_of(doc: &Document, space: &Object) -> Option<Colour> {
    if let Ok(name) = space.as_name() {
        return match name {
            b"DeviceGray" | b"CalGray" | b"G" => Some(Colour::Grey),
            b"DeviceRGB" | b"CalRGB" | b"RGB" => Some(Colour::Rgb),
            _ => None,
        };
    }
    let list = space.as_array().ok()?;
    match list.first()?.as_name().ok()? {
        b"CalGray" => Some(Colour::Grey),
        b"CalRGB" => Some(Colour::Rgb),
        b"ICCBased" => {
            let (_, profile) = doc.dereference(list.get(1)?).ok()?;
            match profile
                .as_stream()
                .ok()?
                .dict
                .get(b"N")
                .ok()?
                .as_i64()
                .ok()?
            {
                1 => Some(Colour::Grey),
                3 => Some(Colour::Rgb),
                _ => None,
            }
        }
        _ => None,
    }
}
