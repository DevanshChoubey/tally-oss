//! Round s30, UX review F-42: the theme choice is kept for the person, and can follow the system.
//!
//! Provenance: `derived` from the finding (a menu of Light, Dark, High contrast, Follow system).

#![allow(clippy::unwrap_used, reason = "test code: rule B2 lets tests unwrap")]

use std::path::PathBuf;

use egui::RawInput;
use ledgerly_app::shell::Shell;
use ledgerly_app::theme::ThemeKind;
use ledgerly_app::theme_pref::ThemeChoice;

fn drawn(shell: &mut Shell, system: egui::Theme) -> ThemeKind {
    let input = RawInput {
        system_theme: Some(system),
        ..RawInput::default()
    };
    egui::Context::default()
        .run_ui(input, |ui| shell.show(ui))
        .drop_without_applying_deltas();
    shell.theme()
}

#[test]
fn the_choice_is_kept_and_follow_system_follows() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("s30_theme");
    let _removed = std::fs::remove_dir_all(&dir);
    let start = || Shell::cold_start_with_recent(Some(dir.clone()));
    let mut shell = start();
    assert_eq!(drawn(&mut shell, egui::Theme::Dark), ThemeKind::Light);
    shell.choose_theme(ThemeChoice::System);
    assert_eq!(drawn(&mut shell, egui::Theme::Dark), ThemeKind::Dark);
    assert_eq!(drawn(&mut shell, egui::Theme::Light), ThemeKind::Light);

    let mut next = start();
    assert_eq!(drawn(&mut next, egui::Theme::Dark), ThemeKind::Dark);
    next.choose_theme(ThemeChoice::HighContrast);
    assert_eq!(
        drawn(&mut start(), egui::Theme::Light),
        ThemeKind::HighContrast
    );
}
