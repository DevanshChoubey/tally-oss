//! Credit limits (round s110), opened from the palette: every ledger under Sundry Debtors and
//! Sundry Creditors with its credit limit and whether its overdue bills are checked, and what the
//! company does with a voucher that passes them. A blank limit is no limit; `0` gives no credit.
//!
//! The vendor sets the limit in the party ledger and has one list to set it for many
//! (<https://help.tallysolutions.com/docs/te9rel66/Advanced_Features/Advanced_Accounting_Features/Credit_Limits.htm>,
//! read 2026-12-21); this is the list. Ctrl+A saves every change on the screen: the limits as one
//! change in the books ([`ledgerly_api::Command::SetCreditTerms`]), the company's choice as a
//! company setting. The engine checks them; the screen only reads the amounts typed. What is typed
//! while a save runs stays on the screen, to be saved next.

use egui::Ui;
use ledgerly_api::{Api, CreditPolicy, CreditTermsRow, ReportKind};
use ledgerly_core::{Outcome, Paise};
use ledgerly_model::CreditTerms;

use crate::i18n::Tr;
use crate::screens::wire::{Done, Latest, unsupported_text};
use crate::shell::submit::{changed_or, save_opened};
use crate::theme::{TEXT_BODY, TEXT_META};
use crate::ui::button::{ButtonKind, button};
use crate::ui::note::{NoteKind, note};
use crate::ui::{para, para_text, tokens};
use crate::worker::ApiWorker;
use crate::{AppCtx, KeyHint, Screen, ScreenAction};

/// Height of a party's row.
const ROW_HEIGHT: f32 = 30.0;
/// Widths of the party, group and limit columns.
const PARTY_WIDTH: f32 = 280.0;
const GROUP_WIDTH: f32 = 170.0;
const LIMIT_WIDTH: f32 = 140.0;

/// A party's row while it is edited.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Row {
    stored: CreditTermsRow,
    limit: String,
    check_overdue: bool,
}

/// What the engine keeps: the company's choice and the parties' terms.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Kept {
    policy: CreditPolicy,
    rows: Vec<CreditTermsRow>,
}

/// What a save sends, with what the screen showed of it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Changes {
    /// The terms shown of the parties changed.
    opened: Vec<CreditTerms>,
    terms: Vec<CreditTerms>,
    /// The company's choice as shown and as chosen, when it is another.
    policy: Option<(CreditPolicy, CreditPolicy)>,
}

/// What a call came back with.
#[derive(Debug)]
enum Reply {
    /// The terms as they stand.
    Read(Result<Kept, String>),
    /// The save, then the terms as they stand; or why it was not saved.
    Saved(Result<Kept, String>),
}

/// The Credit limits screen.
#[derive(Debug, Default)]
pub struct CreditLimitsScreen {
    kept: Option<Kept>,
    rows: Vec<Row>,
    policy: CreditPolicy,
    filter: String,
    call: Latest<Reply>,
    asked: bool,
    save: Option<Changes>,
    /// The rows and the choice as they stood when the save running now was asked for.
    sent: Option<(Vec<Row>, CreditPolicy)>,
    notice: Option<(NoteKind, String)>,
    /// Esc was pressed with changes not saved: the question whether to drop them is open.
    leaving: bool,
    tr: Tr,
}

fn read(api: &Api) -> Result<Kept, String> {
    let rows = match api.credit_terms().map_err(|e| e.to_string())? {
        Outcome::Value(rows) => rows,
        Outcome::Unsupported(u) => return Err(unsupported_text(&u)),
    };
    let policy = api.credit_policy().map_err(|e| e.to_string())?;
    Ok(Kept { policy, rows })
}

fn save(api: &mut Api, changes: Changes) -> Result<Kept, String> {
    let tr = crate::i18n::current();
    if let Some((opened, policy)) = changes.policy {
        // It may be stored already: a save whose terms were refused leaves the changes on the
        // screen, to be saved again.
        let now = |api: &Api| {
            let now = api.credit_policy()?;
            Ok(if now == policy { opened } else { now })
        };
        save_opened(api, "credit.screen.title", &opened, now, |api| {
            api.set_credit_policy(policy)
        })?;
    }
    if !changes.terms.is_empty() {
        match api
            .set_credit_terms_from(&changes.opened, changes.terms)
            .map_err(|e| changed_or(&tr, &e))?
        {
            Outcome::Value(_) => crate::shell::submit::note_changed(),
            Outcome::Unsupported(u) => return Err(unsupported_text(&u)),
        }
    }
    read(api)
}

