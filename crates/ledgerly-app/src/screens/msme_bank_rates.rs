//! MSME bank rates (round s111), opened from the palette and from the MSME suppliers screen: the
//! bank rate notified by the Reserve Bank, with the day each rate applies from. The MSME Interest on
//! Late Payment report takes three times of it (MSMED Act, 2006 s.16) and refuses a month that has
//! none. No rate comes with the app: the user copies it from the Reserve Bank's notification.
//!
//! One rate a line: the day it applies from, a comma, and the rate in percent a year. Ctrl+A saves
//! them all; what is typed while a save runs stays on the screen.

use egui::{Key, Modifiers, Ui};
use ledgerly_api::Api;
use ledgerly_core::{Decimal, FinancialYear, Outcome};
use ledgerly_model::{BankRate, BankRates};

use crate::i18n::{Tr, t, tf};
use crate::screens::voucher_entry::{format_entry_date, parse_entry_date};
use crate::screens::wire::{Done, Latest};
use crate::shell::submit::save_opened;
use crate::theme::{TEXT_BODY, TEXT_META};
use crate::ui::button::{ButtonKind, button};
use crate::ui::note::{NoteKind, note};
use crate::ui::{a11y, para, tokens};
use crate::{AppCtx, KeyHint, Screen, ScreenAction};

/// The rates as stored, and the company's first financial year, which dates are read with.
#[derive(Debug, Clone)]
struct Kept {
    rates: BankRates,
    fy: FinancialYear,
}

#[derive(Debug)]
enum Reply {
    Read(Result<Kept, String>),
    /// A save of the text it holds.
    Saved(String, Result<Kept, String>),
}

/// The MSME bank rates screen.
#[derive(Debug, Default)]
pub struct MsmeBankRatesScreen {
    kept: Option<Kept>,
    text: String,
    /// The rates to save and the text they were read from.
    save: Option<(BankRates, String)>,
    call: Latest<Reply>,
    asked: bool,
    /// The field is to have the keyboard when it is next drawn.
    focus: bool,
    notice: Option<(NoteKind, String)>,
    /// Esc was pressed with changes not saved.
    leaving: bool,
}

fn read(api: &Api) -> Result<Kept, String> {
    let books = match api.books().map_err(|e| e.to_string())? {
        Outcome::Value(books) => books,
        Outcome::Unsupported(u) => return Err(u.reason),
    };
    Ok(Kept {
        rates: api.msme_bank_rates().map_err(|e| e.to_string())?,
        fy: FinancialYear::containing(books.company.fy_start).map_err(|e| e.to_string())?,
    })
}

/// The rates as the field shows them, one a line.
fn text_of(rates: &BankRates) -> String {
    rates
        .rates()
        .iter()
        .map(|r| format!("{}, {}", format_entry_date(r.from), r.percent))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The rates `text` gives, a line for each; a blank line is left out.
///
/// # Errors
/// The words to show, naming the line.
pub fn rates_of(text: &str, fy: FinancialYear) -> Result<BankRates, String> {
    let mut rates = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let bad = || tf("msme.rates.err.line", &[("line", line)]);
        let (from, percent) = line.split_once(',').ok_or_else(bad)?;
        // The rates run over many years, so a day and month alone would be put in the first one.
        if from.trim().split(['-', '/']).count() != 3 {
            return Err(bad());
        }
        let from = parse_entry_date(from.trim(), fy).map_err(|_| bad())?;
        let percent = percent.trim().trim_end_matches('%').trim_end();
        let percent: Decimal = percent.parse().map_err(|_| bad())?;
        rates.push(BankRate { from, percent });
    }
    BankRates::new(rates)
}

