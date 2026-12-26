//! The ocrs model files (owner decision 2026-11-27: OCR is `ocrs`, pure Rust).
//!
//! `ocrs` needs two model files, a text detection model and a text recognition model. They are
//! not shipped and never downloaded on their own: the user asks for the download, the files come
//! from the fixed URLs in [`OCR_MODEL_FILES`] (the ones the `ocrs` 0.14.0 crate's
//! `examples/download-models.sh` names), and each file is kept only when its SHA-256 matches the
//! checksum recorded here. The checksums are those of the files the coordinator fetched once with
//! the owner's permission on 2026-11-27 (2,499,479 and 9,713,177 bytes). A file with no recorded
//! checksum is refused before any request.
//!
//! [`ocr_models_status`] says whether the files in a folder load. Missing or unloadable files are
//! [`ProviderStatus::NotInstalled`], with the reason in words the screen shows.
//!
//! [`OcrModels::read_png`] reads a PNG bill with the loaded models into an [`OcrOutput`], one
//! [`OcrLine`] per stretch of text `ocrs` recognised with no column's gap in it, boxed by its
//! characters. `ocrs` gives no confidence, so
//! every line carries [`OCRS_CONFIDENCE_PERMILLE`], the lowest ("needs review", owner decision
//! 2026-11-27): the validator keeps none of these values until the person confirms each one.

use std::fmt;
use std::io::Write as _;
use std::path::Path;
use std::time::Duration;

use sha2::{Digest, Sha256};

use ledgerly_core::{CancelToken, Decimal};
use ocrs::TextItem as _;
use rten_imageproc::RotatedRect;

use crate::AssistError;
use crate::bill_file::decode_picture;
use crate::ocr::{OcrLine, OcrOutput};
use crate::provider::{ProviderInfo, ProviderPlace, ProviderStatus};

/// One model file: its name in the models folder, where it is downloaded from, and the SHA-256
/// (lower-case hex) it must have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OcrModelFile {
    /// The file name in the models folder.
    pub name: &'static str,
    /// The fixed https URL it is downloaded from.
    pub url: &'static str,
    /// Its SHA-256, lower-case hex. `None` while no checksum is recorded: the download refuses.
    pub sha256: Option<&'static str>,
}

/// The two files `ocrs` needs, detection first.
pub const OCR_MODEL_FILES: [OcrModelFile; 2] = [
    OcrModelFile {
        name: "text-detection.onnx",
        url: "https://ocrs-models.s3-accelerate.amazonaws.com/text-detection.onnx",
        sha256: Some("a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe"),
    },
    OcrModelFile {
        name: "text-recognition.onnx",
        url: "https://ocrs-models.s3-accelerate.amazonaws.com/text-recognition.onnx",
        sha256: Some("86c145c2edb96c8caed5b1ebb8f44d706408922211451c309c625157dd6061c5"),
    },
];

/// Why the model files cannot be loaded or downloaded.
#[derive(Debug, thiserror::Error)]
pub enum OcrModelsError {
    /// The file is not in the models folder.
    #[error("the OCR model file {file} is not there")]
    Missing {
        /// The file name.
        file: String,
    },
    /// The file is there but is not a model `ocrs` can use.
    #[error("the OCR model file {file} does not load: {reason}")]
    Load {
        /// The file name.
        file: String,
        /// What the loader said.
        reason: String,
    },
    /// No checksum is recorded for the file, so it is not downloaded.
    #[error("no checksum is recorded for the OCR model file {file}, so it is not downloaded")]
    NoChecksum {
        /// The file name.
        file: String,
    },
    /// The download failed.
    #[error("the OCR model file {file} could not be downloaded: {reason}")]
    Fetch {
        /// The file name.
        file: String,
        /// Why.
        reason: String,
    },
    /// The downloaded bytes do not have the recorded checksum; nothing was kept.
    #[error("the OCR model file {file} has checksum {got}, not {expected}; it was not kept")]
    Checksum {
        /// The file name.
        file: String,
        /// The recorded checksum.
        expected: String,
        /// The checksum of what arrived.
        got: String,
    },
    /// The models folder could not be written.
    #[error("the OCR model file {file} could not be written: {reason}")]
    Write {
        /// The file name.
        file: String,
        /// Why.
        reason: String,
    },
}

/// The loaded models, ready for `ocrs`.
pub struct OcrModels {
    engine: ocrs::OcrEngine,
}

impl fmt::Debug for OcrModels {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OcrModels").finish_non_exhaustive()
    }
}

