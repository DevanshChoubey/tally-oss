//! Opening a bill's file: a PNG or JPEG photo, or a PDF.
//!
//! A photo is decoded within limits, turned the way its EXIF orientation says, and handed on as a
//! PNG for the OCR reader, which [`read_turned`] turns where it lies on its side or its head.
//! A PDF's text layer is read with the place of every word; a page that is only a picture is
//! handed on as one.
//!
//! # How sure a PDF's text is
//!
//! A text layer is no recognition: the characters are the ones the supplier's program wrote. But
//! a value read from it is still a transcription, and two things can be wrong with it: a font can
//! map its shapes to other characters than the eye sees, and a text can be there that is not
//! seen. So:
//!
//! - text that is drawn visibly, in characters its font names, has [`PDF_TEXT_PERMILLE`]: above
//!   the threshold that keeps a value, below the 1000 that only a person's confirmation gives;
//!   Characters are not meaning: the bill reader keeps this confidence only for a value printed in
//!   one text with its label, or borne out by the bill's own sums (`ocr/agree.rs`);
//! - text that may not be what is seen has the needs-review confidence, 0: text drawn invisibly
//!   (what a scanner's own OCR leaves behind the picture), in white, under a picture painted
//!   later, or in an optional layer; any text with a character its font does not name; and any
//!   in Devanagari or another script of India, where the order of the shapes drawn is not that of
//!   the letters.
//!
//! # What a hostile file can cost
//!
//! The file, its pages, streams, objects, operators and characters are each limited, and a PDF is
//! read on a thread of its own with a deadline, so the caller neither hangs nor falls with it.

use std::io::Cursor;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
use ledgerly_core::{CancelToken, Unsupported};

use crate::cloud::media_type_of;
use crate::ocr::{OcrLine, OcrOutput};
use crate::ocr_models::BillOcr;
use crate::seam::AssistError;

mod cmap;
mod font;
mod matrix;
mod metrics;
mod pdf;
mod picture;
mod text;
mod turn;

pub use turn::{PageTurn, read_turned};

/// The confidence of a PDF's visible text (see the module's note).
pub const PDF_TEXT_PERMILLE: u16 = 900;

/// The largest file opened.
pub const MAX_FILE_BYTES: usize = 25 * 1024 * 1024;
/// The most pages of a PDF read. A bill longer than this is refused, never cut short.
pub const MAX_PDF_PAGES: usize = 20;
/// The largest side of a picture, in pixels.
pub const MAX_IMAGE_SIDE: u32 = 16_000;
/// The most pixels of a picture (a phone's camera takes 12 to 50 million).
pub const MAX_IMAGE_PIXELS: u64 = 64_000_000;
/// The longest a PDF may take to read.
const PDF_DEADLINE: Duration = Duration::from_secs(20);

/// Why a bill's file was not opened.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BillFileError {
    /// The person stopped it.
    #[error("cancelled")]
    Cancelled,
    /// Neither a PNG, a JPEG nor a PDF.
    #[error("it is not a PNG or JPEG picture or a PDF")]
    NotABill,
    /// The file is larger than [`MAX_FILE_BYTES`].
    #[error("the file is larger than {} MB", MAX_FILE_BYTES / 1024 / 1024)]
    TooLarge,
    /// The picture has more pixels than the reader takes.
    #[error(
        "the picture is {width} by {height} pixels, more than the reader takes; save it smaller"
    )]
    PictureTooLarge {
        /// Width in pixels.
        width: u32,
        /// Height in pixels.
        height: u32,
    },
    /// The picture does not decode.
    #[error("the picture does not open: {reason}")]
    DamagedPicture {
        /// What the decoder said.
        reason: String,
    },
    /// The PDF opens only with a password.
    #[error("the PDF asks for a password; save a copy without one")]
    PdfPassword,
    /// The PDF is not readable as one.
    #[error("the PDF is damaged: {reason}")]
    DamagedPdf {
        /// What is wrong.
        reason: String,
    },
    /// The PDF has more than [`MAX_PDF_PAGES`] pages.
    #[error("the PDF has {pages} pages; the reader takes at most {MAX_PDF_PAGES}")]
    TooManyPages {
        /// Its pages.
        pages: usize,
    },
    /// The PDF passes one of the reader's limits.
    #[error("the PDF is too large or complex to read: {what}")]
    TooComplex {
        /// Which limit.
        what: String,
    },
    /// A page has neither text nor one picture the reader can take.
    #[error("page {page} of the PDF cannot be read: {reason}")]
    UnreadablePage {
        /// The page (1-based).
        page: u32,
        /// Why.
        reason: String,
    },
}

