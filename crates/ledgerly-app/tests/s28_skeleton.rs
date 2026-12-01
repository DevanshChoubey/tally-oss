//! Round s28: skeleton loading with a shimmer (mock v2 `.skel`, DESIGN.md "Skeleton").
//!
//! The module checks: one progress node per skeleton group named "Loading <what>", a band that
//! moves only when motion is on, no repaint when it is off or fixed, no text in the blocks, and
//! colours from the theme. The screen checks, one screen for each kind of skeleton: while the
//! worker is held the skeleton (its accessible name) is drawn and no data is; when the answer
//! comes the skeleton is gone; and with Reduce motion on two frames at different times are the
//! same.
//!
//! Provenance. Every expected name is written from the mock's `aria-label` of the state
//! (index.html `skelGroup` calls) and the screen's own title words; the band's place is derived
//! from the mock's `.skel` rule (see `ledgerly_app::ui::skeleton`). Nothing is copied from this
//! crate's output.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::float_arithmetic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::Duration;

use egui::accesskit::Role;
use egui::epaint::{ClippedShape, Shape};
use egui::{Context, FullOutput, Pos2, RawInput, Rect, Ui, Vec2, ViewportId};
use ledgerly_api::{Api, ColumnSpec, Detail, ReportFilter, ReportKind, ReportParams};
use ledgerly_app::screens::ask::AskScreen;
use ledgerly_app::screens::bom::BomScreen;
use ledgerly_app::screens::home::{HomeData, HomeScreen};
use ledgerly_app::screens::report_view::{ReportSource, ReportViewScreen, VoucherViewScreen};
use ledgerly_app::theme::{self, ThemeKind};
use ledgerly_app::ui::skeleton::{self, Col, Motion};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, Period};
use ledgerly_model::Scenario;
use time::OffsetDateTime;
use time::macros::date;

// ---- harness ---------------------------------------------------------------------------------

const WIDTH: f32 = 1280.0;

fn context(theme_kind: ThemeKind) -> Context {
    let ctx = Context::default();
    ctx.enable_accesskit();
    theme::apply(&ctx, theme_kind);
    // Installing the theme's fonts asks for a frame; one empty frame settles it, so what the
    // checks below see is what the skeleton asks for.
    for time in [0.0, 0.0] {
        frame(&ctx, time, |_| {}).drop_without_applying_deltas();
    }
    ctx
}

fn frame(ctx: &Context, time: f64, body: impl FnMut(&mut Ui)) -> FullOutput {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH, 800.0))),
        time: Some(time),
        ..RawInput::default()
    };
    ctx.run_ui(input, body)
}

fn repaint_now(out: &FullOutput) -> bool {
    out.viewport_output
        .get(&ViewportId::ROOT)
        .is_some_and(|v| v.repaint_delay == Duration::ZERO)
}

fn texts(shapes: &[ClippedShape]) -> Vec<String> {
    fn walk(shape: &Shape, out: &mut Vec<String>) {
        // Only text and nested lists matter here; every other shape holds no text.
        if let Shape::Text(t) = shape {
            out.push(t.galley.text().to_owned());
        } else if let Shape::Vec(inner) = shape {
            for s in inner {
                walk(s, out);
            }
        }
    }
    let mut out = Vec::new();
    for c in shapes {
        walk(&c.shape, &mut out);
    }
    out
}

/// Every colour a frame paints: rect fills and mesh vertices.
fn colours(shapes: &[ClippedShape]) -> Vec<egui::Color32> {
    fn walk(shape: &Shape, out: &mut Vec<egui::Color32>) {
        // Skeletons paint only rects and meshes; nested lists are walked.
        if let Shape::Rect(r) = shape {
            out.push(r.fill);
        } else if let Shape::Mesh(m) = shape {
            out.extend(m.vertices.iter().map(|v| v.color));
        } else if let Shape::Vec(inner) = shape {
            for s in inner {
                walk(s, out);
            }
        }
    }
    let mut out = Vec::new();
    for c in shapes {
        walk(&c.shape, &mut out);
    }
    out
}

fn progress_names(out: &FullOutput) -> Vec<String> {
    out.platform_output
        .accesskit_update
        .as_ref()
        .map_or_else(Vec::new, |u| {
            u.nodes
                .iter()
                .filter(|(_, n)| n.role() == Role::ProgressIndicator)
                .filter_map(|(_, n)| n.label().map(str::to_owned))
                .collect()
        })
}

