//! The attendance tab's vouchers (mock `payroll.attendance-list`, `payroll.attendance-voucher`,
//! `payroll.attendance-autofill` and `payroll.attendance-refused`): the attendance vouchers of
//! the period, with their create (Alt+C), alter (Ctrl+Enter) and delete (Alt+D, after Y), as
//! <https://help.tallysolutions.com/create-attendance-or-production-vouchers-payroll-tally/>
//! (read 2026-11-30) enters them; the form is `attendance_form`.
//!
//! The tab keeps no rule of its own: a save, a delete or an Autofill goes to the API on the
//! worker, and what the API refuses is shown as it says it. A new voucher's number is the API's
//! `next_attendance_number`, taken on the worker with the write.

use ledgerly_api::Api;
use ledgerly_api::payroll::masters::PayrollMasters;
use ledgerly_api::payroll::vouchers::{AttendanceEntry, AttendanceVoucher};
use ledgerly_core::{Date, Outcome};

use super::attendance_form::{AttPick, AttendanceDraft, AttendanceForm};
use super::employee_form::date_text;
use crate::i18n::Tr;
use crate::screens::wire::{Done, Latest};

/// What the tab shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
enum Mode {
    /// The list.
    #[default]
    List,
    /// The Y/N question before a delete.
    Asking {
        /// The voucher's number.
        number: u64,
    },
    /// The create or alter form (boxed: it is far larger than the other modes).
    Form(Box<AttendanceForm>),
}

/// A key or click the tab acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ACmd {
    /// Alt+C: a new voucher.
    Create,
    /// Ctrl+Enter: the alter form of the cursor row.
    Alter,
    /// Alt+D: ask before deleting the cursor row.
    Delete,
    /// Y: delete.
    Yes,
    /// N or Esc: keep it.
    No,
    /// Ctrl+A or the Save button: save the voucher, or fill it from the open Autofill.
    Save,
    /// Esc or the Cancel button: close the Autofill, else the form.
    Close,
    /// Ctrl+F: the Autofill.
    Autofill,
    /// A pick box was clicked: open or close its list.
    Pick(AttPick),
    /// Up in an open pick list.
    PickUp,
    /// Down in an open pick list.
    PickDown,
    /// Enter in an open pick list.
    PickChoose,
    /// A line of the open pick list was clicked.
    PickLine(usize),
    /// Esc in an open pick list.
    PickClose,
}

/// What the Autofill came back with: the date it filled for and the lines.
type Filled = (String, Vec<AttendanceEntry>);

/// A notice to show, and whether it went wrong.
pub(super) type Finished = (String, bool);

/// The attendance tab's vouchers.
#[derive(Debug, Default)]
pub struct AttendanceTab {
    /// What the tab shows.
    mode: Mode,
    /// The cursor row of the list.
    row: usize,
    /// The save or delete in flight.
    action: Latest<Result<String, String>>,
    /// The Autofill in flight.
    filling: Latest<Result<Filled, String>>,
}

/// The vouchers dated in `period`, by number.
pub(super) fn in_period(
    vouchers: &[AttendanceVoucher],
    period: (Date, Date),
) -> Vec<&AttendanceVoucher> {
    vouchers
        .iter()
        .filter(|v| period.0 <= v.date && v.date <= period.1)
        .collect()
}

/// A voucher's name: "Attendance voucher 2".
pub(super) fn voucher_name(number: u64, tr: &Tr) -> String {
    tr.tf("payroll.voucher.name", &[("number", &number.to_string())])
}

/// A voucher as the list shows it: number, date, number of lines, narration.
pub(super) fn cells(v: &AttendanceVoucher) -> Vec<String> {
    vec![
        v.number.to_string(),
        date_text(v.date),
        v.entries.len().to_string(),
        v.narration.clone(),
    ]
}

impl AttendanceTab {
    /// The open form.
    #[must_use]
    pub fn form(&self) -> Option<&AttendanceForm> {
        match &self.mode {
            Mode::Form(f) => Some(f),
            Mode::List | Mode::Asking { .. } => None,
        }
    }