impl From<BillFileError> for AssistError {
    fn from(e: BillFileError) -> Self {
        match e {
            BillFileError::Cancelled => AssistError::Cancelled,
            other @ (BillFileError::NotABill
            | BillFileError::TooLarge
            | BillFileError::PictureTooLarge { .. }
            | BillFileError::DamagedPicture { .. }
            | BillFileError::PdfPassword
            | BillFileError::DamagedPdf { .. }
            | BillFileError::TooManyPages { .. }
            | BillFileError::TooComplex { .. }
            | BillFileError::UnreadablePage { .. }) => AssistError::Unsupported(Unsupported {
                what: "reading this file".to_owned(),
                reason: other.to_string(),
            }),
        }
    }
}

/// What a page of a bill holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageContent {
    /// The words of a PDF's text layer. Boxes are in half points (144 to the inch) from the
    /// page's top left corner, the page turned as it is shown.
    Text(Vec<OcrLine>),
    /// A picture to read with OCR, upright, as a PNG.
    Picture {
        /// The PNG file's bytes.
        png: Vec<u8>,
    },
}

/// One page of a bill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BillPage {
    /// Its number (1-based).
    pub number: u32,
    /// What it holds.
    pub content: PageContent,
}

/// Opens a bill's file: one page for a photo, every page for a PDF.
///
/// # Errors
/// [`BillFileError`] for a file that is no bill, is damaged, needs a password or passes a limit.
pub fn open_bill(bytes: &[u8], cancel: &CancelToken) -> Result<Vec<BillPage>, BillFileError> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(BillFileError::TooLarge);
    }
    match media_type_of(bytes) {
        Some("image/png") => photo(bytes, ImageFormat::Png),
        Some("image/jpeg") => photo(bytes, ImageFormat::Jpeg),
        Some("application/pdf") => open_pdf(bytes.to_vec(), cancel, PDF_DEADLINE),
        _ => Err(BillFileError::NotABill),
    }
}

/// Reads a bill's file into OCR lines: a PDF's text layer as it is, pictures through `ocr`,
/// each turned the way it reads ([`read_turned`], which also says how).
///
/// # Errors
/// [`AssistError::Unsupported`] for a file [`open_bill`] refuses, or a picture with no OCR reader
/// to read it; what `ocr` returns for a picture it fails on; [`AssistError::Cancelled`].
pub fn read_bill_file(
    bytes: &[u8],
    sha256: &str,
    ocr: Option<&dyn BillOcr>,
    cancel: &CancelToken,
) -> Result<OcrOutput, AssistError> {
    let mut lines = Vec::new();
    for page in open_bill(bytes, cancel)? {
        if cancel.is_cancelled() {
            return Err(AssistError::Cancelled);
        }
        match page.content {
            PageContent::Text(words) => lines.extend(words),
            PageContent::Picture { png } => {
                let Some(reader) = ocr else {
                    return Err(AssistError::Unsupported(Unsupported {
                        what: format!("reading page {}", page.number),
                        reason: "it is a picture, and no OCR reader is set up".to_owned(),
                    }));
                };
                let (read, _) =
                    read_turned(&png, |png| reader.read_png(png, sha256, cancel), cancel)?;
                lines.extend(read.lines.into_iter().map(|line| OcrLine {
                    page: page.number,
                    ..line
                }));
            }
        }
    }
    Ok(OcrOutput {
        doc_hash: sha256.to_owned(),
        lines,
    })
}

