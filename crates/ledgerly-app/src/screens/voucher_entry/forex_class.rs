//! A journal of a class for forex gain/loss adjustments (round s26; mock states
//! `journal.forex-class-pick` and `journal.forex-class`).
//!
//! The help's "Account for Forex Gain or Loss"
//! (<https://help.tallysolutions.com/account-for-forex-gain-or-loss/>, read 2026-11-30): in a
//! journal, select the forex voucher class and the ledgers with a forex gain or loss are shown;
//! select the ledgers and save. The Voucher Class for Journals page
//! (<https://help.tallysolutions.com/docs/te9rel54/Creating_Masters/Accounts_Info/Voucher_Class_for_Journals.htm>,
//! read the same day) adds that only ledgers with a gain or loss as of the voucher date appear and
//! that the amounts are calculated automatically.
//!
//! So when the journal's voucher type has a forex class, the screen first asks for the class (Not
//! Applicable enters an ordinary journal). In the class, the ledgers and their amounts are the
//! engine's ([`ledgerly_api::Api::forex_adjustment_draft`]); Space selects a ledger, and the
//! journal saving posts is the engine's draft for the selected ledgers
//! ([`ledgerly_api::Api::forex_class_draft`]), shown before it is saved. No amount is typed.

use std::collections::BTreeSet;

use egui::{Key, Modifiers, Ui};
use ledgerly_core::{Date, DrCr, LedgerId, Outcome, SignedAmount, VoucherTypeId};
use ledgerly_model::{Masters, Voucher};

use super::display::format_amount;
use super::state::{Notice, VoucherEntryScreen};
use crate::i18n::Tr;
use crate::keymap::Action;
use crate::screens::voucher_sheet as sheet;
use crate::screens::wire::{Done, Latest, unsupported_text};
use crate::theme::TEXT_BODY;
use crate::ui::button::{ButtonKind, button_icon};
use crate::ui::icon::Icon;
use crate::ui::mock_table::{self, Width};
use crate::ui::note::{NoteKind, note};
use crate::ui::page_head::page_head_numbered;
use crate::ui::prov::ProvKind;
use crate::ui::{para_text, tokens};
use crate::worker::ApiWorker;
use crate::{Screen, ScreenAction};

/// The class card as [`VoucherEntryScreen::forex_class_shown`] reports it: the chosen class's
/// name, and each listed ledger's name, the engine's amount and whether it is selected.
pub type ClassShown = (Option<String>, Vec<(String, SignedAmount, bool)>);

/// One ledger with a forex gain or loss, as the engine drafts its line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Row {
    ledger: LedgerId,
    name: String,
    bills: Vec<String>,
    amount: SignedAmount,
}

/// The engine's answer for the listing or for the selection.
#[derive(Debug, Clone, PartialEq)]
enum Answer<T> {
    /// What the engine drafted.
    Drafted(T),
    /// Nothing has a forex gain or loss on the date (or nothing selected has).
    Nothing,
    /// The engine cannot draft it; the words say why.
    Refused(String),
}

/// Where the class card stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// The type's classes are not known yet.
    Unread,
    /// The type has no forex class, or Not Applicable was chosen: the ordinary journal.
    Off,
    /// The class is being chosen; the cursor is on Not Applicable (0) or a class (1..).
    Pick(usize),
    /// Entering in the class at this index of the forex classes.
    Class(usize),
}

/// The forex class card of the journal.
pub(super) struct ForexClass {
    stage: Stage,
    /// The type's forex classes: name and forex gain/loss ledger.
    classes: Vec<(String, LedgerId)>,
    list_call: Latest<Answer<Vec<Row>>>,
    list_asked: Option<(Date, LedgerId)>,
    list: Option<Answer<Vec<Row>>>,
    cursor: usize,
    selected: BTreeSet<LedgerId>,
    draft_call: Latest<Answer<Voucher>>,
    draft_asked: Option<(Date, LedgerId, BTreeSet<LedgerId>)>,
    draft: Option<Answer<Voucher>>,
}

