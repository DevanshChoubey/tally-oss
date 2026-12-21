//! Creating a ledger inline (Alt+C): the form and the host request.

use egui::Ui;
use ledgerly_core::{GroupId, LedgerId};
use ledgerly_model::Masters;

use super::draft::LedgerRef;
use super::state::{CreateForm, CreateLedgerRequest, Field, Notice, VoucherEntryScreen};
use crate::AppCtx;
use crate::screens::create_on_top::{CreateOnTop, OnTop};

/// Checks a ledger the user asked to create with Alt+C: a group that exists, a name, and no
/// ledger (or request still waiting in `queued`) with the same name in any case. Returns the
/// trimmed name and the group, or what to tell the user.
pub(crate) fn check_new_ledger(
    tr: &crate::i18n::Tr,
    masters: &Masters,
    name: &str,
    group: Option<GroupId>,
    queued: &[CreateLedgerRequest],
) -> Result<(String, GroupId), String> {
    let name = name.trim();
    let Some(group) = group else {
        return Err(tr.t("voucher.new_ledger.no_group"));
    };
    if name.is_empty() {
        return Err(tr.t("voucher.new_ledger.no_name"));
    }
    if !masters.groups.contains_key(&group) {
        return Err(tr.t("voucher.new_ledger.no_such_group"));
    }
    let lower = name.to_lowercase();
    let taken = masters
        .ledgers
        .values()
        .any(|l| l.name.to_lowercase() == lower)
        || queued.iter().any(|r| r.name.to_lowercase() == lower);
    if taken {
        return Err(tr.tf("voucher.new_ledger.taken", &[("name", name)]));
    }
    Ok((name.to_owned(), group))
}

impl VoucherEntryScreen {
    // ---- creating a ledger inline (Alt+C) ----

    /// Alt+C: opens the "create ledger" form for the ledger field that has the keyboard, with the
    /// typed text as the name.
    pub fn begin_create(&mut self) {
        if let Field::Ledger(i) = self.focus {
            let name = self
                .draft
                .rows
                .get(i)
                .map_or_default(|r| r.ledger_text.trim().to_owned());
            self.create = Some(CreateForm { name });
        }
    }

    /// Draws the create-ledger form on top of the voucher while one is open, and puts the ledger
    /// it creates on the line. `true` while it takes the screen.
    pub(super) fn create_ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> bool {
        let Some(wanted) = self.create.as_ref() else {
            self.on_top = None;
            return false;
        };
        let form = self
            .on_top
            .get_or_insert_with(|| Box::new(CreateOnTop::ledger(&wanted.name)));
        match form.show(ui, ctx) {
            OnTop::Open => return true,
            OnTop::Ledger(id, name) => self.take_new_ledger(id, name),
            OnTop::Item(..) | OnTop::Godown(..) | OnTop::Closed(None) => {}
            OnTop::Closed(Some(why)) => self.fail(why),
        }
        self.create = None;
        self.on_top = None;
        self.focus_pending = true;
        ui.ctx().request_repaint();
        true
    }

    /// The ledger field that asked for a new ledger takes it, and the keyboard moves on.
    fn take_new_ledger(&mut self, id: LedgerId, name: String) {
        let Field::Ledger(i) = self.focus else {
            return;
        };
        if let Some(r) = self.draft.rows.get_mut(i) {
            r.ledger = Some(LedgerRef::Chosen(id));
            r.ledger_text = name;
        }
        self.remember(id);
        self.go(self.after_ledger(i));
    }

    /// `true` while the create-ledger form is open.
    #[must_use]
    pub fn is_creating(&self) -> bool {
        self.create.is_some()
    }

    /// Confirms the create form: records a [`CreateLedgerRequest`] and marks the line pending.
    pub fn confirm_create(&mut self, masters: &Masters, name: &str, group: Option<GroupId>) {
        let (name, group) =
            match check_new_ledger(&self.tr, masters, name, group, &self.master_requests) {
                Ok(checked) => checked,
                Err(message) => return self.fail(message),
            };
        let name = name.as_str();
        let Field::Ledger(i) = self.focus else {
            return self.fail(self.tr.t("voucher.put_cursor_on_ledger"));
        };
        if let Some(r) = self.draft.rows.get_mut(i) {
            r.ledger = Some(LedgerRef::Pending(name.to_owned()));
            name.clone_into(&mut r.ledger_text);
        }
        self.master_requests.push(CreateLedgerRequest {
            name: name.to_owned(),
            group,
        });
        self.create = None;
        self.notice = Some(Notice::Info(
            self.tr.tf("voucher.creating_ledger", &[("name", name)]),
        ));
        self.go(self.after_ledger(i));
    }

    /// Ledgers the user asked to create since the last call, for the host to create.
    pub fn take_master_requests(&mut self) -> Vec<CreateLedgerRequest> {
        std::mem::take(&mut self.master_requests)
    }

    /// The host created the requested ledger `name` as `id`: lines waiting for it now use it.
    pub fn resolve_created_ledger(&mut self, name: &str, id: LedgerId) {
        for row in &mut self.draft.rows {
            if row.ledger == Some(LedgerRef::Pending(name.to_owned())) {
                row.ledger = Some(LedgerRef::Chosen(id));
            }
        }
        self.remember(id);
    }

    /// The host could not create the requested ledger `name`: lines waiting for it are cleared.
    pub fn reject_created_ledger(&mut self, name: &str, reason: &str) {
        for row in &mut self.draft.rows {
            if row.ledger == Some(LedgerRef::Pending(name.to_owned())) {
                row.ledger = None;
            }
        }
        self.fail(self.tr.tf(
            "voucher.ledger_not_created",
            &[("name", name), ("reason", reason)],
        ));
    }
}
