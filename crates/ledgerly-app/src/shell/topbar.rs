//! The top bar (48 px, `.top` in `design/mock-v2/index.html`): the brand, the company chip (F3),
//! the date chip (F2), the period-lock chip, the search chip (Ctrl+K), the AI chip, the theme
//! switch and the keyboard map.
//!
//! The rule: a chip shows only what is known. The words come from the pure functions below, so
//! tests can read them without drawing:
//!
//! * [`company_chip`] names the open company from its books. While a company opens and its books
//!   are read, it names the company the opener read from the file, or is a skeleton chip when no
//!   name is known. It says "No company open" only when none is open or opening, and never names
//!   a company it was not given.
//! * [`lock_chip`] returns `None` (the chip is hidden) while no lock date is known.
//! * [`ai_chip`] says "AI: not set up" while no AI tier is stored. It names a tier only when one is
//!   stored, so it never claims a privacy tier that nothing enforces (parity report, section 6).
//!   While a company just opened has its tier read, the AI chip is a skeleton chip, so the
//!   previous company's tier is never shown for it.
//! * While a screen opens a company file, the company and AI chips are skeleton chips and the
//!   lock chip is hidden: the company open before is not the one opening.
//! * [`date_chip`] shows the date it is given; the shell passes today's date.
//!
//! F2 (change date) has no screen yet: its chip says so when clicked (through the key bar's
//! notice) rather than doing nothing. F3 (switch company) opens the company switch.

use egui::{Align, Layout, Pos2, Rect, Sense, Stroke, Ui, Vec2, pos2, vec2};
use ledgerly_core::{Date, FinancialYear};
use time::Weekday;

use super::chrome::ChromeCmd;
use super::navigate::{AI_SETTINGS_KEY, KEYS_KEY};
use crate::i18n::Tr;
use crate::palette::PaletteTarget;
use crate::screen::AiTier;
use crate::theme::{ThemeKind, Tokens};
use crate::theme_pref::ThemeChoice;
use crate::ui::chip::{self, Chip, SEARCH_MAX_WIDTH};
use crate::ui::icon::Icon;
use crate::ui::{bold_font, format};
use crate::{AppCtx, Opening};

/// The search chip's words (`design/mock-v2/index.html`, `renderShell`).
/// Side of the brand mark, in points (`.brand svg{width:24px}`).
const BRAND_MARK: f32 = 24.0;
/// The brand's size, in points (`.brand{font-size:15px}`).
const BRAND_SIZE: f32 = 15.0;
/// Gap between top bar items, in points (`.top{gap:8px}`).
const GAP: f32 = 8.0;

/// The company chip's words: the open company's name and financial year (`Name FY 2026-27`),
/// from its books or, while they are read, from what the opener read from the file. With a
/// company opening and no name known, the skeleton chip's accessible name ("Loading the company
/// name"); with none open, "No company open".
#[must_use]
pub fn company_chip(ctx: &AppCtx) -> String {
    match company_words(ctx) {
        CompanyWords::Named(name, fy) => format!("{name} {fy}"),
        CompanyWords::Loading(label) | CompanyWords::NoCompany(label) => label,
    }
}

/// What the company chip shows.
enum CompanyWords {
    /// The name (bold) and `FY 2026-27`.
    Named(String, String),
    /// A company is opening and no name is known: a skeleton chip named by this label.
    Loading(String),
    /// No company is open or opening: these words.
    NoCompany(String),
}

/// What the company chip shows, from the books first, then the company being opened.
fn company_words(ctx: &AppCtx) -> CompanyWords {
    let fy = |year: &str| ctx.tr.tf("topbar.fy", &[("year", year)]);
    if let Some(books) = ctx.books.as_ref() {
        let year = FinancialYear {
            start: books.company.fy_start,
        }
        .label();
        return CompanyWords::Named(books.company.name.clone(), fy(&year));
    }
    match &ctx.opening {
        Some(Opening::Named { name, year }) => CompanyWords::Named(name.clone(), fy(year)),
        Some(Opening::Unnamed) => CompanyWords::Loading(ctx.tr.t("topbar.company_loading")),
        None => CompanyWords::NoCompany(ctx.tr.t("topbar.no_company")),
    }
}