/// The limit typed: blank is none; anything that is not an amount is `Err`.
fn limit_of(text: &str) -> Result<Option<Paise>, String> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    crate::screens::masters::parse_rupees("limit", text)
        .map(Some)
        .map_err(|e| e.to_string())
}

impl Row {
    fn new(stored: CreditTermsRow) -> Self {
        Self {
            limit: stored.terms.limit.map_or_default(crate::ui::format::amount),
            check_overdue: stored.terms.check_overdue,
            stored,
        }
    }

    /// The terms as typed.
    fn terms(&self) -> Result<CreditTerms, String> {
        Ok(CreditTerms {
            ledger: self.stored.terms.ledger,
            limit: limit_of(&self.limit)?,
            check_overdue: self.check_overdue,
        })
    }

    fn changed(&self) -> bool {
        self.terms() != Ok(self.stored.terms)
    }
}

impl CreditLimitsScreen {
    /// The screen; it reads the terms on its first frame.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether an answer is on its way.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.call.is_pending()
    }

    /// What the screen said last.
    #[must_use]
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_ref().map(|(_, text)| text.as_str())
    }

    /// The parties listed, with the limit as it stands in the field and the check.
    #[must_use]
    pub fn listed(&self) -> Vec<(String, String, bool)> {
        self.rows
            .iter()
            .map(|r| (r.stored.party.clone(), r.limit.clone(), r.check_overdue))
            .collect()
    }

    /// Types `limit` for `party` and sets its check for overdue bills.
    pub fn set(&mut self, party: &str, limit: &str, check_overdue: bool) {
        for row in self.rows.iter_mut().filter(|r| r.stored.party == party) {
            limit.clone_into(&mut row.limit);
            row.check_overdue = check_overdue;
        }
    }

    /// Chooses what a voucher past a limit does.
    pub fn choose(&mut self, policy: CreditPolicy) {
        self.policy = policy;
    }

    /// Whether something on the screen is not saved.
    #[must_use]
    pub fn is_changed(&self) -> bool {
        self.kept.as_ref().is_some_and(|k| k.policy != self.policy)
            || self.rows.iter().any(Row::changed)
    }

    /// Ctrl+A: sends every change; an amount that cannot be read keeps them all on the screen.
    pub fn save(&mut self) {
        let Some(kept) = self.kept.as_ref() else {
            return;
        };
        if self.call.is_pending() || self.save.is_some() {
            return;
        }
        let mut opened = Vec::new();
        let mut terms = Vec::new();
        for row in self.rows.iter().filter(|r| r.changed()) {
            match row.terms() {
                Ok(t) => {
                    opened.push(row.stored.terms);
                    terms.push(t);
                }
                Err(why) => {
                    let text = self.tr.tf(
                        "credit.screen.bad_limit",
                        &[("party", &row.stored.party), ("why", &why)],
                    );
                    self.notice = Some((NoteKind::Bad, text));
                    return;
                }
            }
        }
        let policy = (kept.policy != self.policy).then_some((kept.policy, self.policy));
        if terms.is_empty() && policy.is_none() {
            self.notice = Some((NoteKind::Info, self.tr.t("credit.screen.no_change")));
            return;
        }
        self.sent = Some((self.rows.clone(), self.policy));
        self.save = Some(Changes {
            opened,
            terms,
            policy,
        });
    }

    /// Takes what was saved, and puts back what was typed or chosen after the save was asked for:
    /// it was not in the save.
    fn take_saved(&mut self, kept: Kept) {
        let typed = std::mem::take(&mut self.rows);
        let chosen = self.policy;
        self.take(kept);
        let Some((sent, sent_policy)) = self.sent.take() else {
            return;
        };
        if chosen != sent_policy {
            self.policy = chosen;
        }
        for (now, then) in typed.into_iter().zip(sent) {
            let ledger = now.stored.terms.ledger;
            let Some(row) = self
                .rows
                .iter_mut()
                .find(|r| r.stored.terms.ledger == ledger)
            else {
                continue;
            };
            if now.limit != then.limit {
                row.limit = now.limit;
            }
            if now.check_overdue != then.check_overdue {
                row.check_overdue = now.check_overdue;
            }
        }
    }

    fn take(&mut self, kept: Kept) {
        self.policy = kept.policy;
        self.rows = kept.rows.iter().cloned().map(Row::new).collect();
        self.kept = Some(kept);
    }

    fn tick(&mut self, worker: Option<&ApiWorker>) {
        match self.call.poll() {
            None => {}
            // Something was typed while the terms were read: it stays, and they are read again
            // once nothing on the screen is unsaved.
            Some(Done::Ready(Reply::Read(Ok(_)))) if self.is_changed() => self.asked = false,
            Some(Done::Ready(Reply::Read(Ok(kept)))) => self.take(kept),
            Some(Done::Ready(Reply::Saved(Ok(kept)))) => {
                self.take_saved(kept);
                self.notice = Some((NoteKind::Info, self.tr.t("credit.screen.saved")));
            }
            Some(Done::Ready(Reply::Read(Err(why)) | Reply::Saved(Err(why)))) => {
                self.notice = Some((NoteKind::Bad, why));
            }
            Some(Done::Lost) => {
                self.notice = Some((NoteKind::Bad, self.tr.t("credit.screen.lost")));
            }
        }
        let Some(worker) = worker else {
            return;
        };
        if self.call.is_pending() {
            return;
        }
        if let Some(changes) = self.save.take() {
            self.call
                .start(worker, move |api| Reply::Saved(save(api, changes)));
        } else if (!self.asked || self.call.is_stale()) && !self.is_changed() {
            // Typed changes are never written over by a new reading.
            self.asked = true;
            self.call.start(worker, |api| Reply::Read(read(api)));
        }
    }

    /// Reads the screen's keys: Ctrl+A saves, Esc goes back, asking first when something is not
    /// saved.
    fn keys_pressed(&mut self, ui: &Ui) -> ScreenAction {
        use egui::{Key, Modifiers};
        let (accept, escape) = ui.input_mut(|i| {
            (
                !self.leaving && i.consume_key(Modifiers::COMMAND, Key::A),
                i.consume_key(Modifiers::NONE, Key::Escape),
            )
        });
        if self.leaving {
            let pressed = crate::ui::ask::ask_discard(ui, &self.tr);
            let (yes, no) = ui.input_mut(|i| {
                (
                    i.consume_key(Modifiers::NONE, Key::Y),
                    i.consume_key(Modifiers::NONE, Key::N),
                )
            });
            if pressed.yes || yes {
                return ScreenAction::Pop;
            }
            self.leaving = !(pressed.no || no || escape);
            return ScreenAction::Stay;
        }
        if accept {
            self.save();
        }
        if escape {
            if !self.is_changed() {
                return ScreenAction::Pop;
            }
            self.leaving = true;
            ui.ctx().memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
        }
        ScreenAction::Stay
    }

    fn draw_policy(&mut self, ui: &mut Ui) {
        let t = tokens(ui);
        let _lead = para(ui, &self.tr.t("credit.screen.policy"), TEXT_BODY, t.text_2);
        ui.horizontal(|ui| {
            for (policy, key) in [
                (CreditPolicy::Warn, "credit.screen.warn"),
                (CreditPolicy::Refuse, "credit.screen.refuse"),
            ] {
                let kind = if self.policy == policy {
                    ButtonKind::Primary
                } else {
                    ButtonKind::Secondary
                };
                if button(ui, &self.tr.t(key), None, kind).clicked() {
                    self.policy = policy;
                }
            }
        });
        let key = match self.policy {
            CreditPolicy::Warn => "credit.screen.warn_note",
            CreditPolicy::Refuse => "credit.screen.refuse_note",
        };
        let _meta = para(ui, &self.tr.t(key), TEXT_META, t.text_3);
    }

    fn draw_rows(&mut self, ui: &mut Ui) {
        let t = tokens(ui);
        let filter_label = self.tr.t("credit.screen.filter");
        ui.horizontal(|ui| {
            ui.label(para_text(&filter_label, TEXT_META, t.text_3));
            crate::ui::a11y::text_edit(
                ui,
                &filter_label,
                crate::ui::form::line(&mut self.filter).desired_width(LIMIT_WIDTH),
            );
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            for (key, width) in [
                ("credit.screen.col.party", PARTY_WIDTH),
                ("credit.screen.col.group", GROUP_WIDTH),
                ("credit.screen.col.limit", LIMIT_WIDTH),
                ("credit.screen.col.overdue", GROUP_WIDTH),
            ] {
                let head = para_text(&self.tr.t(key), TEXT_META, t.text_3);
                cell(ui, width, |ui| ui.label(head));
            }
        });
        let wanted = self.filter.trim().to_lowercase();
        let shown: Vec<usize> = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.stored.party.to_lowercase().contains(&wanted))
            .map(|(at, _)| at)
            .collect();
        if shown.is_empty() {
            let none = self.tr.t("credit.screen.none");
            let _none = para(ui, &none, TEXT_BODY, t.text_3);
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt("credit-limits-rows")
            .auto_shrink([false, false])
            .show_rows(ui, ROW_HEIGHT, shown.len(), |ui, range| {
                for at in shown.get(range).unwrap_or_default() {
                    if let Some(row) = self.rows.get_mut(*at) {
                        draw_row(ui, row, &self.tr);
                    }
                }
            });
    }
}

