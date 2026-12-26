//! Ledgerly desktop app (egui). The only crate that depends on UI crates (rule C1).
//!
//! Floats are allowed here for layout only; money is always `Paise` from `ledgerly-api`.
#![allow(
    clippy::float_arithmetic,
    reason = "egui layout uses f32 points; no money is a float"
)]

mod screen;

pub mod engine_words;
pub mod i18n;
pub mod keymap;
pub mod language_pref;
pub mod motion_pref;
pub mod ocr_setup;
pub mod open_company;
pub mod palette;
pub mod paths;
pub mod permits;
pub mod printer;
pub mod recent;
pub mod release;
pub mod screens;
pub mod shell;
pub mod start_check;
pub mod theme;
pub mod theme_pref;
pub mod ui;
pub mod update_pref;
pub mod worker;

pub use screen::{AiTier, AppCtx, KeyHint, Opening, Screen, ScreenAction, SignedIn};