impl Default for ForexClass {
    fn default() -> Self {
        Self {
            stage: Stage::Unread,
            classes: Vec::new(),
            list_call: Latest::default(),
            list_asked: None,
            list: None,
            cursor: 0,
            selected: BTreeSet::new(),
            draft_call: Latest::default(),
            draft_asked: None,
            draft: None,
        }
    }
}

fn listing(api: &ledgerly_api::Api, date: Date, forex: LedgerId) -> Answer<Vec<Row>> {
    let draft = match api.forex_adjustment_draft(date, forex) {
        Ok(Outcome::Value(Some(v))) => v,
        Ok(Outcome::Value(None)) => return Answer::Nothing,
        Ok(Outcome::Unsupported(u)) => return Answer::Refused(unsupported_text(&u)),
        Err(e) => return Answer::Refused(e.to_string()),
    };
    let books = match api.books() {
        Ok(Outcome::Value(b)) => b,
        Ok(Outcome::Unsupported(u)) => return Answer::Refused(unsupported_text(&u)),
        Err(e) => return Answer::Refused(e.to_string()),
    };
    Answer::Drafted(
        draft
            .ledger_lines
            .iter()
            .filter(|l| l.ledger != forex)
            .map(|l| Row {
                ledger: l.ledger,
                name: books
                    .masters
                    .ledgers
                    .get(&l.ledger)
                    .map_or_else(|| l.ledger.0.to_string(), |x| x.name.clone()),
                bills: l.bills.iter().map(|b| b.name.clone()).collect(),
                amount: l.amount,
            })
            .collect(),
    )
}

fn drafted(
    api: &ledgerly_api::Api,
    voucher_type: VoucherTypeId,
    date: Date,
    forex: LedgerId,
    only: &BTreeSet<LedgerId>,
) -> Answer<Voucher> {
    match api.forex_class_draft(voucher_type, date, forex, only) {
        Ok(Outcome::Value(Some(v))) => Answer::Drafted(v),
        Ok(Outcome::Value(None)) => Answer::Nothing,
        Ok(Outcome::Unsupported(u)) => Answer::Refused(unsupported_text(&u)),
        Err(e) => Answer::Refused(e.to_string()),
    }
}

impl ForexClass {
    /// Whether the card takes the screen (choosing the class or entering in it).
    pub(super) fn is_open(&self) -> bool {
        matches!(self.stage, Stage::Pick(_) | Stage::Class(_))
    }

    /// Reads the type's forex classes once the books are there: with one, the class is asked
    /// for first.
    fn read(&mut self, masters: &Masters, voucher_type: VoucherTypeId) {
        if self.stage != Stage::Unread {
            return;
        }
        self.classes = masters
            .voucher_classes
            .get(&voucher_type)
            .map_or_else(Vec::new, |c| {
                c.classes
                    .iter()
                    .filter_map(|x| x.forex_gain_loss.map(|l| (x.name.clone(), l)))
                    .collect()
            });
        self.stage = if self.classes.is_empty() {
            Stage::Off
        } else {
            Stage::Pick(1)
        };
    }

    fn forex_ledger(&self) -> Option<(&str, LedgerId)> {
        let Stage::Class(i) = self.stage else {
            return None;
        };
        self.classes.get(i).map(|(n, l)| (n.as_str(), *l))
    }

    /// The key bar while the card takes the screen.
    pub(super) fn key_hints(&self, tr: &Tr) -> Option<Vec<crate::screen::KeyHint>> {
        use crate::screen::KeyHint;
        match self.stage {
            Stage::Pick(_) => Some(vec![
                KeyHint::new("J / K", tr.t("voucher.forex_class.kb.move")),
                KeyHint::new("Enter", tr.t("voucher.forex_class.kb.choose")),
                KeyHint::new("Esc", tr.t("voucher.forex_class.kb.back")),
            ]),
            Stage::Class(_) => Some(vec![
                KeyHint::new("J / K", tr.t("voucher.forex_class.kb.move")),
                KeyHint::new("Space", tr.t("voucher.forex_class.kb.select")),
                KeyHint::new("Ctrl+A", tr.t("voucher.save")),
                KeyHint::new("Esc", tr.t("voucher.forex_class.kb.to_class")),
            ]),
            Stage::Unread | Stage::Off => None,
        }
    }

