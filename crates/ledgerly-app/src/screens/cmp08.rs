//! The GST returns screen of a composition company: FORM GST CMP-08 for a quarter, laid out as the
//! mock's `gst.cmp08` and `gst.cmp08-no-category` states (`design/mock-v2/index.html`,
//! `cmp08Screen`).
//!
//! A composition taxpayer (CGST Act s.10) files CMP-08 every quarter and GSTR-4 every year, not
//! GSTR-1 and GSTR-3B, so the screen has one tab. Every figure is the engine's
//! ([`ledgerly_api::Api::cmp08`]); each tax there is already rounded off to the nearest rupee
//! (CGST Act s.170). With no composition category recorded the screen shows no figure and asks
//! for the category declared in CMP-02, since the rate depends on it (CGST Rules rule 7).

use egui::{Frame, Margin, Rect, RichText, Sense, Ui, UiBuilder, vec2};
use ledgerly_api::{Api, Cmp08Amounts, Cmp08Layout, Cmp08Working, CompositionCategory};
use ledgerly_core::{Date, Gstin, Outcome, Paise, StateCode};
use ledgerly_model::Books;
use time::Month;

use crate::i18n::Tr;
use crate::screens::home::draw::{split_from, title};
use crate::screens::setup::form::{COMPOSITION_CATEGORIES, category_label};
use crate::screens::wire::{Done, Latest, unsupported_text};
use crate::shell::navigate::NavError;
use crate::theme::{
    RADIUS_M, RADIUS_XS, SPACE_3, TEXT_BODY, TEXT_CAP, TEXT_META, border_width, shadow_1,
};
use crate::ui::button::{ButtonKind, button, button_icon};
use crate::ui::icon::Icon;
use crate::ui::note::{NoteKind, note};
use crate::ui::option_card::{OptionCard, option_grid};
use crate::ui::table::{self, CellPlace, RowState, T_HEAD_HEIGHT, T_ROW_HEIGHT, T_TOTAL_HEIGHT};
use crate::ui::{bold_font, kind, para, tokens};
use crate::{AppCtx, Screen, ScreenAction};

/// Width of the Value column.
const VALUE_W: f32 = 96.0;
/// Width of each tax column.
const TAX_W: f32 = 78.0;
/// The least width of a row's words: beside the card on a 1024 window they were one letter wide
/// (round s111), so the card goes under the table there.
const LABEL_LEAST: f32 = 180.0;
/// Space above and below a row's label (`td{padding:7px 10px}`).
const ROW_PAD_Y: f32 = 7.0;
/// A body line with no selection, hover or fill.
const PLAIN: RowState = RowState {
    selected: false,
    hovered: false,
    sub: false,
};
/// What a cell the engine did not work out shows; the reason is listed under the table.
const NOT_WORKED_OUT: &str = "\u{2014}";

/// What the screen has from the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cmp08Feed {
    /// The first answer has not come.
    Loading,
    /// No composition category is recorded: the screen asks for it.
    NoCategory,
    /// The quarter's working.
    Working(Box<Cmp08Working>),
    /// The engine does not support the working; the words say why.
    Unsupported(String),
    /// The call failed.
    Failed(String),
}

/// The first day of the last quarter that ended before `today` (quarters start in April, July,
/// October and January, Rule 62(1)(i) "for each quarter"): for 21 November 2026, 1 July 2026.
///
/// # Errors
/// The date message when the quarter is outside the calendar.
pub fn last_ended_quarter(today: Date) -> Result<Date, String> {
    let month = u8::from(today.month());
    let first = (month - 1) / 3 * 3 + 1;
    let current = Month::try_from(first).map_err(|e| e.to_string())?;
    let start = Date::from_calendar_date(today.year(), current, 1).map_err(|e| e.to_string())?;
    quarter_back(start, 1)
}

/// The first day of the quarter `n` quarters before the one starting on `start`.
///
/// # Errors
/// The date message when the quarter is outside the calendar.
pub fn quarter_back(start: Date, n: u8) -> Result<Date, String> {
    let months = i32::from(u8::from(start.month())) - 1 - 3 * i32::from(n);
    let year = start.year() + months.div_euclid(12);
    let month = u8::try_from(months.rem_euclid(12) + 1).map_err(|e| e.to_string())?;
    let month = Month::try_from(month).map_err(|e| e.to_string())?;
    Date::from_calendar_date(year, month, 1).map_err(|e| e.to_string())
}

/// The last month of the quarter starting on `start`, and its year.
fn quarter_end_month(start: Date) -> (Month, i32) {
    let end = start.month().next().next();
    let year = if end < start.month() {
        start.year() + 1
    } else {
        start.year()
    };
    (end, year)
}

/// The quarter as the period button reads: `Jul to Sep 2026`.
#[must_use]
pub fn quarter_short(start: Date, tr: &Tr) -> String {
    let (end, year) = quarter_end_month(start);
    tr.tf(
        "cmp08.quarter",
        &[
            (
                "from",
                &crate::ui::format::month_abbrev_in(start.month(), tr),
            ),
            ("to", &crate::ui::format::month_abbrev_in(end, tr)),
            ("year", &year.to_string()),
        ],
    )
}