fn sample(name: &str) -> Api {
    let path = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap()
}

fn table_skeleton(ui: &mut Ui) {
    skeleton::table(
        ui,
        "Loading Balance sheet",
        &[Col::text(3.0, 0.55), Col::figure(1.0, 0.7)],
        6,
    );
}

// ---- the module ------------------------------------------------------------------------------

#[test]
fn a_skeleton_group_is_one_progress_node_named_after_what_loads() {
    // provenance: index.html `reportLoading(head,'Loading Balance sheet')`: one progressbar per
    // group, named "Loading <screen>"; the blocks are aria-hidden.
    let ctx = context(ThemeKind::Light);
    let out = frame(&ctx, 0.0, table_skeleton);
    assert_eq!(
        progress_names(&out),
        vec!["Loading Balance sheet".to_owned()]
    );
    out.drop_without_applying_deltas();
    assert_eq!(
        skeleton::shown(&ctx),
        vec!["Loading Balance sheet".to_owned()]
    );
}

#[test]
fn an_animated_skeleton_moves_and_asks_for_the_next_frame() {
    // provenance: derived from `.skel{animation:skel 1.4s linear infinite}`: 0.3 s apart the band
    // is in another place, so the painted colours differ.
    let ctx = context(ThemeKind::Light);
    skeleton::set_motion(&ctx, Motion::Animated);
    let a = frame(&ctx, 0.2, table_skeleton);
    assert!(
        repaint_now(&a),
        "an animated skeleton must ask for the next frame"
    );
    let a_colours = colours(&a.shapes);
    a.drop_without_applying_deltas();
    let b = frame(&ctx, 0.5, table_skeleton);
    assert_ne!(a_colours, colours(&b.shapes));
    b.drop_without_applying_deltas();
}

#[test]
fn with_reduce_motion_the_frames_are_identical_and_nothing_repaints() {
    let ctx = context(ThemeKind::Dark);
    skeleton::set_motion(&ctx, Motion::Still);
    let a = frame(&ctx, 0.2, table_skeleton);
    assert!(!repaint_now(&a), "a still skeleton must not ask for frames");
    let a_shapes = format!("{:?}", a.shapes);
    a.drop_without_applying_deltas();
    let b = frame(&ctx, 0.9, table_skeleton);
    assert!(!repaint_now(&b));
    assert_eq!(a_shapes, format!("{:?}", b.shapes));
    // Still means no band: every block is the plain skeleton colour.
    let skel = theme::tokens(ThemeKind::Dark).skel_hi;
    assert!(
        !colours(&b.shapes).contains(&skel),
        "no highlight with reduce motion"
    );
    b.drop_without_applying_deltas();
}

#[test]
fn a_fixed_phase_is_the_same_at_any_time_and_rests_the_band_at_40_percent() {
    // provenance: derived. The mock's resting `background-position:55%` puts the band's centre
    // at V(2*0.45 - 0.5) = 0.4V; a block across x = 0.4V carries the full highlight colour.
    let ctx = context(ThemeKind::Light);
    skeleton::set_motion(&ctx, Motion::Fixed(skeleton::SETTLED_PHASE));
    let body = |ui: &mut Ui| {
        skeleton::block(ui, Vec2::new(WIDTH - 20.0, 12.0), 4);
    };
    let a = frame(&ctx, 0.1, body);
    assert!(!repaint_now(&a));
    let a_shapes = format!("{:?}", a.shapes);
    let hi = theme::tokens(ThemeKind::Light).skel_hi;
    let mesh_at_hi: Vec<f32> = a
        .shapes
        .iter()
        .filter_map(|c| {
            if let Shape::Mesh(m) = &c.shape {
                Some(
                    m.vertices
                        .iter()
                        .filter(|v| v.color == hi)
                        .map(|v| v.pos.x)
                        .collect::<Vec<_>>(),
                )
            } else {
                None
            }
        })
        .flatten()
        .collect();
    assert!(
        mesh_at_hi.iter().any(|x| (x - 0.4 * WIDTH).abs() < 1.0),
        "highlight at {mesh_at_hi:?}"
    );
    a.drop_without_applying_deltas();
    let b = frame(&ctx, 7.3, body);
    assert_eq!(a_shapes, format!("{:?}", b.shapes));
    b.drop_without_applying_deltas();
}