    /// The journal was saved: the listing is asked for again and the selection cleared.
    pub(super) fn saved(&mut self) {
        self.list_asked = None;
        self.list = None;
        self.selected.clear();
        self.cursor = 0;
        self.draft_asked = None;
        self.draft = None;
    }

    /// The books changed: the journal is drafted again from what is selected.
    pub(super) fn books_changed(&mut self) {
        self.draft_call = Latest::default();
        self.draft_asked = None;
        self.draft = None;
    }

    /// Asks the engine for the listing as of `date` and the draft of the selection whenever they
    /// changed. `true` while a call is out.
    fn drive(
        &mut self,
        worker: &ApiWorker,
        voucher_type: VoucherTypeId,
        date: Option<Date>,
    ) -> bool {
        if let Some(done) = self.list_call.poll() {
            self.list = Some(match done {
                Done::Ready(a) => a,
                Done::Lost => Answer::Refused(lost()),
            });
            self.cursor = 0;
        }
        if let Some(done) = self.draft_call.poll() {
            self.draft = Some(match done {
                Done::Ready(a) => a,
                Done::Lost => Answer::Refused(lost()),
            });
        }
        if let (Some(date), Some((_, forex))) = (date, self.forex_ledger()) {
            if self.list_asked != Some((date, forex)) && !self.list_call.is_pending() {
                self.list_asked = Some((date, forex));
                self.list = None;
                self.selected.clear();
                self.list_call
                    .start(worker, move |api| listing(api, date, forex));
            }
            let want = (date, forex, self.selected.clone());
            if !self.selected.is_empty()
                && self.draft_asked.as_ref() != Some(&want)
                && !self.draft_call.is_pending()
            {
                let only = self.selected.clone();
                self.draft_asked = Some(want);
                self.draft = None;
                self.draft_call.start(worker, move |api| {
                    drafted(api, voucher_type, date, forex, &only)
                });
            }
        }
        self.list_call.is_pending() || self.draft_call.is_pending()
    }

    fn rows(&self) -> &[Row] {
        match &self.list {
            Some(Answer::Drafted(rows)) => rows,
            Some(Answer::Nothing | Answer::Refused(_)) | None => &[],
        }
    }

    /// The draft of the selection as it stands now, once the engine has answered for it.
    fn current_draft(&self) -> Option<&Answer<Voucher>> {
        let (_, forex) = self.forex_ledger()?;
        let asked = self.draft_asked.as_ref()?;
        (!self.selected.is_empty()
            && asked.1 == forex
            && asked.2 == self.selected
            && !self.draft_call.is_pending())
        .then_some(self.draft.as_ref())
        .flatten()
    }
}

fn lost() -> String {
    "the engine stopped before it answered".to_owned()
}

fn side(amount: SignedAmount) -> &'static str {
    match amount.side {
        DrCr::Dr => "Dr",
        DrCr::Cr => "Cr",
    }
}

impl VoucherEntryScreen {
    /// The forex class card as it stands: the chosen class's name (`None` while the class is
    /// being chosen or when the card is off) and each listed ledger with the engine's amount and
    /// whether it is selected. `None` when the card does not take the screen.
    #[must_use]
    pub fn forex_class_shown(&self) -> Option<ClassShown> {
        let card = &self.forex_class;
        if !card.is_open() {
            return None;
        }
        let rows = card
            .rows()
            .iter()
            .map(|r| (r.name.clone(), r.amount, card.selected.contains(&r.ledger)))
            .collect();
        Some((card.forex_ledger().map(|(n, _)| n.to_owned()), rows))
    }