    /// The open form, to change (a test fills it as typing would).
    pub fn form_mut(&mut self) -> Option<&mut AttendanceForm> {
        match &mut self.mode {
            Mode::Form(f) => Some(f),
            Mode::List | Mode::Asking { .. } => None,
        }
    }

    /// The voucher asked about before a delete.
    #[must_use]
    pub fn asking(&self) -> Option<u64> {
        match self.mode {
            Mode::Asking { number } => Some(number),
            Mode::List | Mode::Form(_) => None,
        }
    }

    /// The cursor row of the list.
    #[must_use]
    pub fn row(&self) -> usize {
        self.row
    }

    /// Whether a form or a question is open: the screen's other keys then do nothing.
    #[must_use]
    pub fn modal(&self) -> bool {
        !matches!(self.mode, Mode::List)
    }

    /// Whether a pick list is open.
    #[must_use]
    pub fn picking(&self) -> bool {
        self.form().is_some_and(|f| f.pick.is_some())
    }

    /// Whether a form is open.
    #[must_use]
    pub(super) fn is_editing(&self) -> bool {
        matches!(self.mode, Mode::Form(_))
    }

    /// Whether a write or an Autofill is running.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.action.is_pending() || self.filling.is_pending()
    }

    /// Moves the cursor row down (`down`) or up, within `len` rows.
    pub(super) fn step(&mut self, down: bool, len: usize) {
        self.row = if down {
            (self.row + 1).min(len.saturating_sub(1))
        } else {
            self.row.saturating_sub(1)
        };
    }

    /// Opens the form of a new voucher numbered `number` (the API's next) dated `date`.
    pub(super) fn create(&mut self, number: u64, date: Date) {
        self.mode = Mode::Form(Box::new(AttendanceForm::editing(AttendanceDraft::new(
            number, date,
        ))));
    }

    /// Opens the pick list of `field` on the open form, as a click on its box does.
    pub fn open_pick(&mut self, m: &PayrollMasters, field: AttPick, tr: &Tr) {
        if let Some(form) = self.form_mut() {
            form.open_pick(m, field, tr);
        }
    }

    /// Acts on `cmd`. `listed` is the period's vouchers, `next` and `last` the number and date
    /// a new voucher opens with.
    pub(super) fn apply(
        &mut self,
        cmd: ACmd,
        m: &PayrollMasters,
        (listed, next, last): (&[&AttendanceVoucher], u64, Date),
        worker: Option<&crate::worker::ApiWorker>,
        tr: &Tr,
    ) -> Option<Finished> {
        let at = listed.get(self.row.min(listed.len().saturating_sub(1)));
        match cmd {
            ACmd::Create => self.create(next, last),
            ACmd::Alter => {
                if let Some(v) = at {
                    self.mode =
                        Mode::Form(Box::new(AttendanceForm::editing(AttendanceDraft::of(v))));
                }
            }
            ACmd::Delete => {
                if let Some(v) = at {
                    self.mode = Mode::Asking { number: v.number };
                }
            }
            ACmd::Yes => return self.delete(worker, tr),
            ACmd::No => self.mode = Mode::List,
            ACmd::Close => {
                if let Some(form) = self.form_mut()
                    && form.fill.is_some()
                {
                    form.fill = None;
                    form.pick = None;
                } else {
                    self.mode = Mode::List;
                }
            }
            ACmd::Autofill => {
                if let Some(form) = self.form_mut() {
                    form.open_fill();
                }
            }
            ACmd::Save => return self.save(worker, tr),
            ACmd::Pick(field) => self.open_pick(m, field, tr),
            ACmd::PickUp | ACmd::PickDown => {
                if let Some(form) = self.form_mut() {
                    form.move_pick(m, cmd == ACmd::PickDown, tr);
                }
            }
            ACmd::PickChoose | ACmd::PickLine(_) => {
                let line = if let ACmd::PickLine(i) = cmd {
                    Some(i)
                } else {
                    None
                };
                if let Some(form) = self.form_mut() {
                    form.choose(m, line, tr);
                }
            }
            ACmd::PickClose => {
                if let Some(form) = self.form_mut() {
                    form.pick = None;
                }
            }
        }
        None
    }

    /// Ctrl+A: with the Autofill open, fills the lines through the API on the worker; else
    /// saves the voucher through the API on the worker, a new one with the API's next number.
    fn save(&mut self, worker: Option<&crate::worker::ApiWorker>, tr: &Tr) -> Option<Finished> {
        let worker = worker?;
        if self.busy() {
            return None;
        }
        let form = self.form()?;
        if let Some(fill) = &form.fill {
            let date = fill.date.clone();
            let ask = match fill.build(tr) {
                Ok(f) => f,
                Err(reason) => {
                    return Some((
                        not_filled(&tr.t("payroll.voucher.fill.what"), &reason, tr),
                        true,
                    ));
                }
            };
            let tr = tr.clone();
            self.filling
                .start(worker, move |api| match api.attendance_autofill(&ask) {
                    Ok(Outcome::Value(entries)) => Ok((date, entries)),
                    Ok(Outcome::Unsupported(u)) => Err(not_filled(&u.what, &u.reason, &tr)),
                    Err(e) => Err(tr.tf("payroll.masters.failed", &[("error", &e.to_string())])),
                });
            return None;
        }
        let create = form.draft.alters.is_none();
        let voucher = match form.draft.build(tr) {
            Ok(v) => v,
            Err(reason) => {
                return Some((
                    tr.tf(
                        "payroll.masters.not_saved",
                        &[("what", &tr.t("payroll.voucher.what")), ("reason", &reason)],
                    ),
                    true,
                ));
            }
        };
        let tr = tr.clone();
        self.action
            .start(worker, move |api| match save(api, voucher, create) {
                Ok(Ok(number)) => {
                    crate::shell::submit::note_changed();
                    Ok(tr.tf(
                        "payroll.masters.saved",
                        &[("name", &voucher_name(number, &tr))],
                    ))
                }
                Ok(Err((what, reason))) => Err(tr.tf(
                    "payroll.masters.not_saved",
                    &[("what", &what), ("reason", &reason)],
                )),
                Err(error) => Err(tr.tf("payroll.masters.failed", &[("error", &error)])),
            });
        None
    }

    /// Y: deletes the asked-about voucher through the API on the worker.
    fn delete(&mut self, worker: Option<&crate::worker::ApiWorker>, tr: &Tr) -> Option<Finished> {
        let worker = worker?;
        let Mode::Asking { number } = std::mem::take(&mut self.mode) else {
            return None;
        };
        let tr = tr.clone();
        self.action.start(worker, move |api| {
            match api.delete_attendance_voucher(number) {
                Ok(Outcome::Value(())) => {
                    crate::shell::submit::note_changed();
                    Ok(tr.tf(
                        "payroll.masters.deleted",
                        &[("name", &voucher_name(number, &tr))],
                    ))
                }
                Ok(Outcome::Unsupported(u)) => Err(tr.tf(
                    "payroll.masters.not_deleted",
                    &[("what", &u.what), ("reason", &u.reason)],
                )),
                Err(e) => Err(tr.tf("payroll.masters.failed", &[("error", &e.to_string())])),
            }
        });
        None
    }

    /// Looks at the calls in flight: a save that went right closes the form, an Autofill that
    /// went right fills it. The first value says whether the vouchers are to be read again.
    pub(super) fn poll(&mut self, tr: &Tr) -> Option<Finished> {
        match self.filling.poll() {
            Some(Done::Ready(Ok((date, entries)))) => {
                if let Some(form) = self.form_mut() {
                    form.filled(&date, &entries);
                }
            }
            Some(Done::Ready(Err(text))) => return Some((text, true)),
            Some(Done::Lost) => return Some((tr.t("payroll.lost"), true)),
            None => {}
        }
        match self.action.poll()? {
            Done::Ready(Ok(text)) => {
                if matches!(self.mode, Mode::Form(_)) {
                    self.mode = Mode::List;
                }
                Some((text, false))
            }
            Done::Ready(Err(text)) => Some((text, true)),
            Done::Lost => Some((tr.t("payroll.lost"), true)),
        }
    }

    /// The form's title: "Attendance voucher creation", "... alteration" or "Attendance
    /// autofill".
    pub(super) fn form_title(&self, tr: &Tr) -> Option<String> {
        let form = self.form()?;
        let key = if form.fill.is_some() {
            "payroll.voucher.fill.title"
        } else if form.draft.alters.is_some() {
            "payroll.voucher.alter_title"
        } else {
            "payroll.voucher.create_title"
        };
        Some(tr.t(key))
    }
}

