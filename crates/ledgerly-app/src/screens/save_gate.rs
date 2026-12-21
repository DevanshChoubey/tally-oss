//! Whether a voucher's Save button can be pressed (UX review F-10): the engine decides.
//!
//! A draft that is not a whole voucher yet (no account, no amount) keeps Save shut with the
//! draft's own reason. A whole draft is put to [`Api::save_check`] on the worker, the path a save
//! itself runs, and Save opens when the engine would take it. Ctrl+A is never shut: it says why a
//! voucher cannot be saved.

use egui::Ui;
use ledgerly_api::{Api, SaveVerdict};
use ledgerly_core::Outcome;
use ledgerly_model::Voucher;

use crate::screens::wire::unsupported_text;
use crate::shell::stand::Stand;
use crate::ui::button::{ButtonKind, button_icon};
use crate::ui::icon::Icon;
use crate::worker::{ApiWorker, Poll, Ticket};

/// The Save button's state: open, or shut and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Gate {
    /// The engine would take the voucher.
    Open,
    /// It would not, or the draft is not a voucher yet. Empty while the first answer is awaited.
    Shut(String),
}

impl Default for Gate {
    /// Shut until the first answer.
    fn default() -> Self {
        Self::Shut(String::new())
    }
}

impl Gate {
    /// Whether Save can be pressed.
    pub(crate) fn is_open(&self) -> bool {
        match self {
            Self::Open => true,
            Self::Shut(_) => false,
        }
    }

    /// Why it cannot, when it cannot (empty before the first answer).
    pub(crate) fn blocked(&self) -> Option<&str> {
        match self {
            Self::Open => None,
            Self::Shut(why) => Some(why),
        }
    }

    /// Why it cannot, for the button's tooltip.
    pub(crate) fn reason(&self) -> Option<&str> {
        self.blocked().filter(|why| !why.is_empty())
    }
}

/// The Save button of a voucher's page head, shut with its reason as a tooltip while `gate` is.
/// Returns whether it was pressed.
pub(crate) fn save_button(ui: &mut Ui, gate: &Gate, key: Option<&str>) -> bool {
    let button = ui
        .add_enabled_ui(gate.is_open(), |ui| {
            button_icon(
                ui,
                Some(Icon::Save),
                &crate::i18n::lit("Save"),
                key,
                ButtonKind::Primary,
            )
        })
        .inner;
    match gate.reason() {
        Some(why) => button.on_disabled_hover_text(why).clicked(),
        None => button.clicked(),
    }
}

/// The engine's answer about one draft, and the question in flight.
#[derive(Default)]
pub(crate) struct SaveGate {
    /// What the last answer was about, and the change count it was given at.
    held: Option<(Voucher, u64)>,
    shown: Gate,
    ticket: Option<(Voucher, u64, Ticket<Gate>)>,
    /// The books the voucher was begun on.
    stand: Stand,
}

impl SaveGate {
    /// The books the voucher on the screen was begun on, which its save goes out with.
    pub(crate) fn stand(&self) -> &Stand {
        &self.stand
    }

    /// The Save button's state as last worked out.
    pub(crate) fn shown(&self) -> &Gate {
        &self.shown
    }

    /// Takes a finished answer and asks about `draft` when the held answer is for another voucher
    /// or other books. With no worker (a screen outside the shell) a whole draft opens Save. While
    /// an answer is awaited the last state stays, so Save does not flicker with every key. Returns
    /// whether a question is in flight.
    pub(crate) fn drive(
        &mut self,
        worker: Option<&ApiWorker>,
        draft: Result<Voucher, String>,
    ) -> bool {
        self.drive_by(worker, draft, check)
    }

    /// As [`Self::drive`] for the inputs of a manufacturing journal in alteration, which Ctrl+A
    /// has the engine work out before it saves (round s34): the engine's working is what is
    /// asked about, as the save will post it (round s53).
    pub(crate) fn drive_manufactured(
        &mut self,
        worker: Option<&ApiWorker>,
        draft: Result<Voucher, String>,
    ) -> bool {
        self.drive_by(worker, draft, check_manufactured)
    }

    fn drive_by(
        &mut self,
        worker: Option<&ApiWorker>,
        draft: Result<Voucher, String>,
        job: fn(&Api, Voucher) -> Gate,
    ) -> bool {
        if let Some((asked, at, mut ticket)) = self.ticket.take() {
            match ticket.poll() {
                Poll::Pending | Poll::Taken => self.ticket = Some((asked, at, ticket)),
                Poll::Ready(gate) => {
                    self.shown = gate;
                    self.held = Some((asked, at));
                }
                Poll::Lost => {
                    self.shown = Gate::Shut("the engine stopped before it answered".to_owned());
                    self.held = Some((asked, at));
                }
            }
        }
        let voucher = match draft {
            Ok(voucher) => voucher,
            Err(why) => {
                // Not a voucher yet: an answer on its way is about an older draft.
                self.ticket = None;
                self.held = None;
                self.shown = Gate::Shut(why);
                return false;
            }
        };
        let Some(worker) = worker else {
            self.shown = Gate::Open;
            return false;
        };
        let now = crate::shell::submit::change_count();
        let answered = self
            .held
            .as_ref()
            .is_some_and(|(v, at)| *v == voucher && *at == now);
        if !answered && self.ticket.is_none() {
            let asked = voucher.clone();
            let ticket = worker.run(move |api| job(api, voucher));
            self.ticket = Some((asked, now, ticket));
        }
        self.ticket.is_some()
    }
}

/// Whether the engine would take `voucher` now, its TDS and TCS worked out first as a save does
/// (for an altered voucher, as its save does: `apply_tax_at_source_altered`, round s33).
fn check(api: &Api, voucher: Voucher) -> Gate {
    if let Some(missing) = crate::shell::submit::gstin_missing(api, &voucher) {
        return Gate::Shut(missing.reason);
    }
    let voucher = match api.apply_tax_at_source_altered(voucher) {
        Ok(Outcome::Value(v)) => v,
        Ok(Outcome::Unsupported(u)) => return Gate::Shut(unsupported_text(&u)),
        Err(e) => return Gate::Shut(e.to_string()),
    };
    match api.save_check(&voucher) {
        Ok(check) => match check.verdict {
            SaveVerdict::Saveable => Gate::Open,
            SaveVerdict::Refused(why) => Gate::Shut(why),
            SaveVerdict::Unsupported(u) => Gate::Shut(unsupported_text(&u)),
        },
        Err(e) => Gate::Shut(e.to_string()),
    }
}

/// Whether the engine would take the journal it works out of the inputs `inputs`, as the save of
/// a manufacturing journal in alteration posts it.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the gate's job signature, shared with `check`, which consumes the voucher"
)]
fn check_manufactured(api: &Api, inputs: Voucher) -> Gate {
    match api.manufacture(&inputs) {
        Ok(Outcome::Value(m)) => check(api, m.voucher),
        Ok(Outcome::Unsupported(u)) => Gate::Shut(unsupported_text(&u)),
        Err(e) => Gate::Shut(e.to_string()),
    }
}