impl OcrModels {
    /// Loads both model files from `dir`.
    ///
    /// # Errors
    /// [`OcrModelsError::Missing`] or [`OcrModelsError::Load`] for the first file that is
    /// missing or does not load.
    pub fn load(dir: &Path) -> Result<OcrModels, OcrModelsError> {
        let [detection, recognition] = OCR_MODEL_FILES.map(|f| load_one(dir, f.name));
        let params = ocrs::OcrEngineParams {
            detection_model: Some(detection?),
            recognition_model: Some(recognition?),
            ..ocrs::OcrEngineParams::default()
        };
        let engine = ocrs::OcrEngine::new(params).map_err(|e| OcrModelsError::Load {
            file: OCR_MODEL_FILES[0].name.to_owned(),
            reason: e.to_string(),
        })?;
        Ok(OcrModels { engine })
    }

    /// Reads a PNG image into its text lines, each with the box of its characters and
    /// [`OCRS_CONFIDENCE_PERMILLE`]. Lines with no characters are left out. Boxes are clamped to
    /// the image (a character box can reach past its edge by a pixel).
    ///
    /// # Errors
    /// [`AssistError::Unsupported`] when the bytes are not a PNG, [`AssistError::Output`] when
    /// `ocrs` fails, [`AssistError::Cancelled`] when cancelled between steps.
    pub fn read_png(
        &self,
        png: &[u8],
        sha256: &str,
        cancel: &CancelToken,
    ) -> Result<OcrOutput, AssistError> {
        // Within the size limits of `bill_file`: a small PNG can state a huge picture.
        let whole = decode_picture(png, image::ImageFormat::Png, false)?;
        let (full_width, full_height) = (whole.width(), whole.height());
        let image = if full_width.max(full_height) > OCR_SIDE {
            // `thumbnail` keeps the shape and averages the pixels it merges.
            whole.thumbnail(OCR_SIDE, OCR_SIDE).into_rgb8()
        } else {
            whole.into_rgb8()
        };
        let (width, height) = image.dimensions();
        let failed = |e: &dyn fmt::Display| AssistError::Output {
            reason: format!("the OCR engine failed: {e}"),
        };
        let source = ocrs::ImageSource::from_bytes(image.as_raw(), (width, height))
            .map_err(|e| failed(&e))?;
        let input = self.engine.prepare_input(source).map_err(|e| failed(&e))?;
        let words = self.engine.detect_words(&input).map_err(|e| failed(&e))?;
        if cancel.is_cancelled() {
            return Err(AssistError::Cancelled);
        }
        let line_rects = self.engine.find_text_lines(&input, &words);
        let recognised = self
            .engine
            .recognize_text(&input, &line_rects)
            .map_err(|e| failed(&e))?;
        if cancel.is_cancelled() {
            return Err(AssistError::Cancelled);
        }
        let lines = recognised
            .iter()
            .zip(&line_rects)
            .filter_map(|(line, words)| line.as_ref().map(|l| (l, lean_of(words))))
            .flat_map(|(line, lean)| {
                ocr_lines(line.chars(), width, height)
                    .into_iter()
                    .map(move |l| OcrLine {
                        tilt_permille: lean,
                        ..l
                    })
            })
            .map(|line| OcrLine {
                bbox: scaled(line.bbox, (width, height), (full_width, full_height)),
                ..line
            })
            .collect();
        Ok(OcrOutput {
            doc_hash: sha256.to_owned(),
            lines,
        })
    }
}

/// The confidence every value read by `ocrs` carries: the lowest, "needs review". `ocrs` reports
/// none, and a made-up one would be a silent default.
pub const OCRS_CONFIDENCE_PERMILLE: u16 = crate::review::NEEDS_REVIEW_PERMILLE;

/// How far a line leans, in thousandths, from the middles of its first and last word. `None` for
/// a line whose words stand too near each other to tell: a pixel up or down would be a lean.
fn lean_of(words: &[RotatedRect]) -> Option<i32> {
    let middle = |w: &RotatedRect| {
        let at = w.center();
        Some((whole(at.x)?, whole(at.y)?, whole(w.height())?))
    };
    let (x0, y0, high) = middle(words.first()?)?;
    let (x1, y1, _) = middle(words.last()?)?;
    let across = x1.checked_sub(x0)?;
    if across < high.max(1).checked_mul(6)? {
        return None;
    }
    i32::try_from((y1 - y0) * 1000 / across).ok()
}

/// A length in tenths of a pixel.
fn whole(length: f32) -> Option<i64> {
    let tenths = Decimal::try_from(length).ok()?.checked_mul(Decimal::TEN)?;
    i64::try_from(tenths.trunc()).ok()
}