/// A cell `width` wide, its content at the left.
fn cell<R>(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui) -> R) {
    ui.allocate_ui_with_layout(
        egui::vec2(width, ROW_HEIGHT),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_width(width);
            add(ui);
        },
    );
}

fn draw_row(ui: &mut Ui, row: &mut Row, tr: &Tr) {
    let t = tokens(ui);
    ui.push_id(row.stored.terms.ledger.0, |ui| {
        ui.horizontal(|ui| {
            cell(ui, PARTY_WIDTH, |ui| {
                let name = para_text(&row.stored.party, TEXT_BODY, t.text);
                ui.add(egui::Label::new(name).truncate());
            });
            cell(ui, GROUP_WIDTH, |ui| {
                let group = para_text(&row.stored.group, TEXT_META, t.text_3);
                ui.add(egui::Label::new(group).truncate());
            });
            cell(ui, LIMIT_WIDTH, |ui| {
                let label = tr.tf("credit.screen.limit_of", &[("party", &row.stored.party)]);
                crate::ui::a11y::text_edit(
                    ui,
                    &label,
                    crate::ui::form::line(&mut row.limit).desired_width(LIMIT_WIDTH - 20.0),
                );
            });
            cell(ui, GROUP_WIDTH, |ui| {
                // A check that is on stays open to be turned off, even when bills are no longer
                // kept for the ledger.
                let open = row.stored.bill_wise || row.check_overdue;
                let key = if row.stored.bill_wise {
                    "credit.screen.check"
                } else {
                    "credit.screen.no_bills"
                };
                ui.add_enabled(open, egui::Checkbox::new(&mut row.check_overdue, tr.t(key)));
            });
        });
    });
}