/// What the company chip shows this frame: while a company file opens, a skeleton chip, since
/// the company open now is not the one opening and nothing of it is shown.
fn chip_words(ctx: &AppCtx, waits: &Waits) -> CompanyWords {
    if waits.opening_file {
        CompanyWords::Loading(ctx.tr.t("topbar.company_loading"))
    } else if let Some(group) = &waits.group {
        CompanyWords::Named(group.clone(), ctx.tr.lit("Group company"))
    } else {
        company_words(ctx)
    }
}

/// Width of the skeleton block in the AI chip, in points (the mock's 110 px in
/// `ai.home.loading-unnamed`).
const AI_SKELETON: f32 = 110.0;

/// Width of the skeleton block in the company chip, in points (the mock's 140 px in
/// `home.loading-unnamed`).
const COMPANY_SKELETON: f32 = 140.0;

/// A theme's name in `tr`.
#[must_use]
pub fn theme_name(theme: ThemeKind, tr: &Tr) -> String {
    match theme {
        ThemeKind::Light => tr.t("theme.light"),
        ThemeKind::Dark => tr.t("theme.dark"),
        ThemeKind::HighContrast => tr.t("theme.high_contrast"),
    }
}

/// A theme choice's name in `tr`.
fn choice_name(choice: ThemeChoice, tr: &Tr) -> String {
    match choice {
        ThemeChoice::System => tr.t("theme.system"),
        ThemeChoice::Light | ThemeChoice::Dark | ThemeChoice::HighContrast => {
            theme_name(choice.drawn(None), tr)
        }
    }
}

/// The date chip's words, such as `Sat, 21 Nov 2026` (the mock's top bar).
#[must_use]
pub fn date_chip(today: Date, tr: &Tr) -> String {
    format!(
        "{}, {}",
        weekday_abbrev(today.weekday(), tr),
        format::date(today)
    )
}

/// The three-letter English abbreviation of a weekday.
fn weekday_abbrev(day: Weekday, tr: &Tr) -> String {
    let key = match day {
        Weekday::Monday => "topbar.weekday.mon",
        Weekday::Tuesday => "topbar.weekday.tue",
        Weekday::Wednesday => "topbar.weekday.wed",
        Weekday::Thursday => "topbar.weekday.thu",
        Weekday::Friday => "topbar.weekday.fri",
        Weekday::Saturday => "topbar.weekday.sat",
        Weekday::Sunday => "topbar.weekday.sun",
    };
    tr.t(key)
}

/// The lock chip's words, `Locked to 31 Mar 2026`, or `None` while no lock date is known (the
/// chip is then not drawn).
#[must_use]
pub fn lock_chip(lock: Option<Date>, tr: &Tr) -> Option<String> {
    lock.map(|date| tr.tf("topbar.locked_to", &[("date", &format::date_in(date, tr))]))
}

/// The AI chip's words: the stored tier, or "AI: not set up" while none is stored.
#[must_use]
pub fn ai_chip(tier: Option<AiTier>, tr: &Tr) -> String {
    match tier {
        None => tr.t("topbar.ai_not_set"),
        Some(AiTier::Off) => tr.t("topbar.ai_off"),
        Some(AiTier::Local) => tr.t("topbar.ai_local"),
        Some(AiTier::Cloud) => tr.t("topbar.ai_cloud"),
    }
}

/// The AI chip's icon and tint (`.aichip[data-tier]`): local in `ok`, cloud in `ai`, off and not
/// set up in `text-3`.
fn ai_look(tier: Option<AiTier>, t: &Tokens) -> (Icon, egui::Color32) {
    match tier {
        Some(AiTier::Local) => (Icon::Cpu, t.ok),
        Some(AiTier::Cloud) => (Icon::Cloud, t.ai),
        Some(AiTier::Off) | None => (Icon::Off, t.text_3),
    }
}