/// The longest side of a picture given to `ocrs`; a larger one is made smaller first. The drawn
/// bills read twice as well at 200 dots to the inch (an A4 page 2,339 high) as at 300 when their
/// print was crisp (measured 2026-12-26), and in less time.
const OCR_SIDE: u32 = 2_400;

/// A box in the picture `ocrs` read, in the pixels of the picture it was made from.
fn scaled(bbox: [u32; 4], from: (u32, u32), to: (u32, u32)) -> [u32; 4] {
    let scale = |v: u32, from: u32, to: u32| {
        let v = u64::from(v) * u64::from(to) / u64::from(from.max(1));
        u32::try_from(v).unwrap_or(u32::MAX)
    };
    let [left, top, wide, high] = bbox;
    [
        scale(left, from.0, to.0),
        scale(top, from.1, to.1),
        scale(wide, from.0, to.0),
        scale(high, from.1, to.1),
    ]
}

/// One recognised line as [`OcrLine`]s on page 1. `ocrs` can join the cells of a table's row into
/// one line: the line is parted again wherever two characters stand further apart than their
/// height, which no word space does.
fn ocr_lines(chars: &[ocrs::TextChar], width: u32, height: u32) -> Vec<OcrLine> {
    let mut parts: Vec<Vec<&ocrs::TextChar>> = Vec::new();
    for c in chars {
        if c.char.is_whitespace() {
            if let Some(part) = parts.last_mut() {
                part.push(c);
            }
            continue;
        }
        let ends = parts
            .last()
            .and_then(|p| p.iter().rfind(|c| !c.char.is_whitespace()));
        let apart = ends.is_some_and(|last| {
            let tall = last.rect.height().max(c.rect.height());
            c.rect.left().saturating_sub(last.rect.right()) > tall
        });
        match parts.last_mut() {
            Some(part) if !apart => part.push(c),
            _ => parts.push(vec![c]),
        }
    }
    parts
        .iter()
        .filter_map(|part| ocr_line(part, width, height))
        .collect()
}

/// A stretch of characters as an [`OcrLine`] on page 1, or `None` when it has none.
fn ocr_line(chars: &[&ocrs::TextChar], width: u32, height: u32) -> Option<OcrLine> {
    let clamp = |v: i32, max: u32| u32::try_from(v.max(0)).map_or(max, |v| v.min(max));
    // A space's box is a guess between its neighbours; the letters say where the text stands.
    let letters = || chars.iter().filter(|c| !c.char.is_whitespace());
    let left = letters().map(|c| c.rect.left()).min()?;
    let top = letters().map(|c| c.rect.top()).min()?;
    let right = letters().map(|c| c.rect.right()).max()?;
    let bottom = letters().map(|c| c.rect.bottom()).max()?;
    let (x, y) = (clamp(left, width), clamp(top, height));
    let (r, b) = (clamp(right, width), clamp(bottom, height));
    Some(OcrLine {
        page: 1,
        text: chars.iter().map(|c| c.char).collect(),
        bbox: [x, y, r.saturating_sub(x), b.saturating_sub(y)],
        confidence_permille: OCRS_CONFIDENCE_PERMILLE,
        tilt_permille: None,
    })
}

fn load_one(dir: &Path, name: &str) -> Result<rten::Model, OcrModelsError> {
    let path = dir.join(name);
    if !path.is_file() {
        return Err(OcrModelsError::Missing {
            file: name.to_owned(),
        });
    }
    rten::Model::load_file(&path).map_err(|e| OcrModelsError::Load {
        file: name.to_owned(),
        reason: e.to_string(),
    })
}

/// Whether the model files in `dir` load. Missing files are named together, so the screen can
/// say everything that is missing at once.
pub fn ocr_models_status(dir: &Path) -> ProviderStatus {
    let missing: Vec<&str> = OCR_MODEL_FILES
        .iter()
        .filter(|f| !dir.join(f.name).is_file())
        .map(|f| f.name)
        .collect();
    if !missing.is_empty() {
        return ProviderStatus::NotInstalled {
            reason: format!("the OCR model files are not there: {}", missing.join(", ")),
        };
    }
    match OcrModels::load(dir) {
        Ok(_) => ProviderStatus::Ready,
        Err(e) => ProviderStatus::NotInstalled {
            reason: e.to_string(),
        },
    }
}

/// The `ocrs` version this build links (Cargo.lock), logged as the bill reader's model version.
pub const OCRS_VERSION: &str = "0.14.0";