/// The quarter as the subtitle reads: `July to September 2026`.
#[must_use]
pub fn quarter_long(start: Date, tr: &Tr) -> String {
    let (end, year) = quarter_end_month(start);
    tr.tf(
        "cmp08.quarter",
        &[
            ("from", &crate::ui::format::month_name_in(start.month(), tr)),
            ("to", &crate::ui::format::month_name_in(end, tr)),
            ("year", &year.to_string()),
        ],
    )
}

/// The rate line of the side card for `category`, with its rule.
fn rate_key(category: CompositionCategory) -> &'static str {
    match category {
        CompositionCategory::Manufacturer => "cmp08.rate.manufacturer",
        CompositionCategory::ScheduleIIRestaurant => "cmp08.rate.restaurant",
        CompositionCategory::OtherSupplier => "cmp08.rate.other",
        CompositionCategory::Section10_2A => "cmp08.rate.section_10_2a",
    }
}

/// The description and short rate of a category's card in the picker.
fn card_keys(category: CompositionCategory) -> (&'static str, &'static str) {
    match category {
        CompositionCategory::Manufacturer => {
            ("cmp08.desc.manufacturer", "cmp08.short.manufacturer")
        }
        CompositionCategory::ScheduleIIRestaurant => {
            ("cmp08.desc.restaurant", "cmp08.short.restaurant")
        }
        CompositionCategory::OtherSupplier => ("cmp08.desc.other", "cmp08.short.other"),
        CompositionCategory::Section10_2A => {
            ("cmp08.desc.section_10_2a", "cmp08.short.section_10_2a")
        }
    }
}

/// Reads the category and, when there is one, the working of the quarter.
fn fetch(api: &mut Api, gstin: &Gstin, quarter: Date) -> Cmp08Feed {
    match api.composition_category_of(gstin) {
        Err(e) => Cmp08Feed::Failed(e.to_string()),
        Ok(Outcome::Unsupported(u)) => Cmp08Feed::Unsupported(unsupported_text(&u)),
        Ok(Outcome::Value(None)) => Cmp08Feed::NoCategory,
        Ok(Outcome::Value(Some(_))) => match api.cmp08(gstin, quarter) {
            Ok(Outcome::Value(w)) => Cmp08Feed::Working(Box::new(w)),
            Ok(Outcome::Unsupported(u)) => Cmp08Feed::Unsupported(unsupported_text(&u)),
            Err(e) => Cmp08Feed::Failed(e.to_string()),
        },
    }
}

/// A key the screen acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cmd {
    /// 1 to 4: choose that category in the picker.
    Pick(usize),
    /// Enter: record the chosen category, or choose the highlighted quarter.
    Enter,
    /// J or Down in the quarter list.
    Next,
    /// K or Up in the quarter list.
    Prev,
    /// Alt+F2: open the quarter list.
    Quarter,
    /// Ctrl+E: export the working as text.
    Export,
    /// Esc: close the quarter list, or go back.
    Back,
}

/// The CMP-08 screen.
pub struct Cmp08Screen {
    /// The composition registration.
    gstin: Gstin,
    /// Its state.
    state: StateCode,
    /// Every GSTIN of a company with several (round s111); empty for one.
    registrations: Vec<Gstin>,
    /// Those of them that are not on composition: their returns are on the other GST screen.
    regular: Vec<Gstin>,
    /// The one of those just chosen: that screen takes this one's place.
    leave_for: Option<Gstin>,
    /// The last quarter that has ended; the list offers it and the three before it.
    latest: Date,
    /// The quarter on show.
    quarter: Date,
    /// What the engine said.
    feed: Cmp08Feed,
    /// Why the signed-in user may not write the working to a file, if so.
    export_refused: Option<String>,
    /// The call in flight.
    call: Latest<(Cmp08Feed, Option<String>)>,
    /// A call is wanted: the screen just opened, or the quarter or category changed.
    wanted: Option<Call>,
    /// The category highlighted in the picker.
    pick: usize,
    /// The highlighted quarter while the quarter list is open (0 is the latest).
    picker: Option<usize>,
    /// What the last action said.
    notice: Option<String>,
    /// The strings of the current language.
    tr: Tr,
}

/// The call the screen is to make next.
#[derive(Debug, Clone, Copy)]
enum Call {
    /// Read the working of the quarter on show.
    Read,
    /// Record this category, then read the working.
    Record(CompositionCategory),
}

impl Cmp08Screen {
    /// The screen for `gstin` in `state`, on the quarter starting on `latest`, the last one ended.
    #[must_use]
    pub fn new(gstin: Gstin, state: StateCode, latest: Date) -> Self {
        Self {
            gstin,
            state,
            registrations: Vec::new(),
            regular: Vec::new(),
            leave_for: None,
            latest,
            quarter: latest,
            feed: Cmp08Feed::Loading,
            export_refused: None,
            call: Latest::default(),
            wanted: Some(Call::Read),
            pick: 0,
            picker: None,
            notice: None,
            tr: crate::i18n::current(),
        }
    }