/// Paints the brand mark (`.brand svg` in the mock): an accent square with rounded corners, an L
/// stroke and two shorter lines in the on-accent colour.
#[allow(clippy::float_arithmetic, reason = "scaling the 24-unit mark")]
fn brand_mark(ui: &mut Ui, t: &Tokens) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(BRAND_MARK), Sense::hover());
    let painter = ui.painter();
    let unit = rect.width() / 24.0;
    let at = |x: f32, y: f32| -> Pos2 { rect.min + vec2(x * unit, y * unit) };
    painter.rect_filled(rect, 6.0 * unit, t.accent);
    let main = Stroke::new(2.4 * unit, t.on_accent);
    painter.add(egui::Shape::line(
        vec![at(8.0, 6.0), at(8.0, 17.0), at(17.0, 17.0)],
        main,
    ));
    for end in [at(8.0, 6.0), at(17.0, 17.0)] {
        painter.circle_filled(end, main.width / 2.0, t.on_accent);
    }
    let soft = t.on_accent.gamma_multiply(0.75);
    for y in [6.5, 11.0] {
        painter.line_segment([at(12.0, y), at(17.0, y)], Stroke::new(2.0 * unit, soft));
        for x in [12.0, 17.0] {
            painter.circle_filled(at(x, y), unit, soft);
        }
    }
}

/// What the top bar is waiting on, which decides what its chips may show.
#[derive(Clone, Debug, Default)]
pub(super) struct Waits {
    /// The first run's setup wizard is on screen with no company open: one "New company" chip.
    pub setting_up: bool,
    /// A screen is opening a company file: the company chip is a skeleton chip, the lock chip
    /// is hidden and the AI chip is a skeleton chip, so nothing of the company open before shows.
    pub opening_file: bool,
    /// The AI tier of a company just handed over is being read: the AI chip is a skeleton chip.
    pub ai_reading: bool,
    /// The group company on screen: the chip names it, not the company opened before it, and that
    /// company's lock date is hidden.
    pub group: Option<String>,
}

/// Draws the top bar and returns what the user asked for in it.
#[allow(clippy::float_arithmetic, reason = "centring the search chip")]
pub(super) fn top_bar(
    ui: &mut Ui,
    ctx: &AppCtx,
    today: Date,
    theme: (ThemeKind, ThemeChoice),
    waits: &Waits,
    t: &Tokens,
) -> Vec<ChromeCmd> {
    let mut cmds = Vec::new();
    ui.spacing_mut().item_spacing.x = GAP;
    let full = ui.max_rect();
    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
        brand_mark(ui, t);
        ui.label(
            egui::RichText::new("Ledgerly")
                .font(bold_font(ui, BRAND_SIZE))
                .color(t.text),
        );
        ui.add_space(6.0);
        // The right side's width first, so the left chips and the search chip can take what is
        // left. It is drawn last: the keyboard goes left to right (UX review F-13).
        let ai = AiWords::of(ctx, waits.ai_reading || waits.opening_file, t);
        let right = full.right() - right_width(ui, &ai);
        let limit = right - 2.0 * GAP - chip::SEARCH_MIN_WIDTH;
        cmds.extend(left_chips(ui, ctx, today, waits, limit));
        let left_end = ui.cursor().min.x;
        let room = (right - left_end - 2.0 * GAP).max(0.0);
        let width = room.min(SEARCH_MAX_WIDTH);
        // `margin:0 auto`: centred in the free space between the two sides.
        let x = left_end + GAP + (room - width) / 2.0;
        let search = Rect::from_min_size(
            pos2(x, full.center().y - chip::SEARCH_HEIGHT / 2.0),
            vec2(width, chip::SEARCH_HEIGHT),
        );
        let response = ui
            .scope_builder(egui::UiBuilder::new().max_rect(search), |ui| {
                chip::search_chip(
                    ui,
                    width,
                    &ctx.tr
                        .t(if crate::release::has(ledgerly_api::AiFeature::Ask) {
                            "topbar.search_text"
                        } else {
                            "topbar.search_text_no_ai"
                        }),
                    "Ctrl+K",
                )
            })
            .inner;
        if response
            .on_hover_text(ctx.tr.t("topbar.palette_hover"))
            .clicked()
        {
            cmds.push(ChromeCmd::OpenPalette);
        }
        let place = Rect::from_min_max(pos2(right, full.top()), full.max);
        right_items(ui, ctx, theme, &ai, &mut cmds, place);
    });
    cmds
}