/// Reads a bill image into OCR lines on this computer. The API holds one for the local tier's
/// bill reading, attached the way the key vault is; tests attach a recorded one, the app's `main`
/// attaches an [`OcrsReader`].
pub trait BillOcr: Send + Sync + fmt::Debug {
    /// Who reads, as the gate and the log name it.
    fn info(&self) -> ProviderInfo;

    /// Whether it can read now. Cheap after the first call: implementations keep what they load.
    fn status(&self) -> ProviderStatus;

    /// The OCR lines of a PNG image whose SHA-256 is `sha256`.
    ///
    /// # Errors
    /// [`AssistError`] when the image cannot be read.
    fn read_png(
        &self,
        png: &[u8],
        sha256: &str,
        cancel: &CancelToken,
    ) -> Result<OcrOutput, AssistError>;
}

/// The `ocrs` reader over a models folder. The models are loaded once, on the first status check
/// or read that finds both files, and kept; a folder missing a file loads nothing and says which.
#[derive(Debug)]
pub struct OcrsReader {
    dir: std::path::PathBuf,
    models: std::sync::OnceLock<Result<OcrModels, String>>,
}

impl OcrsReader {
    /// A reader over the models in `dir`. Loads nothing yet.
    pub fn new(dir: &Path) -> Self {
        OcrsReader {
            dir: dir.to_path_buf(),
            models: std::sync::OnceLock::new(),
        }
    }

    fn missing(&self) -> Vec<&'static str> {
        OCR_MODEL_FILES
            .iter()
            .filter(|f| !self.dir.join(f.name).is_file())
            .map(|f| f.name)
            .collect()
    }

    fn loaded(&self) -> Result<&OcrModels, String> {
        let missing = self.missing();
        if !missing.is_empty() && self.models.get().is_none() {
            return Err(format!(
                "the OCR model files are not there: {}",
                missing.join(", ")
            ));
        }
        self.models
            .get_or_init(|| OcrModels::load(&self.dir).map_err(|e| e.to_string()))
            .as_ref()
            .map_err(Clone::clone)
    }
}

impl BillOcr for OcrsReader {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: "ocrs".to_owned(),
            version: OCRS_VERSION.to_owned(),
            place: ProviderPlace::ThisComputer,
        }
    }

    fn status(&self) -> ProviderStatus {
        match self.loaded() {
            Ok(_) => ProviderStatus::Ready,
            Err(reason) => ProviderStatus::NotInstalled { reason },
        }
    }

    fn read_png(
        &self,
        png: &[u8],
        sha256: &str,
        cancel: &CancelToken,
    ) -> Result<OcrOutput, AssistError> {
        match self.loaded() {
            Ok(models) => models.read_png(png, sha256, cancel),
            Err(reason) => Err(AssistError::Output { reason }),
        }
    }
}

/// Fetches the bytes at an https URL. Tests use a recording double; the app uses
/// [`UreqModelFetch`] only when the user asks for the download.
pub trait ModelFetch: Send + Sync {
    /// The body at `url`.
    ///
    /// # Errors
    /// [`AssistError::Network`] when no body arrives.
    fn get(&self, url: &str) -> Result<Vec<u8>, AssistError>;
}

/// The largest model file accepted (the two files are about 10 MB together).
const MAX_MODEL_BYTES: u64 = 64 * 1024 * 1024;

/// HTTPS over `ureq`: https only, no redirects, a global timeout, a size limit.
#[derive(Debug)]
pub struct UreqModelFetch {
    agent: ureq::Agent,
}

impl UreqModelFetch {
    /// A fetcher with a ten-minute global timeout.
    pub fn new() -> Self {
        let config = ureq::Agent::config_builder()
            .https_only(true)
            .max_redirects(0)
            .timeout_global(Some(Duration::from_secs(600)))
            .build();
        UreqModelFetch {
            agent: ureq::Agent::new_with_config(config),
        }
    }
}

impl Default for UreqModelFetch {
    fn default() -> Self {
        UreqModelFetch::new()
    }
}

impl ModelFetch for UreqModelFetch {
    fn get(&self, url: &str) -> Result<Vec<u8>, AssistError> {
        let network = |e: ureq::Error| AssistError::Network {
            reason: e.to_string(),
        };
        let mut response = self.agent.get(url).call().map_err(network)?;
        response
            .body_mut()
            .with_config()
            .limit(MAX_MODEL_BYTES)
            .read_to_vec()
            .map_err(network)
    }
}