    /// The same screen offering each GSTIN of `company`, when it has several (round s111): each
    /// furnishes its own statement (CGST Act s.25(4)).
    #[must_use]
    pub fn with_registrations(mut self, company: &ledgerly_model::Company) -> Self {
        if company.registrations.len() > 1 {
            let all = company.registrations.iter();
            self.registrations = all.map(|r| r.gstin.clone()).collect();
        }
        self
    }

    /// The GSTIN on show.
    #[must_use]
    pub fn gstin(&self) -> &Gstin {
        &self.gstin
    }

    /// Shows the statement of the registration at `at` of the list, for the quarter on show. One
    /// that is not on composition has its returns on the other GST screen, which opens instead.
    pub fn choose_registration(&mut self, at: usize) {
        let Some(gstin) = self.registrations.get(at).filter(|g| **g != self.gstin) else {
            return;
        };
        let Some(state) = gstin.state() else {
            return;
        };
        if self.regular.contains(gstin) {
            self.leave_for = Some(gstin.clone());
            return;
        }
        self.gstin = gstin.clone();
        self.state = state;
        self.feed = Cmp08Feed::Loading;
        self.notice = None;
        self.pick = 0;
        self.wanted = Some(Call::Read);
    }

    /// The list of the company's GSTINs, when it has several. Gives the one chosen.
    fn draw_gstin_picker(&self, ui: &mut Ui) -> Option<usize> {
        if self.registrations.is_empty() {
            return None;
        }
        let mut chosen = None;
        if crate::screens::gstin_choice::next_pressed(ui) {
            let at = self.registrations.iter().position(|g| *g == self.gstin);
            let next = at.map_or(0, |at| at.saturating_add(1));
            chosen = Some(if next < self.registrations.len() {
                next
            } else {
                0
            });
        }
        let label = self.tr.t("gstin_choice.label");
        ui.horizontal(|ui| {
            ui.label(crate::ui::para_text(&label, TEXT_META, tokens(ui).text_3));
            crate::ui::keycap::keycap(ui, crate::screens::gstin_choice::NEXT_KEY);
            let combo = egui::ComboBox::from_id_salt("cmp08-gstin")
                .selected_text(crate::screens::gstin_choice::gstin_label(&self.gstin))
                .width(260.0)
                .show_ui(ui, |ui| {
                    for (i, gstin) in self.registrations.iter().enumerate() {
                        let text = crate::screens::gstin_choice::gstin_label(gstin);
                        if ui.selectable_label(*gstin == self.gstin, text).clicked() {
                            chosen = Some(i);
                        }
                    }
                });
            crate::ui::a11y::name(ui, &combo.response, egui::Role::ComboBox, &label);
        });
        ui.add_space(SPACE_3);
        chosen
    }

    /// What the engine said last.
    #[must_use]
    pub fn feed(&self) -> &Cmp08Feed {
        &self.feed
    }

    /// The quarter on show.
    #[must_use]
    pub fn quarter(&self) -> Date {
        self.quarter
    }

    /// The quarters the list offers, latest first.
    fn quarters(&self) -> Vec<Date> {
        (0..4)
            .filter_map(|n| quarter_back(self.latest, n).ok())
            .collect()
    }

    fn tick(&mut self, worker: Option<&crate::worker::ApiWorker>) {
        if self.wanted.is_none() && self.call.is_stale() {
            self.wanted = Some(Call::Read);
        }
        if let Some(worker) = worker
            && let Some(record) = self.wanted.take()
        {
            let (gstin, quarter) = (self.gstin.clone(), self.quarter);
            self.call.start(worker, move |api| {
                if let Call::Record(category) = record {
                    match api.set_composition_category_of(&gstin, category) {
                        Ok(Outcome::Value(())) => {}
                        Ok(Outcome::Unsupported(u)) => {
                            return (Cmp08Feed::Unsupported(unsupported_text(&u)), None);
                        }
                        Err(e) => return (Cmp08Feed::Failed(e.to_string()), None),
                    }
                }
                (fetch(api, &gstin, quarter), super::export_refusal(api))
            });
        }
        match self.call.poll() {
            Some(Done::Ready((feed, refused))) => {
                self.feed = feed;
                self.export_refused = refused;
            }
            Some(Done::Lost) => self.feed = Cmp08Feed::Failed(self.tr.t("cmp08.lost")),
            None => {}
        }
    }

    fn apply(&mut self, cmd: Cmd) -> ScreenAction {
        if let Some(at) = self.picker {
            let count = self.quarters().len();
            match cmd {
                Cmd::Next => self.picker = Some((at + 1).min(count.saturating_sub(1))),
                Cmd::Prev => self.picker = Some(at.saturating_sub(1)),
                Cmd::Enter => self.choose_quarter(at),
                Cmd::Back | Cmd::Quarter => self.picker = None,
                Cmd::Pick(_) | Cmd::Export => {}
            }
            return ScreenAction::Stay;
        }
        match cmd {
            Cmd::Back => return ScreenAction::Pop,
            Cmd::Pick(n) if self.feed == Cmp08Feed::NoCategory => {
                self.pick = n.min(COMPOSITION_CATEGORIES.len() - 1);
            }
            Cmd::Enter if self.feed == Cmp08Feed::NoCategory => self.record(),
            Cmd::Quarter => {
                let at = self.quarters().iter().position(|q| *q == self.quarter);
                self.picker = Some(at.unwrap_or_default());
            }
            Cmd::Export => self.export(),
            Cmd::Pick(_) | Cmd::Enter | Cmd::Next | Cmd::Prev => {}
        }
        ScreenAction::Stay
    }