#[test]
fn skeleton_blocks_hold_no_text_digit_or_amount() {
    let ctx = context(ThemeKind::Light);
    let out = frame(&ctx, 0.0, |ui| {
        table_skeleton(ui);
        skeleton::form(ui, "Loading Sales invoice", 4, 2);
        skeleton::lines(ui, "Loading Audit", &[0.88, 0.62, 0.74]);
        skeleton::group(ui, "Loading the company", skeleton::head);
    });
    assert!(texts(&out.shapes).is_empty(), "{:?}", texts(&out.shapes));
    out.drop_without_applying_deltas();
}

#[test]
fn blocks_take_their_colours_from_the_theme_in_all_three_themes() {
    // provenance: DESIGN.md token table: `--skel` light #E7E4DD, dark #2A2825, hc #5E5E5E.
    for (kind, want) in [
        (ThemeKind::Light, egui::Color32::from_rgb(0xE7, 0xE4, 0xDD)),
        (ThemeKind::Dark, egui::Color32::from_rgb(0x2A, 0x28, 0x25)),
        (
            ThemeKind::HighContrast,
            egui::Color32::from_rgb(0x5E, 0x5E, 0x5E),
        ),
    ] {
        assert_eq!(theme::tokens(kind).skel, want, "{kind:?}");
        let ctx = context(kind);
        skeleton::set_motion(&ctx, Motion::Still);
        let out = frame(&ctx, 0.0, table_skeleton);
        assert!(colours(&out.shapes).contains(&want), "{kind:?}");
        out.drop_without_applying_deltas();
    }
}

#[test]
fn a_skeleton_outside_the_view_asks_for_no_frame() {
    let ctx = context(ThemeKind::Light);
    skeleton::set_motion(&ctx, Motion::Animated);
    let out = frame(&ctx, 0.0, |ui| {
        ui.set_clip_rect(Rect::from_min_size(
            Pos2::new(0.0, 0.0),
            Vec2::new(10.0, 1.0),
        ));
        ui.add_space(400.0);
        table_skeleton(ui);
    });
    assert!(!repaint_now(&out));
    out.drop_without_applying_deltas();
}

// ---- the screens -----------------------------------------------------------------------------