    /// Draws the class card while it takes the screen; `None` when the ordinary journal is drawn.
    pub(super) fn forex_class_ui(
        &mut self,
        ui: &mut Ui,
        ctx: &crate::AppCtx,
    ) -> Option<ScreenAction> {
        let books = ctx.books.as_ref()?;
        self.forex_class.read(&books.masters, self.draft.type_id);
        if !self.forex_class.is_open() {
            return None;
        }
        let date = super::parse_entry_date(&self.draft.date_text, self.fy).ok();
        if let Some(worker) = ctx.api.as_ref()
            && self.forex_class.drive(worker, self.draft.type_id, date)
        {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        let action = if self.posting.is_some() {
            ScreenAction::Stay
        } else {
            self.forex_class_keys(ui)
        };
        self.draw_forex_class(ui, &books.masters, date);
        Some(action)
    }

    fn forex_class_keys(&mut self, ui: &Ui) -> ScreenAction {
        let save = ui
            .ctx()
            .input_mut(|i| self.keymap.consume_action(i, Action::Save));
        let (down, up, enter, space, escape) = ui.ctx().input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::J)
                    || i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::K)
                    || i.consume_key(Modifiers::NONE, Key::ArrowUp),
                i.consume_key(Modifiers::NONE, Key::Enter),
                i.consume_key(Modifiers::NONE, Key::Space),
                i.consume_key(Modifiers::NONE, Key::Escape),
            )
        });
        let card = &mut self.forex_class;
        match card.stage {
            Stage::Pick(at) => {
                let last = card.classes.len();
                if down {
                    card.stage = Stage::Pick((at + 1).min(last));
                }
                if up {
                    card.stage = Stage::Pick(at.saturating_sub(1));
                }
                if enter {
                    card.stage = match at.checked_sub(1) {
                        None => Stage::Off,
                        Some(i) => Stage::Class(i),
                    };
                    card.saved();
                }
                if escape {
                    return ScreenAction::Pop;
                }
            }
            Stage::Class(i) => {
                let count = card.rows().len();
                if down && count > 0 {
                    card.cursor = (card.cursor + 1).min(count - 1);
                }
                if up {
                    card.cursor = card.cursor.saturating_sub(1);
                }
                if space && let Some(row) = card.rows().get(card.cursor) {
                    let ledger = row.ledger;
                    if !card.selected.remove(&ledger) {
                        card.selected.insert(ledger);
                    }
                }
                if escape {
                    card.stage = Stage::Pick(i + 1);
                }
                if save {
                    self.save_forex_class();
                }
            }
            Stage::Unread | Stage::Off => {}
        }
        ScreenAction::Stay
    }

    /// Ctrl+A in the class: posts the engine's draft of the selected ledgers.
    fn save_forex_class(&mut self) {
        let tr = self.tr.clone();
        match self.forex_class.current_draft() {
            Some(Answer::Drafted(v)) => {
                self.outbox = Some(v.clone());
                self.notice = Some(Notice::Info(tr.t("voucher.checked")));
            }
            Some(Answer::Refused(why)) => self.notice = Some(Notice::Error(why.clone())),
            Some(Answer::Nothing) | None => {
                let key = if self.forex_class.selected.is_empty() {
                    "voucher.forex_class.select_first"
                } else {
                    "voucher.forex_class.working"
                };
                self.notice = Some(Notice::Error(tr.t(key)));
            }
        }
    }

    fn draw_forex_class(&mut self, ui: &mut Ui, masters: &Masters, date: Option<Date>) {
        let tr = self.tr.clone();
        let title = self.page_title(&tr);
        let number = self.extras.number.clone();
        let subtitle = self.subtitle(&tr);
        let save_key = self.keymap.shortcut_label(Action::Save);
        let mut save_clicked = false;
        let in_class = matches!(self.forex_class.stage, Stage::Class(_));
        page_head_numbered(ui, &title, number.as_deref(), subtitle.as_deref(), |ui| {
            if in_class {
                save_clicked = button_icon(
                    ui,
                    Some(Icon::Save),
                    &crate::i18n::lit("Save"),
                    save_key.as_deref(),
                    ButtonKind::Primary,
                )
                .clicked();
            }
        });
        sheet::sheet(ui, |ui| {
            self.draw_class_head(ui, &tr, date);
            match self.forex_class.stage {
                Stage::Pick(at) => self.draw_class_pick(ui, &tr, at),
                Stage::Class(_) => self.draw_class_rows(ui, &tr, masters, date),
                Stage::Unread | Stage::Off => {}
            }
        });
        if save_clicked {
            self.save_forex_class();
        }
    }

    fn draw_class_head(&self, ui: &mut Ui, tr: &Tr, date: Option<Date>) {
        let class = match self.forex_class.forex_ledger() {
            Some((name, _)) => name.to_owned(),
            None => tr.t("voucher.forex_class.choose"),
        };
        sheet::head(ui, |ui, total| {
            sheet::head_row(ui, |ui| {
                let t = tokens(ui);
                let _date = sheet::fld(
                    ui,
                    total,
                    1,
                    |ui| sheet::caption(ui, "Date", Some("F2")),
                    |ui| {
                        sheet::read_only(ui, |ui| {
                            let text = date.map_or_else(
                                || self.draft.date_text.clone(),
                                crate::ui::format::date,
                            );
                            ui.label(para_text(&text, TEXT_BODY, t.text));
                        });
                    },
                );
                let _class = sheet::fld(
                    ui,
                    total,
                    1,
                    |ui| sheet::caption(ui, &tr.t("voucher.forex_class.class"), None),
                    |ui| {
                        sheet::read_only(ui, |ui| {
                            ui.label(para_text(&class, TEXT_BODY, t.text));
                        });
                    },
                );
            });
        });
    }

    fn draw_class_pick(&self, ui: &mut Ui, tr: &Tr, at: usize) {
        let pad = ui.spacing().item_spacing.y;
        ui.add_space(pad);
        let not_applicable = tr.t("voucher.forex_class.not_applicable");
        let mut names = vec![not_applicable.as_str()];
        names.extend(self.forex_class.classes.iter().map(|(n, _)| n.as_str()));
        let head = [tr.t("voucher.forex_class.class")];
        let head: Vec<&str> = head.iter().map(String::as_str).collect();
        let rows = names.iter().map(|n| vec![mock_table::text(n)]).collect();
        let _shown = mock_table::table_rows(ui, &[Width::Rest], Some(&head), rows, Some(at));
        sheet::foot(ui, |left, _right| {
            sheet::hint(left, &tr.t("voucher.forex_class.pick_hint"));
            self.draw_notice(left);
        });
    }

    fn draw_class_rows(&self, ui: &mut Ui, tr: &Tr, masters: &Masters, date: Option<Date>) {
        let card = &self.forex_class;
        let forex_name = card
            .forex_ledger()
            .and_then(|(_, l)| masters.ledgers.get(&l))
            .map_or_else(String::new, |l| l.name.clone());
        let day = date.map_or_else(String::new, crate::ui::format::date);
        let t = tokens(ui);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            ui.add(
                egui::Label::new(para_text(
                    &tr.tf(
                        "voucher.forex_class.listed",
                        &[("date", &day), ("ledger", &forex_name)],
                    ),
                    crate::theme::TEXT_META,
                    t.text_2,
                ))
                .wrap(),
            );
        });
        ui.add_space(4.0);
        match &card.list {
            None => {
                sheet::hint(ui, &tr.t("voucher.forex_class.working"));
            }
            Some(Answer::Nothing) => {
                note(
                    ui,
                    NoteKind::Info,
                    &tr.tf("voucher.forex_class.nothing", &[("date", &day)]),
                );
            }
            Some(Answer::Refused(why)) => {
                note(ui, NoteKind::Warn, why);
            }
            Some(Answer::Drafted(rows)) => class_table(ui, tr, card, rows),
        }
        self.draw_class_foot(ui, tr, masters);
    }

    fn draw_class_foot(&self, ui: &mut Ui, tr: &Tr, masters: &Masters) {
        let draft = match self.forex_class.current_draft() {
            Some(Answer::Drafted(v)) => Some(v),
            Some(Answer::Nothing | Answer::Refused(_)) | None => None,
        };
        let totals =
            draft.and_then(|v| ledgerly_model::validate::LineTotals::of(&v.ledger_lines).ok());
        let posts = draft.map(|v| {
            let lines: Vec<String> = v
                .ledger_lines
                .iter()
                .map(|l| {
                    let name = masters
                        .ledgers
                        .get(&l.ledger)
                        .map_or_else(|| l.ledger.0.to_string(), |x| x.name.clone());
                    format!(
                        "{name} {} {}",
                        side(l.amount),
                        format_amount(l.amount.amount)
                    )
                })
                .collect();
            tr.tf(
                "voucher.forex_class.posts",
                &[("lines", &lines.join(&tr.t("voucher.tds.and")))],
            )
        });
        let narration = draft.map(|v| v.narration.clone());
        sheet::foot(ui, |left, right| {
            let _narration = sheet::fld(
                left,
                left.available_width(),
                4,
                |ui| sheet::caption(ui, "Narration", None),
                |ui| {
                    let t = tokens(ui);
                    sheet::read_only(ui, |ui| {
                        ui.label(para_text(
                            narration.as_deref().unwrap_or_default(),
                            TEXT_BODY,
                            t.text,
                        ));
                    });
                },
            );
            if let Some(text) = &posts {
                sheet::hint(left, text);
            } else if self.forex_class.selected.is_empty() {
                sheet::hint(left, &tr.t("voucher.forex_class.select_first"));
            }
            self.draw_notice(left);
            if let Some(totals) = totals
                && let Ok(difference) = totals.difference()
            {
                let value =
                    format_amount(difference.map_or(ledgerly_core::Paise::ZERO, |d| d.amount));
                sheet::taxbox(
                    right,
                    &[
                        ("Debit total".to_owned(), format_amount(totals.debit)),
                        ("Credit total".to_owned(), format_amount(totals.credit)),
                    ],
                    Some(&sheet::Total {
                        label: "Difference",
                        value: &value,
                        tag: Some(ProvKind::Engine),
                        bad: difference.is_some(),
                    }),
                );
            }
        });
    }
}