    /// Records the highlighted category, then reads the working again.
    fn record(&mut self) {
        if let Some(category) = COMPOSITION_CATEGORIES.get(self.pick) {
            self.wanted = Some(Call::Record(*category));
            self.feed = Cmp08Feed::Loading;
        }
    }

    fn choose_quarter(&mut self, at: usize) {
        self.picker = None;
        if let Some(quarter) = self.quarters().get(at).copied()
            && quarter != self.quarter
        {
            self.quarter = quarter;
            self.wanted = Some(Call::Read);
            self.feed = Cmp08Feed::Loading;
        }
    }

    /// Asks where to save the working's text and writes it there. Nothing is uploaded.
    fn export(&mut self) {
        let Cmp08Feed::Working(w) = &self.feed else {
            self.notice = Some(self.tr.t("cmp08.export.nothing"));
            return;
        };
        if let Some(why) = &self.export_refused {
            self.notice = Some(why.clone());
            return;
        }
        let text = ledgerly_api::cmp08_text(w);
        let name = format!("cmp08-{}-{}.txt", self.gstin.as_str(), self.quarter);
        let Some(path) = crate::ui::dialogs::save_file(
            &self.tr.t("cmp08.export.dialog"),
            Some(&name),
            &[("Text", &["txt"])],
        ) else {
            self.notice = Some(self.tr.t("cmp08.export.cancelled"));
            return;
        };
        let shown = path.display().to_string();
        self.notice = Some(match std::fs::write(&path, text) {
            Ok(()) => self.tr.tf("cmp08.export.saved", &[("path", &shown)]),
            Err(e) => self.tr.tf(
                "cmp08.export.failed",
                &[("path", &shown), ("error", &e.to_string())],
            ),
        });
    }

    fn subtitle_text(&self, tr: &Tr) -> String {
        tr.tf(
            "cmp08.subtitle",
            &[
                ("gstin", self.gstin.as_str()),
                ("state", self.state.name()),
                ("quarter", &quarter_long(self.quarter, tr)),
            ],
        )
    }