/// The chip of the first run's setup wizard: "New company".
fn new_company_chip(ui: &mut Ui, ctx: &AppCtx) {
    let words = ctx.tr.lit("New company");
    chip::chip_parts(
        ui,
        Chip {
            icon: Some(Icon::Building),
            bold: Some(words.as_str()),
            ..Chip::default()
        },
    );
}

/// The company, date and lock chips. On a narrow window the ones that would end past `limit`
/// are left out, the lock chip first and then the date chip, so no chip runs under the search
/// chip or the right side (S22). The company chip always shows.
#[allow(clippy::float_arithmetic, reason = "adding chip widths")]
fn left_chips(ui: &mut Ui, ctx: &AppCtx, today: Date, waits: &Waits, limit: f32) -> Vec<ChromeCmd> {
    let mut cmds = Vec::new();
    if waits.setting_up {
        // The first run (`index.html:896`): one chip, with no key, no date and no lock.
        new_company_chip(ui, ctx);
        return cmds;
    }
    let words = chip_words(ctx, waits);
    let company = match &words {
        CompanyWords::Named(name, fy) => Chip {
            icon: Some(Icon::Building),
            bold: Some(name.as_str()),
            text: fy.as_str(),
            key: Some("F3"),
            ..Chip::default()
        },
        CompanyWords::Loading(label) => Chip {
            icon: Some(Icon::Building),
            key: Some("F3"),
            skeleton: Some(COMPANY_SKELETON),
            name: Some(label.as_str()),
            ..Chip::default()
        },
        CompanyWords::NoCompany(label) => Chip {
            icon: Some(Icon::Building),
            text: label.as_str(),
            key: Some("F3"),
            ..Chip::default()
        },
    };
    let date = date_chip(today, &ctx.tr);
    let date_parts = Chip {
        icon: Some(Icon::Cal),
        bold: Some(date.as_str()),
        key: Some("F2"),
        ..Chip::default()
    };
    let own_lock = ctx
        .lock_date
        .filter(|_| !waits.opening_file && waits.group.is_none());
    let lock = lock_chip(own_lock, &ctx.tr);
    let lock_parts = lock.as_deref().map(|text| Chip {
        icon: Some(Icon::Lock),
        text,
        ..Chip::default()
    });
    let start = ui.cursor().min.x;
    let company_end = start + chip::chip_width(ui, company);
    let date_end = company_end + GAP + chip::chip_width(ui, date_parts);
    let lock_end = lock_parts.map(|l| date_end + GAP + chip::chip_width(ui, l));
    let show_date = date_end <= limit;
    let show_lock = show_date && lock_end.is_some_and(|end| end <= limit);
    let response = match &words {
        // The skeleton chip is one progress node named for what loads, and shimmers as the
        // other skeletons do; it stays the F3 button.
        CompanyWords::Loading(label) => {
            crate::ui::skeleton::group(ui, label, |ui| chip::chip_parts(ui, company))
        }
        CompanyWords::Named(..) | CompanyWords::NoCompany(_) => chip::chip_parts(ui, company),
    };
    if response
        .on_hover_text(ctx.tr.t("topbar.switch_company_hover"))
        .clicked()
    {
        cmds.push(ChromeCmd::SwitchCompany);
    }
    if show_date
        && chip::chip_parts(ui, date_parts)
            .on_hover_text(ctx.tr.t("topbar.date_hover"))
            .clicked()
    {
        cmds.push(ChromeCmd::Say(ctx.tr.t("topbar.date_missing")));
    }
    if let Some(parts) = lock_parts.filter(|_| show_lock) {
        chip::chip_parts(ui, parts).on_hover_text(ctx.tr.t("topbar.lock_hover"));
    }
    cmds
}

