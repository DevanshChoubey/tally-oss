//! Why the window cannot open, in words (round s110).
//!
//! On Linux the window code loads the system's libraries while it runs, and stops the program
//! where the keyboard library is missing (`xkbcommon-dl` 0.4.2, `xkbcommon_x11_handle`, called by
//! winit 0.30.13), with a panic that names a file and no package. So [`missing_library`] looks
//! first and the program says what to install. Every other missing part comes back from
//! [`crate::shell::run`] as an error, which [`failure_text`] words.

use crate::i18n::Tr;

/// How the window would be shown, read as winit reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Display {
    /// A Wayland session.
    Wayland,
    /// An X11 session.
    X11,
    /// Neither variable is set: there is nowhere to open a window.
    None,
}

/// The display winit picks from the values of `WAYLAND_DISPLAY`, `WAYLAND_SOCKET` and `DISPLAY`
/// (winit 0.30.13, `platform_impl/linux/mod.rs`): Wayland first, then X11; an empty value counts
/// as not set.
#[must_use]
pub fn display_of(
    wayland_display: Option<&str>,
    wayland_socket: Option<&str>,
    x_display: Option<&str>,
) -> Display {
    let set = |value: Option<&str>| value.is_some_and(|v| !v.is_empty());
    if set(wayland_display) || set(wayland_socket) {
        Display::Wayland
    } else if set(x_display) {
        Display::X11
    } else {
        Display::None
    }
}

/// The system package of the keyboard library `display` needs and this computer does not have.
/// `keyboard` and `keyboard_x11` say whether libxkbcommon and libxkbcommon-x11 can be loaded.
#[must_use]
pub fn missing_package(
    display: Display,
    keyboard: bool,
    keyboard_x11: bool,
) -> Option<&'static str> {
    match display {
        Display::Wayland | Display::X11 if !keyboard => Some("libxkbcommon0"),
        Display::X11 if !keyboard_x11 => Some("libxkbcommon-x11-0"),
        Display::Wayland | Display::X11 | Display::None => None,
    }
}

/// What to tell the user when a library the window cannot open without is missing; `None` when
/// nothing is.
#[cfg(target_os = "linux")]
#[must_use]
pub fn missing_library(tr: &Tr) -> Option<String> {
    let read = |name: &str| std::env::var(name).ok();
    let display = display_of(
        read("WAYLAND_DISPLAY").as_deref(),
        read("WAYLAND_SOCKET").as_deref(),
        read("DISPLAY").as_deref(),
    );
    let package = missing_package(
        display,
        xkbcommon_dl::xkbcommon_option().is_some(),
        xkbcommon_dl::x11::xkbcommon_x11_option().is_some(),
    )?;
    Some(tr.tf("start.missing_library", &[("package", package)]))
}

/// Windows and macOS have what the window needs.
#[cfg(not(target_os = "linux"))]
#[must_use]
pub fn missing_library(_tr: &Tr) -> Option<String> {
    None
}

/// What to tell the user when the window did not open: the reason, and for a graphics failure
/// what to install or update.
#[must_use]
pub fn failure_text(tr: &Tr, error: &eframe::Error) -> String {
    let reason = error.to_string();
    if !matches!(error, eframe::Error::Wgpu(_)) {
        return tr.tf("start.failed", &[("reason", &reason)]);
    }
    let key = if cfg!(target_os = "linux") {
        "start.no_graphics_linux"
    } else {
        "start.no_graphics"
    };
    tr.tf(key, &[("reason", &reason)])
}

/// Shows `text` where the person can see it: always on the error output, and on Linux, where an
/// app started from its icon has no terminal, in a system message box when there is one.
pub fn report(text: &str) {
    let _shown = report_to(&mut std::io::stderr(), text);
}

/// [`report`] with `out` as the error output. Returns whether a message box was asked for, which
/// [`crate::ui::dialogs`] decides: never in a test.
pub fn report_to(out: &mut impl std::io::Write, text: &str) -> bool {
    // With no error output there is nowhere else to say it.
    let _written = writeln!(out, "Ledgerly: {text}");
    cfg!(target_os = "linux") && crate::ui::dialogs::error_box("Ledgerly", text)
}