    fn draw(&mut self, ui: &mut Ui) -> ScreenAction {
        let mut action = ScreenAction::Stay;
        for cmd in read_keys(ui) {
            if matches!(self.apply(cmd), ScreenAction::Pop) {
                action = ScreenAction::Pop;
            }
        }
        let mut clicked = Vec::new();
        self.draw_head(ui, &mut clicked);
        if let Some(at) = self.draw_gstin_picker(ui) {
            self.choose_registration(at);
        }
        if let Some(text) = &self.notice {
            note(ui, NoteKind::Info, text);
            ui.add_space(SPACE_3);
        }
        self.draw_picker(ui, &mut clicked);
        egui::ScrollArea::vertical()
            .id_salt("cmp08-body")
            .auto_shrink([false, false])
            .show(ui, |ui| match &self.feed {
                Cmp08Feed::Loading => {
                    // The rows are on their way: a table skeleton, never a figure (s28).
                    crate::ui::card::card_flush(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        crate::ui::skeleton::table(
                            ui,
                            &crate::ui::skeleton::loading(&crate::Screen::title(self, &self.tr)),
                            &[
                                crate::ui::skeleton::Col::text(3.0, 0.55),
                                crate::ui::skeleton::Col::figure(1.0, 0.7),
                                crate::ui::skeleton::Col::figure(1.0, 0.7),
                                crate::ui::skeleton::Col::figure(1.0, 0.7),
                            ],
                            8,
                        );
                    });
                }
                Cmp08Feed::NoCategory => self.draw_categories(ui, &mut clicked),
                Cmp08Feed::Working(w) => self.draw_working(ui, w),
                Cmp08Feed::Unsupported(text) | Cmp08Feed::Failed(text) => {
                    note(ui, NoteKind::Bad, text);
                }
            });
        for cmd in clicked {
            if matches!(self.apply(cmd), ScreenAction::Pop) {
                action = ScreenAction::Pop;
            }
        }
        action
    }

    /// The page head with the Export text and quarter buttons, then the one tab.
    fn draw_head(&self, ui: &mut Ui, clicked: &mut Vec<Cmd>) {
        let subtitle = self.subtitle_text(&self.tr);
        let quarter = quarter_short(self.quarter, &self.tr);
        crate::ui::page_head::page_head(ui, &self.tr.t("gst.title"), Some(&subtitle), |ui| {
            let export = self.tr.t("cmp08.export_text");
            if button_icon(
                ui,
                Some(Icon::Upload),
                &export,
                Some("Ctrl+E"),
                ButtonKind::Secondary,
            )
            .clicked()
            {
                clicked.push(Cmd::Export);
            }
            if button_icon(
                ui,
                Some(Icon::Cal),
                &quarter,
                Some("Alt+F2"),
                ButtonKind::Secondary,
            )
            .clicked()
            {
                clicked.push(Cmd::Quarter);
            }
        });
        let tab = self.tr.t("cmp08.tab");
        crate::ui::tabs::tabs_with_keys(ui, &[(tab.as_str(), "1")], 0);
    }

    /// The open quarter list: the last four quarters that have ended.
    fn draw_picker(&mut self, ui: &mut Ui, clicked: &mut Vec<Cmd>) {
        let Some(at) = self.picker else {
            return;
        };
        let quarters = self.quarters();
        let mut chosen = None;
        crate::ui::card::card(ui, |ui| {
            title(ui, &self.tr.t("cmp08.picker.title"));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                for (i, q) in quarters.iter().enumerate() {
                    let kind_of = if i == at {
                        ButtonKind::Primary
                    } else {
                        ButtonKind::Secondary
                    };
                    if button(ui, &quarter_short(*q, &self.tr), None, kind_of).clicked() {
                        chosen = Some(i);
                    }
                }
            });
            ui.add_space(6.0);
            para(
                ui,
                &self.tr.t("cmp08.picker.hint"),
                TEXT_META,
                tokens(ui).text_3,
            );
        });
        ui.add_space(SPACE_3);
        if let Some(i) = chosen {
            self.picker = Some(i);
            clicked.push(Cmd::Enter);
        }
    }

    /// The category picker: four cards and Record (the mock's `gst.cmp08-no-category`).
    fn draw_categories(&self, ui: &mut Ui, clicked: &mut Vec<Cmd>) {
        const KEYS: [[&str; 1]; 4] = [["1"], ["2"], ["3"], ["4"]];
        let tr = &self.tr;
        crate::ui::card::card(ui, |ui| {
            ui.set_min_width(ui.available_width());
            title(ui, &tr.t("cmp08.pick.title"));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                para(ui, &tr.t("cmp08.pick.lead"), TEXT_BODY, tokens(ui).text_2);
                chip(
                    ui,
                    &tr.t("cmp08.chip.rule7"),
                    crate::ui::prov::ProvKind::Rule,
                );
            });
            ui.add_space(12.0);
            let cards: Vec<OptionCard<'_>> = COMPOSITION_CATEGORIES
                .iter()
                .zip(KEYS.iter())
                .enumerate()
                .map(|(i, (category, key))| {
                    let (desc, short) = card_keys(*category);
                    let mut card = OptionCard::new(
                        Icon::Building,
                        category_label(*category),
                        format!("{}\n{}", tr.t(desc), tr.t(short)),
                    )
                    .selected(i == self.pick);
                    card = card.keys(key);
                    card
                })
                .collect();
            let drawn = option_grid(ui, egui::Id::unique("cmp08-category"), 2, &cards);
            for (i, card) in drawn.iter().enumerate() {
                if card.response.clicked() {
                    clicked.push(Cmd::Pick(i));
                }
            }
            ui.add_space(14.0);
            if button(
                ui,
                &tr.t("cmp08.pick.record"),
                Some("Enter"),
                ButtonKind::Primary,
            )
            .clicked()
            {
                clicked.push(Cmd::Enter);
            }
        });
    }

    /// Table 3 in a card on the left and the category's card on the right.
    #[allow(clippy::float_arithmetic, reason = "the least width of the table")]
    fn draw_working(&self, ui: &mut Ui, w: &Cmp08Working) {
        split_from(
            ui,
            LABEL_LEAST + VALUE_W + TAX_W * 4.0,
            |ui| draw_table(ui, w, &self.tr),
            |ui| {
                crate::ui::card::card(ui, |ui| {
                    title(ui, &category_label(w.category));
                    let due = match &w.due {
                        Outcome::Value(d) => self.tr.tf(
                            "cmp08.due",
                            &[("date", &crate::ui::format::date_in(*d, &self.tr))],
                        ),
                        Outcome::Unsupported(u) => unsupported_text(u),
                    };
                    bullets(
                        ui,
                        &[
                            self.tr.t(rate_key(w.category)),
                            self.tr.t("cmp08.no_cess"),
                            due,
                            self.tr.t("cmp08.file_yourself"),
                        ],
                    );
                });
            },
        );
    }
}

/// One figure of a row: a value, or the reason it was not worked out.
type Figure<'a> = Result<Paise, (&'static str, &'a ledgerly_core::Unsupported)>;

/// A row of table 3: its label key, its source chip key, and its five figures, or the reason the
/// whole row was not worked out.
struct Row<'a> {
    label: &'static str,
    chip: Option<&'static str>,
    figures: Result<[Figure<'a>; 5], &'a ledgerly_core::Unsupported>,
}

fn amounts_row<'a>(
    label: &'static str,
    chip: Option<&'static str>,
    o: &'a Outcome<Cmp08Amounts>,
) -> Row<'a> {
    Row {
        label,
        chip,
        figures: match o {
            Outcome::Value(a) => Ok([
                Ok(a.value),
                Ok(a.integrated),
                Ok(a.central),
                Ok(a.state_ut),
                Ok(a.cess),
            ]),
            Outcome::Unsupported(u) => Err(u),
        },
    }
}