fn photo(bytes: &[u8], format: ImageFormat) -> Result<Vec<BillPage>, BillFileError> {
    let image = decode_picture(bytes, format, true)?;
    Ok(vec![BillPage {
        number: 1,
        content: PageContent::Picture {
            png: as_png(&image)?,
        },
    }])
}

fn damaged(e: &dyn std::fmt::Display) -> BillFileError {
    BillFileError::DamagedPicture {
        reason: e.to_string(),
    }
}

/// Refuses a picture by its stated size, before any memory is taken for its pixels.
fn check_size(width: u32, height: u32) -> Result<(), BillFileError> {
    let pixels = u64::from(width) * u64::from(height);
    if width > MAX_IMAGE_SIDE || height > MAX_IMAGE_SIDE || pixels > MAX_IMAGE_PIXELS {
        return Err(BillFileError::PictureTooLarge { width, height });
    }
    Ok(())
}

/// Decodes a PNG or JPEG within the limits; `by_exif` turns it as its EXIF orientation says.
pub(crate) fn decode_picture(
    bytes: &[u8],
    format: ImageFormat,
    by_exif: bool,
) -> Result<DynamicImage, BillFileError> {
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    // The size is checked by its own error below; the decoder's limits bound what it allocates.
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_IMAGE_PIXELS * 8);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|e| damaged(&e))?;
    let (width, height) = decoder.dimensions();
    check_size(width, height)?;
    // A photo with no orientation, or one that does not parse, is shown as it is stored.
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder).map_err(|e| damaged(&e))?;
    if by_exif {
        image.apply_orientation(orientation);
    }
    Ok(image)
}

/// The picture as a PNG in eight-bit colour or grey, which every OCR reader here takes.
fn as_png(image: &DynamicImage) -> Result<Vec<u8>, BillFileError> {
    let plain = if image.color().has_color() {
        DynamicImage::ImageRgb8(image.to_rgb8())
    } else {
        DynamicImage::ImageLuma8(image.to_luma8())
    };
    let mut out = Cursor::new(Vec::new());
    plain
        .write_to(&mut out, ImageFormat::Png)
        .map_err(|e| damaged(&e))?;
    Ok(out.into_inner())
}

/// Reads a PDF on a thread of its own, so that a file made to hang or crash the parser costs the
/// caller an error and no more.
fn open_pdf(
    bytes: Vec<u8>,
    cancel: &CancelToken,
    deadline: Duration,
) -> Result<Vec<BillPage>, BillFileError> {
    let (send, receive) = channel();
    let ends = Instant::now().checked_add(deadline);
    let stop = cancel.clone();
    std::thread::Builder::new()
        .name("bill-pdf".to_owned())
        .stack_size(16 * 1024 * 1024)
        .spawn(move || {
            let _sent = send.send(pdf::read(&bytes, &stop, ends));
        })
        .map_err(|e| BillFileError::DamagedPdf {
            reason: format!("no thread to read it on: {e}"),
        })?;
    loop {
        match receive.recv_timeout(Duration::from_millis(50)) {
            Ok(read) => return read,
            Err(RecvTimeoutError::Disconnected) => {
                return Err(BillFileError::DamagedPdf {
                    reason: "the PDF reader stopped on it".to_owned(),
                });
            }
            Err(RecvTimeoutError::Timeout) => {
                if cancel.is_cancelled() {
                    return Err(BillFileError::Cancelled);
                }
                if ends.is_none_or(|e| Instant::now() > e) {
                    return Err(BillFileError::TooComplex {
                        what: "it takes too long to read".to_owned(),
                    });
                }
            }
        }
    }
}