/// Downloads both model files into `dir`, each kept only when its checksum matches. Refuses
/// before any request when a file has no recorded checksum.
///
/// # Errors
/// [`OcrModelsError`] for the first file that cannot be downloaded or kept.
pub fn download_ocr_models(dir: &Path, fetch: &dyn ModelFetch) -> Result<(), OcrModelsError> {
    if let Some(file) = OCR_MODEL_FILES.iter().find(|f| f.sha256.is_none()) {
        return Err(OcrModelsError::NoChecksum {
            file: file.name.to_owned(),
        });
    }
    for file in &OCR_MODEL_FILES {
        download_model(file, dir, fetch)?;
    }
    Ok(())
}

/// Downloads one model file into `dir`. The bytes are checked before anything is written, and
/// written to a side file that is renamed into place, so a failed or mismatched download leaves
/// nothing behind.
///
/// # Errors
/// [`OcrModelsError::NoChecksum`], [`OcrModelsError::Fetch`], [`OcrModelsError::Checksum`] or
/// [`OcrModelsError::Write`].
pub fn download_model(
    file: &OcrModelFile,
    dir: &Path,
    fetch: &dyn ModelFetch,
) -> Result<(), OcrModelsError> {
    let name = file.name.to_owned();
    let Some(expected) = file.sha256 else {
        return Err(OcrModelsError::NoChecksum { file: name });
    };
    let bytes = fetch.get(file.url).map_err(|e| OcrModelsError::Fetch {
        file: name.clone(),
        reason: e.to_string(),
    })?;
    let got = hex(&Sha256::digest(&bytes));
    if got != expected.to_ascii_lowercase() {
        return Err(OcrModelsError::Checksum {
            file: name,
            expected: expected.to_owned(),
            got,
        });
    }
    let part = dir.join(format!("{}.part", file.name));
    let write = |e: std::io::Error| OcrModelsError::Write {
        file: name.clone(),
        reason: e.to_string(),
    };
    let written = std::fs::File::create(&part)
        .and_then(|mut out| out.write_all(&bytes).and_then(|()| out.sync_all()))
        .and_then(|()| std::fs::rename(&part, dir.join(file.name)));
    if let Err(e) = written {
        let _removed = std::fs::remove_file(&part);
        return Err(write(e));
    }
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rten_imageproc::{Point, Rect, Vec2};

    /// Characters 10 wide and 20 high at the places given.
    fn line(text: &str, places: &[i32]) -> Vec<ocrs::TextChar> {
        text.chars()
            .zip(places)
            .map(|(char, x)| ocrs::TextChar {
                char,
                rect: Rect::from_tlhw(100, *x, 20, 10),
            })
            .collect()
    }

    #[test]
    fn a_box_goes_back_to_the_picture_it_came_from() {
        // Half the size each way: every number doubles.
        assert_eq!(
            scaled([10, 20, 30, 40], (500, 700), (1000, 1400)),
            [20, 40, 60, 80]
        );
    }

    /// Words 40 wide and 20 high with their middles at the places given.
    fn words(middles: &[(f32, f32)]) -> Vec<RotatedRect> {
        middles
            .iter()
            .map(|(x, y)| {
                let (at, up) = (Point::from_yx(*y, *x), Vec2::from_yx(-1.0, 0.0));
                RotatedRect::new(at, up, 40.0, 20.0)
            })
            .collect()
    }

    #[test]
    fn a_long_line_says_how_far_it_leans_and_a_short_one_does_not() {
        // 12 down in 400 across is 30 thousandths; up is less than none.
        assert_eq!(
            lean_of(&words(&[(0.0, 0.0), (200.0, 6.0), (400.0, 12.0)])),
            Some(30)
        );
        assert_eq!(lean_of(&words(&[(0.0, 12.0), (400.0, 0.0)])), Some(-30));
        assert_eq!(lean_of(&words(&[(0.0, 0.0), (100.0, 1.0)])), None);
        assert_eq!(lean_of(&words(&[(0.0, 0.0)])), None);
        assert_eq!(lean_of(&[]), None);
    }

    #[test]
    fn a_line_is_parted_at_a_column_and_not_at_a_space() {
        // `A 1` with a word space of 10, then `9` 50 further on, past the 20 of the height.
        let read = ocr_lines(&line("A 1 9", &[0, 10, 20, 50, 80]), 500, 500);
        let got: Vec<(&str, [u32; 4])> = read.iter().map(|l| (l.text.trim(), l.bbox)).collect();
        assert_eq!(got, [("A 1", [0, 100, 30, 20]), ("9", [80, 100, 10, 20])]);
    }
}