/// The ledgers with a gain or loss, each with its box, the engine's bills and amount.
fn class_table(ui: &mut Ui, tr: &Tr, card: &ForexClass, rows: &[Row]) {
    let head_cells = [
        String::new(),
        tr.t("voucher.forex_class.ledger"),
        tr.t("voucher.forex_class.bills"),
        tr.lit("Dr / Cr"),
        tr.t("voucher.forex_class.amount"),
    ];
    let head: Vec<&str> = head_cells.iter().map(String::as_str).collect();
    let body = rows
        .iter()
        .map(|r| {
            let on = card.selected.contains(&r.ledger);
            let name = tr.tf("voucher.forex_class.select", &[("ledger", &r.name)]);
            let check: mock_table::Cell<'_> = Box::new(move |ui: &mut Ui| {
                let mut shown = on;
                let response = ui.add(egui::Checkbox::without_text(&mut shown));
                crate::ui::a11y::name_selected(
                    ui,
                    &response,
                    egui::accesskit::Role::CheckBox,
                    on,
                    &name,
                );
            });
            let amount = format_amount(r.amount.amount);
            let figure: mock_table::Cell<'_> = Box::new(move |ui: &mut Ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    let t = tokens(ui);
                    ui.label(para_text(&amount, TEXT_BODY, t.text));
                });
            });
            vec![
                check,
                mock_table::text_owned(r.name.clone()),
                mock_table::muted_owned(r.bills.join(", ")),
                mock_table::muted(side(r.amount)),
                figure,
            ]
        })
        .collect();
    let widths = [
        Width::Fixed(40.0),
        Width::Rest,
        Width::Fixed(220.0),
        Width::Fixed(70.0),
        Width::Fixed(170.0),
    ];
    let _shown = mock_table::table_rows(ui, &widths, Some(&head), body, Some(card.cursor));
}
