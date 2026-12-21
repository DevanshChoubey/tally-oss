//! S110: the logo is a PNG image of bounded size, printed on white with its shape kept.
//!
//! provenance: derived. The two PNG files were written by hand (chunk by chunk, W3C PNG
//! specification): one of 2 by 1 pixels, opaque red (255,0,0) and blue (0,0,255) at opacity 128,
//! and one of 2001 by 1 black pixels. The blue on white: red and green (0 x 128 + 255 x 127) / 255
//! = 127; blue (255 x 128 + 255 x 127) / 255 = 255.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_print::logo::{Logo, MAX_LOGO_BYTES};
use ledgerly_print::template::PrintError;

const TWO_PIXELS: &str = "89504e470d0a1a0a0000000d4948445200000002000000010806000000f4227f8a0000000e49444154789c63f8cfc000420d000f7a037e77e97f970000000049454e44ae426082";
const TOO_WIDE: &str = "89504e470d0a1a0a0000000d49484452000007d10000000108000000004c54019f0000001749444154789c63601805a360148c8251300a46c1d0070007d2000110ebf7f30000000049454e44ae426082";

fn bytes(hex: &str) -> Vec<u8> {
    let digits: Vec<u8> = hex
        .chars()
        .map(|c| u8::try_from(c.to_digit(16).unwrap()).unwrap())
        .collect();
    digits
        .chunks(2)
        .map(|pair| pair.iter().fold(0, |byte, digit| byte * 16 + digit))
        .collect()
}

fn refused(file: &[u8]) -> String {
    match Logo::from_png(file) {
        Err(PrintError::Logo { reason }) => reason,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_png_is_read_and_its_transparent_parts_are_white() {
    let logo = Logo::from_png(&bytes(TWO_PIXELS)).unwrap();
    assert_eq!((logo.width(), logo.height()), (2, 1));
    assert_eq!(logo.rgb(), [255, 0, 0, 127, 127, 255]);
}

#[test]
fn a_file_that_is_not_a_png_or_is_cut_short_is_refused() {
    assert!(refused(b"GIF89a").contains("not a PNG"));
    assert!(refused(b"").contains("not a PNG"));
    let whole = bytes(TWO_PIXELS);
    let (cut, _) = whole.split_at(whole.len() - 20);
    assert!(refused(cut).contains("cannot be read"));
}

#[test]
fn a_file_or_a_picture_too_large_is_refused() {
    assert!(refused(&bytes(TOO_WIDE)).contains("2001 by 1"));
    // A PNG head followed by padding: one byte over the limit.
    let mut long = bytes(TWO_PIXELS);
    long.resize(MAX_LOGO_BYTES + 1, 0);
    assert!(refused(&long).contains(&(MAX_LOGO_BYTES + 1).to_string()));
}
