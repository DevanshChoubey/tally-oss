//! Round s110: what the app says when the window cannot open, and what the Linux package asks for.
//!
//! Provenance: `derived` from the source of the crates in `Cargo.lock`: the display is chosen as
//! winit 0.30.13 does (`platform_impl/linux/mod.rs`: `WAYLAND_DISPLAY`, then `WAYLAND_SOCKET`,
//! then `DISPLAY`, an empty value being unset), and the libraries are the names those crates load
//! while running (listed at the test).

#![allow(clippy::unwrap_used, reason = "test code: rule B2 lets tests unwrap")]

use ledgerly_app::i18n::Tr;
use ledgerly_app::start_check::{Display, display_of, failure_text, missing_package};

#[test]
fn the_display_is_the_one_the_window_code_picks() {
    assert_eq!(
        display_of(Some("wayland-0"), None, Some(":0")),
        Display::Wayland
    );
    assert_eq!(display_of(Some(""), Some("5"), None), Display::Wayland);
    assert_eq!(display_of(Some(""), None, Some(":0")), Display::X11);
    assert_eq!(display_of(None, None, Some("")), Display::None);
}

#[test]
fn a_missing_keyboard_library_is_named_by_its_package() {
    assert_eq!(
        missing_package(Display::X11, true, false),
        Some("libxkbcommon-x11-0")
    );
    // Wayland does not load the X11 part.
    assert_eq!(missing_package(Display::Wayland, true, false), None);
    assert_eq!(
        missing_package(Display::Wayland, false, false),
        Some("libxkbcommon0")
    );
    assert_eq!(missing_package(Display::X11, true, true), None);
}

#[test]
fn a_graphics_failure_says_so_and_keeps_the_reason() {
    let error = eframe::Error::Wgpu(eframe::egui_wgpu::WgpuError::NoSurfaceFormatsAvailable);
    let text = failure_text(&Tr::default(), &error);
    assert!(text.contains("graphics"), "{text}");
    assert!(text.contains(&error.to_string()), "{text}");
}

#[test]
fn the_linux_package_names_every_library_the_app_loads() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../packaging/linux/control.in"
    );
    let control = std::fs::read_to_string(path).unwrap();
    let field = |name: &str| -> Vec<String> {
        control
            .lines()
            .find_map(|l| l.strip_prefix(name))
            .unwrap()
            .split([',', '|'])
            .map(|p| p.trim().to_owned())
            .collect()
    };
    let depends = field("Depends:");
    // xkbcommon-dl: libxkbcommon.so.0, libxkbcommon-x11.so.0. wayland-sys: libwayland-client.so.0,
    // libwayland-egl.so.1. x11-dl, opened by winit: libX11.so.6, libX11-xcb.so.1,
    // libXcursor.so.1, libXi.so.6. x11rb: libxcb.so.1.
    for package in [
        "libxkbcommon0",
        "libxkbcommon-x11-0",
        "libwayland-client0",
        "libwayland-egl1",
        "libx11-6",
        "libx11-xcb1",
        "libxcb1",
        "libxcursor1",
        "libxi6",
    ] {
        assert!(depends.iter().any(|p| p == package), "{package}");
    }
    // wgpu-hal draws through libvulkan.so.1 or libEGL.so.1: either starts the app.
    let recommends = field("Recommends:");
    for package in ["libegl1", "libvulkan1"] {
        assert!(depends.iter().any(|p| p == package), "{package}");
    }
    for package in ["libegl1", "mesa-vulkan-drivers"] {
        assert!(recommends.iter().any(|p| p == package), "{package}");
    }
}