/// One figure of row 1, or the reason it was not worked out.
fn figure<'a>(column: &'static str, o: &'a Outcome<Paise>) -> Figure<'a> {
    match o {
        Outcome::Value(p) => Ok(*p),
        Outcome::Unsupported(u) => Err((column, u)),
    }
}

/// The rows of table 3 in the working's layout, the total last.
fn rows(w: &Cmp08Working) -> (Vec<Row<'_>>, Row<'_>) {
    let (first, total) = match w.layout {
        Cmp08Layout::Original => ("cmp08.row.1", "cmp08.row.3"),
        Cmp08Layout::ServicesSplit => ("cmp08.row.1_goods", "cmp08.row.3_split"),
    };
    let mut out = vec![Row {
        label: first,
        chip: Some("cmp08.chip.bills"),
        figures: match &w.outward {
            Outcome::Value(r) => Ok([
                Ok(r.value),
                Ok(r.integrated),
                figure("cmp08.col.central", &r.central),
                figure("cmp08.col.state_ut", &r.state_ut),
                figure("cmp08.col.cess", &r.cess),
            ]),
            Outcome::Unsupported(u) => Err(u),
        },
    }];
    if let Some(services) = &w.services {
        out.push(amounts_row(
            "cmp08.row.1a",
            Some("cmp08.chip.bills"),
            services,
        ));
    }
    if let Some(eco) = &w.services_eco {
        out.push(amounts_row("cmp08.row.1b", Some("cmp08.chip.bills"), eco));
    }
    out.push(amounts_row(
        "cmp08.row.2",
        Some("cmp08.chip.purchases"),
        &w.inward_reverse_charge,
    ));
    (out, amounts_row(total, None, &w.tax_payable))
}

/// The width of a tax column in a line `width` points wide: "Integrated" is whole where the table
/// has the page to itself.
fn tax_width(width: f32) -> f32 {
    if width >= 700.0 { TAX_W + 12.0 } else { TAX_W }
}

/// The label cell and the five figure cells of a line.
#[allow(clippy::float_arithmetic, reason = "laying out the columns")]
fn columns(line: Rect) -> [Rect; 6] {
    let tax_w = tax_width(line.width());
    let figures_w = VALUE_W + tax_w * 4.0;
    let label = Rect::from_min_max(
        line.min,
        egui::pos2(line.right() - figures_w, line.bottom()),
    );
    let cell = |x: f32, w: f32| {
        Rect::from_min_max(egui::pos2(x, line.top()), egui::pos2(x + w, line.bottom()))
    };
    let value = cell(label.right(), VALUE_W);
    let tax = |i: f32| cell(value.right() + tax_w * i, tax_w);
    [label, value, tax(0.0), tax(1.0), tax(2.0), tax(3.0)]
}

/// The table card: headings, the rows, the total, the line about rows 4 and 5, and the notes.
fn draw_table(ui: &mut Ui, w: &Cmp08Working, tr: &Tr) {
    let t = tokens(ui);
    let k = kind(ui);
    Frame::new()
        .fill(t.surface)
        .stroke(egui::Stroke::new(border_width(k), t.border))
        .corner_radius(RADIUS_M)
        .shadow(shadow_1(k))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let width = ui.available_width();
            let (head, _) = ui.allocate_exact_size(vec2(width, T_HEAD_HEIGHT), Sense::hover());
            table::paint_head_rule(ui, head);
            let font = bold_font(ui, TEXT_META);
            let [label, figures @ ..] = columns(head);
            table::paint_cell_text(
                ui,
                label,
                1.0,
                &tr.t("cmp08.col.table"),
                font.clone(),
                t.text_3,
                CellPlace::Left(table::CELL_PAD_X),
            );
            for (r, key) in figures.into_iter().zip([
                "cmp08.col.value",
                "cmp08.col.integrated",
                "cmp08.col.central",
                "cmp08.col.state_ut",
                "cmp08.col.cess",
            ]) {
                table::paint_cell_text(
                    ui,
                    r,
                    1.0,
                    &tr.t(key),
                    font.clone(),
                    t.text_3,
                    CellPlace::Right,
                );
            }
            let (lines, total) = rows(w);
            let mut reasons = Vec::new();
            for row in &lines {
                paint_line(ui, width, row, tr, &mut reasons);
            }
            paint_total(ui, width, &total, tr, &mut reasons);
            let (rest, _) = ui.allocate_exact_size(vec2(width, T_ROW_HEIGHT), Sense::hover());
            table::paint_row(ui, rest, PLAIN);
            table::paint_cell_text(
                ui,
                rest,
                1.0,
                &tr.t("cmp08.row.4_5"),
                egui::FontId::proportional(TEXT_BODY),
                t.text_2,
                CellPlace::Left(table::CELL_PAD_X),
            );
            Frame::new()
                .inner_margin(Margin::symmetric(16, 10))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
                    let count = match &w.outward {
                        Outcome::Value(r) => r.vouchers.len(),
                        Outcome::Unsupported(_) => 0,
                    };
                    for line in reasons {
                        para(ui, &line, TEXT_META, t.bad);
                    }
                    draw_covers(ui, w, tr);
                    para(
                        ui,
                        &tr.tf("cmp08.note.count", &[("count", &count.to_string())]),
                        TEXT_META,
                        t.text_3,
                    );
                });
        });
}

