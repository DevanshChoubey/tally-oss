//! The company's logo (round s110): a PNG image checked and decoded once, printed at the head of
//! a document. The image is part of the PDF; nothing is fetched from anywhere.
//!
//! The limits are ours, no source sets one: they keep a company file and a printed file small and
//! stop a small file that decodes to a huge picture.

use std::fmt;
use std::io::Cursor;
use std::sync::Arc;

use image::codecs::png::PngDecoder;
use image::{DynamicImage, ImageDecoder, Limits};

use crate::template::PrintError;

/// The largest logo file taken: 100 KB.
pub const MAX_LOGO_BYTES: usize = 100 * 1024;

/// The most pixels a logo may be wide or high.
pub const MAX_LOGO_SIDE: u32 = 2_000;

/// The box a logo prints in, in points: it is scaled to fit, its shape kept.
const BOX_WIDTH: u32 = 140;
/// The height of that box.
const BOX_HEIGHT: u32 = 50;

/// The first eight bytes of every PNG file (W3C PNG specification, section 5.2).
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

/// A logo ready to print: its pixels on white paper.
#[derive(Clone)]
pub struct Logo {
    width: u32,
    height: u32,
    rgb: Arc<[u8]>,
}

impl fmt::Debug for Logo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Logo({} x {})", self.width, self.height)
    }
}

impl PartialEq for Logo {
    fn eq(&self, other: &Self) -> bool {
        self.width == other.width
            && self.height == other.height
            && (Arc::ptr_eq(&self.rgb, &other.rgb) || self.rgb == other.rgb)
    }
}

impl Eq for Logo {}

fn refused(reason: impl Into<String>) -> PrintError {
    PrintError::Logo {
        reason: reason.into(),
    }
}

/// One colour of a pixel of opacity `alpha` on white, rounded to the nearest.
fn on_white(colour: u8, alpha: u8) -> u8 {
    let (c, a) = (u32::from(colour), u32::from(alpha));
    let mixed = (c * a + 255 * (255 - a) + 127) / 255;
    u8::try_from(mixed).unwrap_or(u8::MAX)
}

impl Logo {
    /// Reads a PNG file of at most [`MAX_LOGO_BYTES`] and [`MAX_LOGO_SIDE`] pixels a side.
    /// Transparent parts are shown on white, as they print.
    ///
    /// # Errors
    /// [`PrintError::Logo`] saying what is wrong with the file.
    pub fn from_png(bytes: &[u8]) -> Result<Self, PrintError> {
        if bytes.len() > MAX_LOGO_BYTES {
            return Err(refused(format!(
                "the file has {} bytes; the most taken is {MAX_LOGO_BYTES}",
                bytes.len()
            )));
        }
        if !bytes.starts_with(&PNG_SIGNATURE) {
            return Err(refused("the file is not a PNG image"));
        }
        let broken = |e: image::ImageError| refused(format!("the PNG file cannot be read: {e}"));
        let decoder =
            PngDecoder::with_limits(Cursor::new(bytes), Limits::default()).map_err(broken)?;
        // The size is read from the head of the file, before any pixel is decoded.
        let (width, height) = decoder.dimensions();
        if width == 0 || height == 0 || width > MAX_LOGO_SIDE || height > MAX_LOGO_SIDE {
            return Err(refused(format!(
                "the image is {width} by {height} pixels; the most taken is {MAX_LOGO_SIDE} by \
                 {MAX_LOGO_SIDE}"
            )));
        }
        let pixels = DynamicImage::from_decoder(decoder)
            .map_err(broken)?
            .to_rgba8();
        let rgb: Vec<u8> = pixels
            .pixels()
            .flat_map(|p| {
                let [r, g, b, a] = p.0;
                [on_white(r, a), on_white(g, a), on_white(b, a)]
            })
            .collect();
        Ok(Self {
            width,
            height,
            rgb: rgb.into(),
        })
    }

    /// Width in pixels.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height in pixels.
    #[must_use]
    pub fn height(&self) -> u32 {
        self.height
    }

    /// The pixels row by row from the top left: red, green and blue, one byte each.
    #[must_use]
    pub fn rgb(&self) -> &[u8] {
        &self.rgb
    }

    /// The width and height it prints at, in points: the largest that fits the box with the shape
    /// kept, rounded down, and at least one point.
    pub(crate) fn printed_size(&self) -> (i32, i32) {
        let (w, h) = (self.width.max(1), self.height.max(1));
        // Both sides are at most 2,000, so no product here passes u32.
        let by_width = BOX_WIDTH.saturating_mul(h) / w;
        let (pw, ph) = if by_width <= BOX_HEIGHT {
            (BOX_WIDTH, by_width)
        } else {
            (BOX_HEIGHT.saturating_mul(w) / h, BOX_HEIGHT)
        };
        let points = |v: u32| i32::try_from(v.max(1)).unwrap_or(i32::MAX);
        (points(pw), points(ph))
    }
}