impl MsmeBankRatesScreen {
    /// The screen; it reads the rates on its first frame.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether an answer is on its way.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.call.is_pending() || self.save.is_some()
    }

    /// Whether the rates were read.
    #[must_use]
    pub fn is_read(&self) -> bool {
        self.kept.is_some()
    }

    /// What the screen said last.
    #[must_use]
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_ref().map(|(_, text)| text.as_str())
    }

    /// The text in the field.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Types `text` in place of what the field holds.
    pub fn set_text(&mut self, text: &str) {
        text.clone_into(&mut self.text);
    }

    /// Whether something typed is not saved.
    #[must_use]
    pub fn is_changed(&self) -> bool {
        self.kept
            .as_ref()
            .is_some_and(|k| text_of(&k.rates) != self.text)
    }

    /// Ctrl+A: sends the rates typed; a line that cannot be read keeps them on the screen.
    pub fn save(&mut self) {
        let Some(kept) = self.kept.as_ref() else {
            return;
        };
        if self.is_busy() {
            return;
        }
        match rates_of(&self.text, kept.fy) {
            Ok(rates) => self.save = Some((rates, self.text.clone())),
            Err(why) => {
                self.notice = Some((NoteKind::Bad, tf("currencies.not_saved", &[("why", &why)])));
            }
        }
    }

    fn take(&mut self, kept: Kept) {
        // The screen has opened: the field is there from now on, and has the keyboard.
        self.focus |= self.kept.is_none();
        self.text = text_of(&kept.rates);
        self.kept = Some(kept);
    }

    fn tick(&mut self, ctx: &AppCtx) {
        match self.call.poll() {
            None => {}
            // Something was typed while the rates were read: it stays.
            Some(Done::Ready(Reply::Read(Ok(_)))) if self.is_changed() => {}
            Some(Done::Ready(Reply::Read(Ok(kept)))) => self.take(kept),
            Some(Done::Ready(Reply::Saved(sent, Ok(kept)))) => {
                if self.text == sent {
                    self.take(kept);
                } else {
                    self.kept = Some(kept);
                }
                self.notice = Some((NoteKind::Ok, t("msme.rates.saved")));
            }
            Some(Done::Ready(Reply::Read(Err(why)))) => {
                self.notice = Some((NoteKind::Bad, tf("msme.failed", &[("why", &why)])));
            }
            Some(Done::Ready(Reply::Saved(_, Err(why)))) => {
                self.notice = Some((NoteKind::Bad, tf("currencies.not_saved", &[("why", &why)])));
            }
            Some(Done::Lost) => {
                self.notice = Some((NoteKind::Bad, t("currencies.worker_stopped")));
            }
        }
        let Some(worker) = ctx.api.as_ref() else {
            return;
        };
        if self.call.is_pending() {
            return;
        }
        if let (Some((rates, sent)), Some(kept)) = (self.save.take(), self.kept.as_ref()) {
            let opened = kept.rates.clone();
            self.call.save(worker, move |api| {
                let now = |api: &Api| api.msme_bank_rates();
                let done = save_opened(api, "msme.rates.title", &opened, now, |api| {
                    api.set_msme_bank_rates(&rates)
                });
                Reply::Saved(sent, done.and_then(|()| read(api)))
            });
        } else if (!self.asked || self.call.is_stale()) && !self.is_changed() {
            self.asked = true;
            self.call.start(worker, |api| Reply::Read(read(api)));
        }
    }

    /// Ctrl+A saves; Esc goes back, asking first when something is not saved.
    fn keys_pressed(&mut self, ui: &Ui, tr: &Tr) -> ScreenAction {
        let (accept, escape) = ui.input_mut(|i| {
            (
                !self.leaving && i.consume_key(Modifiers::COMMAND, Key::A),
                i.consume_key(Modifiers::NONE, Key::Escape),
            )
        });
        if self.leaving {
            let pressed = crate::ui::ask::ask_discard(ui, tr);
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
}

impl Screen for MsmeBankRatesScreen {
    fn title(&self, tr: &Tr) -> String {
        tr.t("msme.rates.title")
    }

    fn subtitle(&self, tr: &Tr) -> Option<String> {
        Some(tr.t("msme.rates.sub"))
    }

    fn keys(&self, tr: &Tr) -> Vec<KeyHint> {
        vec![
            KeyHint::new("Ctrl+A", tr.t("currencies.kb.save")),
            KeyHint::new("Esc", tr.t("chrome.back")),
        ]
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        self.tick(ctx);
        if self.is_busy() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        let action = self.keys_pressed(ui, &ctx.tr);
        let mut save = false;
        crate::ui::page_head::page_head(
            ui,
            &t("msme.rates.title"),
            Some(&t("msme.rates.sub")),
            |ui| {
                let label = t("currencies.btn.save");
                save = button(ui, &label, Some("Ctrl+A"), ButtonKind::Primary).clicked();
            },
        );
        if save && !self.leaving {
            self.save();
        }
        if let Some((kind, text)) = &self.notice {
            note(ui, *kind, text);
        }
        if self.kept.is_none() {
            return action;
        }
        let dim = tokens(ui).text_3;
        let _hint = para(ui, &t("msme.rates.hint"), TEXT_META, dim);
        ui.add_space(6.0);
        let label = t("msme.rates.field");
        let field = egui::TextEdit::multiline(&mut self.text)
            .font(egui::FontId::proportional(TEXT_BODY))
            .desired_rows(8)
            .desired_width(ui.available_width().min(420.0));
        let response = ui.add(field);
        if std::mem::take(&mut self.focus) {
            response.request_focus();
        }
        a11y::name(
            ui,
            &response,
            egui::accesskit::Role::MultilineTextInput,
            &label,
        );
        action
    }
}