/// The days the figures are for, when they are not the whole quarter (a withdrawal inside it).
fn draw_covers(ui: &mut Ui, w: &Cmp08Working, tr: &Tr) {
    if w.covers == w.quarter {
        return;
    }
    let day = |d| crate::ui::format::long_date_in(d, tr);
    let days = [("from", day(w.covers.from())), ("to", day(w.covers.to()))];
    let named = days.each_ref().map(|(name, text)| (*name, text.as_str()));
    let text = tr.tf("cmp08.note.part", &named);
    para(ui, &text, TEXT_META, tokens(ui).text_3);
}

/// The texts of a row's five cells; a figure not worked out shows a dash and adds its reason.
fn cell_texts(row: &Row<'_>, tr: &Tr, reasons: &mut Vec<String>) -> [String; 5] {
    match &row.figures {
        Ok(figures) => figures.map(|f| match f {
            Ok(p) => crate::ui::format::amount(p),
            Err((column, u)) => {
                reasons.push(format!(
                    "{} \u{00b7} {}: {}",
                    tr.t(row.label),
                    tr.t(column),
                    unsupported_text(u)
                ));
                NOT_WORKED_OUT.to_owned()
            }
        }),
        Err(u) => {
            reasons.push(format!("{}: {}", tr.t(row.label), unsupported_text(u)));
            std::array::from_fn(|_| NOT_WORKED_OUT.to_owned())
        }
    }
}

/// A row: the label wrapping in its column with its source chip after it, then the figures.
#[allow(
    clippy::float_arithmetic,
    reason = "placing the label inside its padding"
)]
fn paint_line(ui: &mut Ui, width: f32, row: &Row<'_>, tr: &Tr, reasons: &mut Vec<String>) {
    let t = tokens(ui);
    let top = ui.cursor().top();
    let probe = Rect::from_min_size(
        egui::pos2(ui.cursor().left(), top),
        vec2(width, T_ROW_HEIGHT),
    );
    let [label_cell, ..] = columns(probe);
    let inner = Rect::from_min_size(
        egui::pos2(label_cell.left() + table::CELL_PAD_X, top + ROW_PAD_Y),
        vec2(label_cell.width() - 2.0 * table::CELL_PAD_X, 400.0),
    );
    let mut child = ui.new_child(UiBuilder::new().max_rect(inner));
    child.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 2.0);
        ui.add(
            egui::Label::new(RichText::new(tr.t(row.label)).size(TEXT_BODY).color(t.text)).wrap(),
        );
        if let Some(key) = row.chip {
            chip(ui, &tr.t(key), crate::ui::prov::ProvKind::Books);
        }
    });
    let height = (child.min_rect().height() + 2.0 * ROW_PAD_Y).max(T_ROW_HEIGHT);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    table::paint_row(ui, rect, PLAIN);
    let [_, figures @ ..] = columns(rect);
    let font = egui::FontId::proportional(TEXT_BODY);
    for (r, text) in figures.into_iter().zip(cell_texts(row, tr, reasons)) {
        table::paint_cell_text(ui, r, 1.0, &text, font.clone(), t.text, CellPlace::Right);
    }
}

/// The total row in bold, between the total rules.
fn paint_total(ui: &mut Ui, width: f32, row: &Row<'_>, tr: &Tr, reasons: &mut Vec<String>) {
    let t = tokens(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(width, T_TOTAL_HEIGHT), Sense::hover());
    table::paint_total_rules(ui, rect);
    let bold = bold_font(ui, TEXT_BODY);
    let [label, figures @ ..] = columns(rect);
    table::paint_cell_text(
        ui,
        label,
        0.0,
        &tr.t(row.label),
        bold.clone(),
        t.text,
        CellPlace::Left(table::CELL_PAD_X),
    );
    for (r, text) in figures.into_iter().zip(cell_texts(row, tr, reasons)) {
        table::paint_cell_text(ui, r, 0.0, &text, bold.clone(), t.text, CellPlace::Right);
    }
}

/// A small tag in the colours of `kind_of`, reading `text`.
fn chip(ui: &mut Ui, text: &str, kind_of: crate::ui::prov::ProvKind) {
    let t = tokens(ui);
    let (bg, fg) = crate::ui::prov::colors(kind_of, &t);
    Frame::new()
        .fill(bg)
        .corner_radius(RADIUS_XS)
        .inner_margin(Margin::symmetric(5, 0))
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(RichText::new(text).font(bold_font(ui, TEXT_CAP)).color(fg))
                    .wrap_mode(egui::TextWrapMode::Extend),
            );
        });
}

/// A bulleted list in secondary ink (the mock's `ul.t2`).
fn bullets(ui: &mut Ui, lines: &[String]) {
    let t = tokens(ui);
    for (i, line) in lines.iter().enumerate() {
        if i > 0 {
            ui.add_space(6.0);
        }
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(6.0);
            ui.label(RichText::new("\u{2022}").size(TEXT_BODY).color(t.text_2));
            ui.add_space(8.0);
            ui.add(
                egui::Label::new(RichText::new(line.as_str()).size(TEXT_BODY).color(t.text_2))
                    .wrap(),
            );
        });
    }
}