impl Screen for CreditLimitsScreen {
    fn title(&self, tr: &Tr) -> String {
        tr.t("credit.screen.title")
    }

    fn subtitle(&self, tr: &Tr) -> Option<String> {
        Some(tr.t("credit.screen.sub"))
    }

    fn keys(&self, tr: &Tr) -> Vec<KeyHint> {
        vec![
            KeyHint::new("Ctrl+A", tr.t("credit.screen.kb.save")),
            KeyHint::new("Tab", tr.t("credit.screen.kb.next")),
            KeyHint::new("Esc", tr.t("chrome.back")),
        ]
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        self.tr = ctx.tr.clone();
        self.tick(ctx.api.as_ref());
        if self.call.is_pending() || self.save.is_some() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        let mut action = self.keys_pressed(ui);
        let (title, sub) = (
            self.tr.t("credit.screen.title"),
            self.tr.t("credit.screen.sub"),
        );
        let (save_label, report_label) = (
            self.tr.t("credit.screen.save"),
            self.tr.t("credit.screen.report"),
        );
        let (mut save, mut report) = (false, false);
        crate::ui::page_head::page_head(ui, &title, Some(&sub), |ui| {
            save = button(ui, &save_label, Some("Ctrl+A"), ButtonKind::Primary).clicked();
            report = button(ui, &report_label, None, ButtonKind::Secondary).clicked();
        });
        if save && !self.leaving {
            self.save();
        }
        if report {
            let kind = ReportKind::Analysis(ledgerly_api::AnalysisKind::CreditLimits);
            match crate::shell::navigate::open_report(kind, ctx) {
                Ok(screen) => action = ScreenAction::Push(screen),
                Err(e) => self.notice = Some((NoteKind::Bad, e.to_string())),
            }
        }
        if let Some((kind, text)) = &self.notice {
            note(ui, *kind, text);
        }
        if self.kept.is_none() {
            if self.notice.is_none() {
                let dim = tokens(ui).text_3;
                let _wait = para(ui, &self.tr.t("credit.screen.reading"), TEXT_BODY, dim);
            }
            return action;
        }
        self.draw_policy(ui);
        ui.add_space(10.0);
        self.draw_rows(ui);
        action
    }
}