/// "Not filled: {what}: {reason}".
fn not_filled(what: &str, reason: &str, tr: &Tr) -> String {
    tr.tf(
        "payroll.voucher.fill.not_filled",
        &[("what", what), ("reason", reason)],
    )
}

/// Saves `voucher` on the worker; a new one takes the API's next number first. Returns the
/// number saved, or the API's refusal as `(what, reason)`; an error of the store is the second
/// `Err`.
fn save(
    api: &mut Api,
    mut voucher: AttendanceVoucher,
    create: bool,
) -> Result<Result<u64, (String, String)>, String> {
    if create {
        voucher.number = api.next_attendance_number().map_err(|e| e.to_string())?;
    }
    match api
        .put_attendance_voucher(&voucher)
        .map_err(|e| e.to_string())?
    {
        Outcome::Value(()) => Ok(Ok(voucher.number)),
        Outcome::Unsupported(u) => Ok(Err((u.what, u.reason))),
    }
}

/// Reads the tab's keys before the screen's own. While a pick list is open it takes Up, Down,
/// Enter and Esc; the Y/N question takes Y, N and Esc; the form takes Ctrl+A (and Ctrl+S),
/// Ctrl+F and Esc; the list takes Alt+C, Ctrl+Enter and Alt+D. Ctrl+Enter is read before the
/// screen's Enter, since a key read with fewer modifiers also matches one pressed with more.
pub(super) fn read_keys(ui: &egui::Ui, tab: &AttendanceTab, on_tab: bool) -> Vec<ACmd> {
    use egui::{Key, Modifiers};
    let mut out = Vec::new();
    let exact = |i: &mut egui::InputState, key: Key, modifiers: Modifiers| {
        let before = i.events.len();
        i.events.retain(|event| {
            !matches!(
                event,
                egui::Event::Key { key: pressed, modifiers: held, pressed: true, .. }
                    if *pressed == key && held.matches_exact(modifiers)
            )
        });
        i.events.len() != before
    };
    ui.ctx().input_mut(|i| match &tab.mode {
        Mode::Form(_) if tab.picking() => {
            let table = [
                (Key::ArrowUp, ACmd::PickUp),
                (Key::ArrowDown, ACmd::PickDown),
                (Key::Enter, ACmd::PickChoose),
                (Key::Escape, ACmd::PickClose),
            ];
            for (key, cmd) in table {
                if i.consume_key(Modifiers::NONE, key) {
                    out.push(cmd);
                }
            }
        }
        Mode::Form(_) => {
            let save = i.consume_key(Modifiers::COMMAND, Key::A);
            if save | i.consume_key(Modifiers::COMMAND, Key::S) {
                out.push(ACmd::Save);
            }
            if i.consume_key(Modifiers::COMMAND, Key::F) {
                out.push(ACmd::Autofill);
            }
            if i.consume_key(Modifiers::NONE, Key::Escape) {
                out.push(ACmd::Close);
            }
        }
        Mode::Asking { .. } => {
            if exact(i, Key::Y, Modifiers::NONE) {
                out.push(ACmd::Yes);
            }
            if exact(i, Key::N, Modifiers::NONE) || exact(i, Key::Escape, Modifiers::NONE) {
                out.push(ACmd::No);
            }
        }
        Mode::List if on_tab => {
            let table = [
                (Modifiers::ALT, Key::C, ACmd::Create),
                (Modifiers::COMMAND, Key::Enter, ACmd::Alter),
                (Modifiers::ALT, Key::D, ACmd::Delete),
            ];
            for (modifiers, key, cmd) in table {
                if i.consume_key(modifiers, key) {
                    out.push(cmd);
                }
            }
        }
        Mode::List => {}
    });
    out
}