/// Reads the screen's keys. Nothing is read while a text field has the keyboard.
fn read_keys(ui: &Ui) -> Vec<Cmd> {
    use egui::{Key, Modifiers};
    let ctx = ui.ctx();
    if ctx.egui_wants_keyboard_input() {
        return Vec::new();
    }
    let mut out = Vec::new();
    ctx.input_mut(|i| {
        for (n, key) in [Key::Num1, Key::Num2, Key::Num3, Key::Num4]
            .into_iter()
            .enumerate()
        {
            if i.consume_key(Modifiers::NONE, key) {
                out.push(Cmd::Pick(n));
            }
        }
        let j = i.consume_key(Modifiers::NONE, Key::J);
        let down = i.consume_key(Modifiers::NONE, Key::ArrowDown);
        if j || down {
            out.push(Cmd::Next);
        }
        let k = i.consume_key(Modifiers::NONE, Key::K);
        let up = i.consume_key(Modifiers::NONE, Key::ArrowUp);
        if k || up {
            out.push(Cmd::Prev);
        }
        if i.consume_key(Modifiers::NONE, Key::Enter) {
            out.push(Cmd::Enter);
        }
        if i.consume_key(Modifiers::NONE, Key::Escape) {
            out.push(Cmd::Back);
        }
        if i.consume_key(Modifiers::CTRL, Key::E) {
            out.push(Cmd::Export);
        }
        if i.consume_key(Modifiers::ALT, Key::F2) {
            out.push(Cmd::Quarter);
        }
    });
    out
}

impl Screen for Cmp08Screen {
    fn title(&self, tr: &Tr) -> String {
        tr.lit("GST returns")
    }

    fn page_title(&self, tr: &Tr) -> String {
        tr.t("gst.title")
    }

    fn subtitle(&self, tr: &Tr) -> Option<String> {
        Some(self.subtitle_text(tr))
    }

    fn key_bar_name(&self, tr: &Tr) -> String {
        tr.t("cmp08.tab")
    }

    fn keys(&self, tr: &Tr) -> Vec<crate::screen::KeyHint> {
        use crate::screen::KeyHint;
        if self.feed == Cmp08Feed::NoCategory {
            return vec![
                KeyHint::new("1 2 3 4", tr.t("cmp08.key.category")),
                KeyHint::new("Enter", tr.t("cmp08.key.record")),
                KeyHint::new("Esc", tr.t("chrome.back")),
            ];
        }
        vec![
            KeyHint::new("Alt+F2", tr.t("cmp08.key.quarter")),
            KeyHint::new("Ctrl+E", tr.t("cmp08.export_text")),
            KeyHint::new("Esc", tr.t("chrome.back")),
        ]
    }

    fn cursor_label(&self, _ctx: &AppCtx) -> Option<String> {
        match &self.feed {
            Cmp08Feed::NoCategory => COMPOSITION_CATEGORIES
                .get(self.pick)
                .map(|c| category_label(*c)),
            Cmp08Feed::Working(_) => Some(self.tr.t("cmp08.tab")),
            Cmp08Feed::Loading | Cmp08Feed::Unsupported(_) | Cmp08Feed::Failed(_) => None,
        }
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        self.tr = ctx.tr.clone();
        self.tick(ctx.api.as_ref());
        if self.call.is_pending() || self.wanted.is_some() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        let action = self.draw(ui);
        if let (Some(gstin), Some(books)) = (self.leave_for.take(), &ctx.books) {
            match crate::shell::navigate::returns_screen_of(books, &gstin) {
                Ok(screen) => return ScreenAction::Replace(screen),
                Err(e) => self.notice = Some(e.to_string()),
            }
        }
        action
    }
}

/// The CMP-08 screen for the company's composition registrations, on the last quarter that ended
/// before `today`, showing the first of them and offering the rest. `None` when no registration is
/// composition on `today`, so the regular GST screen opens instead.
///
/// # Errors
/// [`NavError::Unsupported`] when the quarter cannot be dated. Another registration on the same PAN
/// that is not on composition (CGST Act s.10(2), proviso) is named by the statement itself
/// (`Api::cmp08`), which knows the cancellations the company file records and `books` does not.
pub fn cmp08_screen(books: &Books, today: Date) -> Result<Option<Cmp08Screen>, NavError> {
    let unsupported = |what: &str, reason: String| NavError::Unsupported {
        what: what.to_owned(),
        reason,
    };
    let company = &books.company;
    let mut on_composition = company
        .registrations
        .iter()
        .filter(|r| r.composition_on(today));
    let Some(first) = on_composition.next() else {
        return Ok(None);
    };
    let latest = last_ended_quarter(today).map_err(|reason| unsupported("CMP-08", reason))?;
    let mut screen =
        Cmp08Screen::new(first.gstin.clone(), first.state, latest).with_registrations(company);
    let regular = company.registrations.iter();
    screen.regular = regular
        .filter(|r| !r.composition_on(today))
        .map(|r| r.gstin.clone())
        .collect();
    Ok(Some(screen))
}