fn balance_sheet() -> ReportParams {
    let period = Period::new(date!(2026 - 04 - 01), date!(2026 - 11 - 21)).unwrap();
    ReportParams {
        kind: ReportKind::BalanceSheet,
        period,
        as_of: date!(2026 - 11 - 21),
        scenario: Scenario::Actual,
        detail: Detail::Condensed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

/// Draws `screen` up to 2000 times until no skeleton is drawn. Panics past the bound.
fn until_gone(ctx: &Context, screen: &mut dyn Screen, app: &mut AppCtx) -> Vec<String> {
    for i in 0..2000 {
        let out = frame(ctx, f64::from(i) * 0.016, |ui| {
            let _ = screen.ui(ui, app);
        });
        let drawn = texts(&out.shapes);
        out.drop_without_applying_deltas();
        if skeleton::shown(ctx).is_empty() {
            return drawn;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the skeleton never went: {:?}", skeleton::shown(ctx));
}

#[test]
fn table_kind_a_computing_report_shows_its_table_skeleton_until_the_answer() {
    // provenance: index.html `balance-sheet.loading`: the status line "Computing from all
    // vouchers…" stays, with a table skeleton named "Loading Balance sheet" under it, and no row
    // of the report.
    let ctx = context(ThemeKind::Light);
    let worker = ApiWorker::spawn(sample("s28_report.ledgerly")).unwrap();
    let hold = worker.hold();
    let mut screen = ReportViewScreen::worker(ReportSource::worker(balance_sheet())).unwrap();
    let mut app = AppCtx {
        api: Some(worker),
        ..AppCtx::default()
    };
    let out = frame(&ctx, 0.0, |ui| {
        let _ = screen.ui(ui, &mut app);
    });
    let drawn = texts(&out.shapes);
    assert_eq!(
        progress_names(&out),
        vec!["Loading Balance sheet".to_owned()]
    );
    out.drop_without_applying_deltas();
    assert!(
        drawn
            .iter()
            .any(|t| t.starts_with("Computing from all vouchers")),
        "{drawn:?}"
    );
    assert!(
        !drawn.iter().any(|t| t.contains("Capital Account")),
        "{drawn:?}"
    );
    drop(hold);
    let drawn = until_gone(&ctx, &mut screen, &mut app);
    assert!(
        drawn.iter().any(|t| t.contains("Capital Account")),
        "{drawn:?}"
    );
}

#[test]
fn cards_kind_home_shows_its_tile_skeleton_until_the_figures() {
    // provenance: index.html `home.loading`: `skelCards('Loading Home')`.
    let ctx = context(ThemeKind::Light);
    let worker = ApiWorker::spawn(sample("s28_home.ledgerly")).unwrap();
    let hold = worker.hold();
    let mut screen = HomeScreen::new(HomeData::default());
    screen.request_refresh(date!(2026 - 11 - 21));
    let mut app = AppCtx {
        api: Some(worker),
        ..AppCtx::default()
    };
    let out = frame(&ctx, 0.0, |ui| {
        let _ = screen.ui(ui, &mut app);
    });
    assert!(
        progress_names(&out).contains(&"Loading Home".to_owned()),
        "{:?}",
        progress_names(&out)
    );
    out.drop_without_applying_deltas();
    drop(hold);
    let _ = until_gone(&ctx, &mut screen, &mut app);
}

#[test]
fn form_kind_a_form_waiting_for_the_masters_shows_field_blocks_not_no_company() {
    // provenance: index.html `sales-invoice.loading`: a form skeleton while the masters load.
    // With a company open (a worker) and no books yet, "No company is open." would be wrong.
    let ctx = context(ThemeKind::Light);
    let worker = ApiWorker::spawn(sample("s28_form.ledgerly")).unwrap();
    let mut screen = BomScreen::new();
    let mut app = AppCtx {
        api: Some(worker),
        ..AppCtx::default()
    };
    let out = frame(&ctx, 0.0, |ui| {
        let _ = screen.ui(ui, &mut app);
    });
    let drawn = texts(&out.shapes);
    assert_eq!(
        progress_names(&out),
        vec!["Loading Bill of materials".to_owned()]
    );
    // The mock keeps the page head while the fields wait (`phead(..., 'Sales invoice', ...)`
    // before the card of skeletons): the title is text, not a block.
    assert!(drawn.iter().any(|t| t == "Bill of materials"), "{drawn:?}");
    assert!(
        !drawn.iter().any(|t| t.contains("No company is open")),
        "{drawn:?}"
    );
    out.drop_without_applying_deltas();
    // With no company at all the sentence stays and no skeleton is drawn.
    let mut none = AppCtx::default();
    let out = frame(&ctx, 0.1, |ui| {
        let _ = screen.ui(ui, &mut none);
    });
    assert!(
        texts(&out.shapes)
            .iter()
            .any(|t| t.contains("No company is open"))
    );
    assert_eq!(progress_names(&out), Vec::<String>::new());
    out.drop_without_applying_deltas();
}

#[test]
fn detail_kind_the_voucher_audit_card_shows_lines_until_the_log_is_read() {
    // provenance: index.html `balance-sheet.voucher-audit-loading`: `skelLines('Loading Audit')`
    // in the Audit card, the "Read-only here" line kept.
    let ctx = context(ThemeKind::Light);
    let api = sample("s28_detail.ledgerly");
    let books = api.books().unwrap().value().unwrap();
    let id = books
        .vouchers
        .values()
        .find(|v| v.number.as_deref() == Some("SI/0412"))
        .unwrap()
        .id;
    let worker = ApiWorker::spawn(api).unwrap();
    let hold = worker.hold();
    let mut screen = VoucherViewScreen::new(id);
    let mut app = AppCtx {
        api: Some(worker),
        books: Some(books),
        ..AppCtx::default()
    };
    let out = frame(&ctx, 0.0, |ui| {
        let _ = screen.ui(ui, &mut app);
    });
    let drawn = texts(&out.shapes);
    assert!(
        progress_names(&out).contains(&"Loading Audit".to_owned()),
        "{:?}",
        progress_names(&out)
    );
    assert!(
        !drawn.iter().any(|t| t.contains("Reading the audit log")),
        "{drawn:?}"
    );
    assert!(
        drawn.iter().any(|t| t.starts_with("Read-only here")),
        "{drawn:?}"
    );
    out.drop_without_applying_deltas();
    drop(hold);
    let _ = until_gone(&ctx, &mut screen, &mut app);
}

#[test]
fn ai_card_kind_the_tier_gate_shows_a_skeleton_where_its_note_will_be() {
    // provenance: index.html `ask.gate-reading`: the box disabled and `skelLines('Loading Ask
    // your books')` where the tier note goes. The gate's reason stays None while reading
    // (s5_ai_screens, i18n_ai), so nothing is said about the tier.
    let ctx = context(ThemeKind::Light);
    let worker = ApiWorker::spawn(sample("s28_gate.ledgerly")).unwrap();
    let hold = worker.hold();
    let mut screen = AskScreen::default();
    let mut app = AppCtx {
        api: Some(worker),
        ..AppCtx::default()
    };
    let out = frame(&ctx, 0.0, |ui| {
        let _ = screen.ui(ui, &mut app);
    });
    assert_eq!(
        progress_names(&out),
        vec!["Loading Ask your books".to_owned()]
    );
    out.drop_without_applying_deltas();
    drop(hold);
    let _ = until_gone(&ctx, &mut screen, &mut app);
    assert!(screen.loaded());
}

#[test]
fn with_reduce_motion_a_waiting_screen_draws_the_same_frame_at_any_time() {
    let ctx = context(ThemeKind::HighContrast);
    skeleton::set_motion(&ctx, Motion::Still);
    let worker = ApiWorker::spawn(sample("s28_still.ledgerly")).unwrap();
    let hold = worker.hold();
    let mut screen = ReportViewScreen::worker(ReportSource::worker(balance_sheet())).unwrap();
    let mut app = AppCtx {
        api: Some(worker),
        ..AppCtx::default()
    };
    let a = frame(&ctx, 0.3, |ui| {
        let _ = screen.ui(ui, &mut app);
    });
    // The screen itself polls the worker while it waits; with Reduce motion on it asks for a
    // frame 250 ms later, not at once (`skeleton::poll_repaint`, checked in
    // tests/s28_company_chip.rs). That the skeleton asks for none with Reduce motion on is
    // checked above in `with_reduce_motion_the_frames_are_identical_and_nothing_repaints`.
    let a_shapes = format!("{:?}", a.shapes);
    a.drop_without_applying_deltas();
    assert_eq!(
        skeleton::shown(&ctx),
        vec!["Loading Balance sheet".to_owned()]
    );
    let b = frame(&ctx, 1.1, |ui| {
        let _ = screen.ui(ui, &mut app);
    });
    assert_eq!(a_shapes, format!("{:?}", b.shapes));
    b.drop_without_applying_deltas();
    drop(hold);
}

// ---- the Reduce motion setting ---------------------------------------------------------------
//
// provenance: index.html `backup.updates-reduced-motion` and the palette's "Reduce motion"
// (DESIGN.md "Skeleton"): the theme choice has no settings page in the app, so the switch sits
// on Backups and updates, Updates tab, with key M, kept on this computer, not in the company file.

fn pref_dir(name: &str) -> std::path::PathBuf {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_dir_all(&dir);
    dir
}

fn key_frame(ctx: &Context, time: f64, key: egui::Key, body: impl FnMut(&mut Ui)) -> FullOutput {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH, 800.0))),
        time: Some(time),
        events: vec![egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
        ..RawInput::default()
    };
    ctx.run_ui(input, body)
}

#[test]
fn the_motion_choice_is_kept_in_a_file_and_a_missing_file_is_off() {
    let dir = pref_dir("s28_motion_pref");
    assert_eq!(ledgerly_app::motion_pref::load(&dir), Ok(false));
    ledgerly_app::motion_pref::save(&dir, true).unwrap();
    assert_eq!(ledgerly_app::motion_pref::load(&dir), Ok(true));
    ledgerly_app::motion_pref::save(&dir, false).unwrap();
    assert_eq!(ledgerly_app::motion_pref::load(&dir), Ok(false));
    std::fs::write(dir.join("reduce-motion.toml"), "reduce = maybe").unwrap();
    assert!(
        ledgerly_app::motion_pref::load(&dir).is_err(),
        "a bad file is reported"
    );
}

#[test]
fn m_on_the_updates_tab_turns_reduce_motion_on_and_keeps_it() {
    use ledgerly_api::update_check::UpdateChecker;
    use ledgerly_app::screens::backup::{BackupScreen, Tab};
    let ctx = context(ThemeKind::Light);
    let dir = pref_dir("s28_motion_backup");
    let mut screen =
        BackupScreen::with_update_check(Tab::Updates, Some(dir.clone()), UpdateChecker::github());
    let mut app = AppCtx::default();
    let out = frame(&ctx, 0.0, |ui| {
        let _ = screen.ui(ui, &mut app);
    });
    let drawn = texts(&out.shapes);
    out.drop_without_applying_deltas();
    assert!(drawn.iter().any(|t| t == "Reduce motion"), "{drawn:?}");
    assert!(!skeleton::reduced(&ctx));
    key_frame(&ctx, 0.1, egui::Key::M, |ui| {
        let _ = screen.ui(ui, &mut app);
    })
    .drop_without_applying_deltas();
    assert!(skeleton::reduced(&ctx));
    assert_eq!(ledgerly_app::motion_pref::load(&dir), Ok(true));
    let out = frame(&ctx, 0.2, |ui| {
        let _ = screen.ui(ui, &mut app);
    });
    let drawn = texts(&out.shapes);
    out.drop_without_applying_deltas();
    assert!(
        drawn
            .iter()
            .any(|t| t.starts_with("On. Loading placeholders stay still")),
        "{drawn:?}"
    );
    key_frame(&ctx, 0.3, egui::Key::M, |ui| {
        let _ = screen.ui(ui, &mut app);
    })
    .drop_without_applying_deltas();
    assert!(!skeleton::reduced(&ctx));
    assert_eq!(ledgerly_app::motion_pref::load(&dir), Ok(false));
}

#[test]
fn the_palette_command_toggles_reduce_motion_and_a_kept_choice_applies_at_start() {
    use ledgerly_app::palette::{PaletteTarget, RunCommand};
    use ledgerly_app::shell::Shell;
    // The command is listed after Switch theme, named as the mock names it.
    let all = RunCommand::ALL;
    let theme = all
        .iter()
        .position(|c| *c == RunCommand::SwitchTheme)
        .unwrap();
    let motion = all
        .iter()
        .position(|c| *c == RunCommand::ReduceMotion)
        .unwrap();
    assert_eq!(motion, theme + 1);
    assert_eq!(RunCommand::ReduceMotion.label(), "Reduce motion");

    let dir = pref_dir("s28_motion_shell");
    let mut shell = Shell::cold_start_with_recent(Some(dir.clone()));
    let ctx = context(ThemeKind::Light);
    let show = |shell: &mut Shell, t: f64, events: Vec<egui::Event>| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH, 800.0))),
            time: Some(t),
            events,
            ..RawInput::default()
        };
        ctx.run_ui(input, |ui| shell.show(ui))
            .drop_without_applying_deltas();
    };
    let press = |key, modifiers| egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    show(&mut shell, 0.0, vec![]);
    show(&mut shell, 0.05, vec![]);
    assert!(!skeleton::reduced(&ctx));
    // Ctrl+K, "Reduce motion", Enter: the palette path a person takes.
    show(
        &mut shell,
        0.1,
        vec![press(egui::Key::K, egui::Modifiers::COMMAND)],
    );
    show(&mut shell, 0.15, vec![]);
    shell.palette_mut().set_query("reduce motion");
    let picked = shell
        .palette_mut()
        .results()
        .first()
        .map(|e| e.target.clone());
    assert_eq!(picked, Some(PaletteTarget::Run(RunCommand::ReduceMotion)));
    show(&mut shell, 0.2, vec![]);
    show(
        &mut shell,
        0.25,
        vec![press(egui::Key::Enter, egui::Modifiers::NONE)],
    );
    show(&mut shell, 0.3, vec![]);
    assert!(skeleton::reduced(&ctx));
    assert_eq!(ledgerly_app::motion_pref::load(&dir), Ok(true));

    // A new start with the kept choice draws skeletons still from the first frame.
    let fresh = context(ThemeKind::Light);
    let mut again = Shell::cold_start_with_recent(Some(dir));
    frame(&fresh, 0.0, |ui| again.show(ui)).drop_without_applying_deltas();
    assert!(skeleton::reduced(&fresh));
}