/// The AI chip's words and look: the stored tier, or a skeleton while the new company's is read
/// (never the tier of the company open before; in a release with no AI it is always "AI off").
struct AiWords {
    reading: bool,
    words: String,
    icon: Icon,
    tint: egui::Color32,
}

impl AiWords {
    fn of(ctx: &AppCtx, ai_reading: bool, t: &Tokens) -> Self {
        let reading = ai_reading && crate::release::ai_enabled();
        let tier = if reading {
            None
        } else {
            crate::release::effective_tier(ctx.ai_tier)
        };
        let (icon, tint) = ai_look(tier, t);
        let words = if reading {
            ctx.tr.t("topbar.ai_loading")
        } else {
            ai_chip(tier, &ctx.tr)
        };
        Self {
            reading,
            words,
            icon,
            tint,
        }
    }

    fn chip(&self) -> Chip<'_> {
        let base = Chip {
            icon: Some(self.icon),
            tint: Some(self.tint),
            ..Chip::default()
        };
        if self.reading {
            Chip {
                skeleton: Some(AI_SKELETON),
                name: Some(self.words.as_str()),
                ..base
            }
        } else {
            Chip {
                text: self.words.as_str(),
                ..base
            }
        }
    }
}

/// How wide [`right_items`] draws: the AI chip and the two icon buttons.
#[allow(clippy::float_arithmetic, reason = "adding three widths")]
fn right_width(ui: &Ui, ai: &AiWords) -> f32 {
    chip::chip_width(ui, ai.chip()) + 2.0 * (GAP + chip::SEARCH_HEIGHT)
}

/// The AI chip, the theme switch and the keyboard map, left to right in `place`.
fn right_items(
    ui: &mut Ui,
    ctx: &AppCtx,
    (theme, choice): (ThemeKind, ThemeChoice),
    ai: &AiWords,
    cmds: &mut Vec<ChromeCmd>,
    place: Rect,
) {
    // A child that does not move the bar's cursor.
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(place)
            .layout(Layout::left_to_right(Align::Center)),
    );
    let ui = &mut child;
    ui.spacing_mut().item_spacing.x = GAP;
    let response = if ai.reading {
        crate::ui::skeleton::group(ui, &ai.words, |ui| chip::chip_parts(ui, ai.chip()))
    } else {
        chip::chip_parts(ui, ai.chip())
    };
    if response
        .on_hover_text(ctx.tr.t("topbar.ai_privacy_hover"))
        .clicked()
    {
        cmds.push(ChromeCmd::OpenOnTop(PaletteTarget::Report(
            AI_SETTINGS_KEY.to_owned(),
        )));
    }
    let theme_icon = match theme {
        ThemeKind::Light => Icon::Sun,
        ThemeKind::Dark | ThemeKind::HighContrast => Icon::Contrast,
    };
    // A small menu of the themes with the current one checked, not a button that cycles (UX
    // review F-42).
    let button = chip::icon_button(
        ui,
        theme_icon,
        &ctx.tr.tf(
            "topbar.theme_hover",
            &[("theme", &choice_name(choice, &ctx.tr))],
        ),
    );
    let _menu = egui::Popup::menu(&button).show(|ui| {
        for one in ThemeChoice::ALL {
            if ui.radio(one == choice, choice_name(one, &ctx.tr)).clicked() {
                cmds.push(ChromeCmd::SetTheme(one));
                ui.close();
            }
        }
    });
    if chip::icon_button(ui, Icon::Kbd, &ctx.tr.t("topbar.keymap_hover")).clicked() {
        cmds.push(ChromeCmd::OpenOnTop(PaletteTarget::Report(
            KEYS_KEY.to_owned(),
        )));
    }
}
