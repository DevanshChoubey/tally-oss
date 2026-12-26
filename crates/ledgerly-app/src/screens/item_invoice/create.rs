//! Creating a master on the fly (Alt+C) from the party, the sales/purchase ledger, a particular's
//! ledger, an item field or the godown box of a line's allocations, as voucher entry does: "To
//! create another master on the fly while creating masters and vouchers" (<https://help.tallysolutions.com/keyboard-shortcuts-tally-prime/>,
//! read 2026-12-05).
//!
//! On screen the master's own form opens on top of the invoice ([`CreateOnTop`]) and the field
//! takes what it creates. A host without a screen confirms a ledger itself
//! ([`ItemInvoiceScreen::confirm_create`]): that records a [`CreateLedgerRequest`], which it takes
//! with
//! [`ItemInvoiceScreen::take_master_requests`]. The field shows the name and holds no ledger until
//! the engine names the new one ([`ItemInvoiceScreen::resolve_created_ledger`]), so an invoice can
//! never be saved on a ledger that does not exist yet.

use egui::Ui;
use ledgerly_api::Command;
use ledgerly_core::{GroupId, LedgerId};
use ledgerly_model::Masters;

use super::{Field, ItemInvoiceScreen, Notice};
use crate::AppCtx;
use crate::screens::create_on_top::{CreateOnTop, OnTop};
use crate::screens::voucher_entry::{
    CreateForm, CreateLedgerRequest, check_new_ledger, created_ledger, new_ledger,
};
use crate::shell::submit;

/// The field a new master is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CreateFor {
    /// The party.
    Party,
    /// The sales or purchase ledger.
    Account,
    /// The ledger of particular `i` (accounting invoice).
    Particular(usize),
    /// The stock item of line `i` (item invoice).
    Item(usize),
    /// The godown of allocation `row` of stock line `line` (round s110).
    Godown {
        /// The stock line.
        line: usize,
        /// The row of its Stock Item Allocations.
        row: usize,
    },
}

impl CreateFor {
    fn of(field: Field) -> Option<CreateFor> {
        match field {
            Field::Party => Some(CreateFor::Party),
            Field::Account => Some(CreateFor::Account),
            Field::Ledger(i) => Some(CreateFor::Particular(i)),
            Field::Item(i) => Some(CreateFor::Item(i)),
            Field::Date
            | Field::Number
            | Field::ReceivedIn
            | Field::Place
            | Field::Reference
            | Field::ReferenceDate
            | Field::SupplyDate
            | Field::Accepted
            | Field::DeliveryAddress
            | Field::DeliveryState
            | Field::Delivery(_)
            | Field::Qty(_)
            | Field::Billed(_)
            | Field::Rate(_)
            | Field::Discount(_)
            | Field::Amount(_)
            | Field::LedgerAmount(_)
            | Field::BillKind(_)
            | Field::BillName(_)
            | Field::BillAmount(_)
            | Field::Export(_)
            | Field::Narration => None,
        }
    }

    fn field(self) -> Field {
        match self {
            CreateFor::Party => Field::Party,
            CreateFor::Account => Field::Account,
            CreateFor::Particular(i) => Field::Ledger(i),
            // The allocations of a line open over its item.
            CreateFor::Item(i) | CreateFor::Godown { line: i, .. } => Field::Item(i),
        }
    }
}

impl ItemInvoiceScreen {
    /// Alt+C: opens the create form of the master the field with the keyboard takes, with the
    /// typed text as the name. On a field that takes no master it does nothing.
    pub fn begin_create(&mut self) {
        let Some(target) = CreateFor::of(self.focus) else {
            return;
        };
        self.begin_create_for(target);
    }

    /// Opens the create form of the master `target` takes, with the text typed there as the name.
    pub(super) fn begin_create_for(&mut self, target: CreateFor) {
        let name = match target {
            CreateFor::Party => self.draft.party_text.trim().to_owned(),
            CreateFor::Account => self.draft.account_text.trim().to_owned(),
            CreateFor::Particular(i) => self
                .draft
                .particulars
                .get(i)
                .map_or_else(String::new, |r| r.ledger_text.trim().to_owned()),
            CreateFor::Item(i) => self
                .draft
                .rows
                .get(i)
                .map_or_else(String::new, |r| r.item_text.trim().to_owned()),
            CreateFor::Godown { line, row } => self
                .draft
                .rows
                .get(line)
                .and_then(|r| r.allocations.get(row))
                .map_or_else(String::new, |a| a.godown_text.trim().to_owned()),
        };
        self.create = Some((target, CreateForm { name }));
    }

    /// `true` while the create-ledger form is open.
    #[must_use]
    pub fn is_creating(&self) -> bool {
        self.create.is_some()
    }

    /// The name in the open create-ledger form, if one is open.
    #[must_use]
    pub fn creating_name(&self) -> Option<&str> {
        self.create.as_ref().map(|(_, form)| form.name.as_str())
    }

    /// Closes the create-ledger form without creating anything.
    pub fn cancel_create(&mut self) {
        self.create = None;
    }

    /// Confirms the create form: records a [`CreateLedgerRequest`], puts the name in the field
    /// with no ledger behind it yet, and moves on.
    pub fn confirm_create(&mut self, masters: &Masters, name: &str, group: Option<GroupId>) {
        let Some(target) = self.create.as_ref().map(|(t, _)| *t) else {
            return self.fail(crate::i18n::t("s111.create.where"));
        };
        let queued: Vec<CreateLedgerRequest> = self
            .master_requests
            .iter()
            .chain(&self.create_queue)
            .cloned()
            .collect();
        let (name, group) = match check_new_ledger(&self.tr, masters, name, group, &queued) {
            Ok(checked) => checked,
            Err(message) => return self.fail(message),
        };
        match target {
            CreateFor::Party => {
                self.draft.party = None;
                name.clone_into(&mut self.draft.party_text);
            }
            CreateFor::Account => {
                self.draft.account = None;
                name.clone_into(&mut self.draft.account_text);
            }
            CreateFor::Particular(i) => {
                if let Some(row) = self.draft.particulars.get_mut(i) {
                    row.ledger = None;
                    name.clone_into(&mut row.ledger_text);
                }
            }
            CreateFor::Item(_) => {
                return self.fail(self.tr.lit("A stock item is made in its own form."));
            }
            CreateFor::Godown { .. } => {
                return self.fail(self.tr.t("invoice.alloc.godown_form"));
            }
        }
        self.master_requests.push(CreateLedgerRequest {
            name: name.clone(),
            group,
        });
        self.waiting.push((target, name.clone()));
        self.create = None;
        self.focus = target.field();
        self.advance();
        self.notice = Some(Notice::Info(crate::i18n::tf(
            "s111.create.doing",
            &[("name", &name)],
        )));
    }

    /// Ledgers the user asked to create since the last call, for the host to create.
    pub fn take_master_requests(&mut self) -> Vec<CreateLedgerRequest> {
        std::mem::take(&mut self.master_requests)
    }

    /// `true` when the ledger `name` was asked for and the engine has not answered yet.
    pub(super) fn is_waiting_for(&self, name: &str) -> bool {
        let name = name.trim().to_lowercase();
        self.waiting
            .iter()
            .any(|(_, waiting)| waiting.to_lowercase() == name)
    }

    /// The host created the requested ledger `name` as `id`: a field waiting for it, still
    /// showing that name, now holds it.
    pub fn resolve_created_ledger(&mut self, name: &str, id: LedgerId) {
        for (target, _) in self.take_waiting(name) {
            let (text, ledger) = match target {
                CreateFor::Party => (&self.draft.party_text, &mut self.draft.party),
                CreateFor::Account => (&self.draft.account_text, &mut self.draft.account),
                CreateFor::Particular(i) => match self.draft.particulars.get_mut(i) {
                    Some(row) => (&row.ledger_text, &mut row.ledger),
                    None => continue,
                },
                CreateFor::Item(_) | CreateFor::Godown { .. } => continue,
            };
            if ledger.is_none() && text.trim() == name {
                *ledger = Some(id);
            }
        }
    }

    /// The host could not create the requested ledger `name`: the field stays without a ledger
    /// and the screen says why.
    pub fn reject_created_ledger(&mut self, name: &str, reason: &str) {
        let _cleared = self.take_waiting(name);
        self.fail(crate::i18n::tf(
            "voucher.ledger_not_created",
            &[("name", name), ("reason", reason)],
        ));
    }

    fn take_waiting(&mut self, name: &str) -> Vec<(CreateFor, String)> {
        let (done, rest) = std::mem::take(&mut self.waiting)
            .into_iter()
            .partition(|(_, waiting)| waiting == name);
        self.waiting = rest;
        done
    }

    /// Draws the create form on top of the invoice while one is open, and puts what it creates in
    /// the field that asked. `true` while it takes the screen.
    pub(super) fn create_ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> bool {
        let Some((target, wanted)) = self.create.as_ref() else {
            self.on_top = None;
            return false;
        };
        let target = *target;
        let form = self.on_top.get_or_insert_with(|| {
            Box::new(match target {
                CreateFor::Item(_) => CreateOnTop::item(&wanted.name),
                CreateFor::Godown { .. } => CreateOnTop::godown(&wanted.name),
                CreateFor::Party | CreateFor::Account | CreateFor::Particular(_) => {
                    CreateOnTop::ledger(&wanted.name)
                }
            })
        });
        let answer = form.show(ui, ctx);
        if matches!(answer, OnTop::Open) {
            return true;
        }
        self.create = None;
        self.on_top = None;
        self.move_to(target.field());
        match answer {
            OnTop::Open | OnTop::Closed(None) => {}
            OnTop::Closed(Some(why)) => self.fail(why),
            OnTop::Ledger(id, name) => self.take_new_ledger(target, id, name),
            OnTop::Item(id, name) => {
                if let CreateFor::Item(i) = target
                    && let Some(row) = self.draft.rows.get_mut(i)
                {
                    row.item = Some(id);
                    row.item_text = name;
                }
            }
            OnTop::Godown(id, name) => {
                if let CreateFor::Godown { line, row } = target
                    && let Some(alloc) = self
                        .draft
                        .rows
                        .get_mut(line)
                        .and_then(|r| r.allocations.get_mut(row))
                {
                    alloc.godown = Some(id);
                    alloc.godown_text = name;
                }
            }
        }
        // The field has its master: Enter there goes on as it does after a pick from the list.
        if self.field_is_filled(target)
            && let Some(books) = ctx.books.as_ref()
        {
            self.submit(&books.masters);
        }
        ui.ctx().request_repaint();
        true
    }

    /// Puts a new ledger in the field that asked for it.
    fn take_new_ledger(&mut self, target: CreateFor, id: LedgerId, name: String) {
        match target {
            CreateFor::Party => {
                self.draft.party = Some(id);
                self.draft.party_text = name;
            }
            CreateFor::Account => {
                self.draft.account = Some(id);
                self.draft.account_text = name;
            }
            CreateFor::Particular(i) => {
                if let Some(row) = self.draft.particulars.get_mut(i) {
                    row.ledger = Some(id);
                    row.ledger_text = name;
                }
            }
            CreateFor::Item(_) | CreateFor::Godown { .. } => {}
        }
    }

    /// Whether the field holds a master.
    fn field_is_filled(&self, target: CreateFor) -> bool {
        match target {
            CreateFor::Party => self.draft.party.is_some(),
            CreateFor::Account => self.draft.account.is_some(),
            CreateFor::Particular(i) => self
                .draft
                .particulars
                .get(i)
                .is_some_and(|r| r.ledger.is_some()),
            CreateFor::Item(i) => self.draft.rows.get(i).is_some_and(|r| r.item.is_some()),
            CreateFor::Godown { line, row } => self
                .draft
                .rows
                .get(line)
                .and_then(|r| r.allocations.get(row))
                .is_some_and(|a| a.godown.is_some()),
        }
    }

    /// Queues each request the user confirmed and sends the oldest to the worker when none is
    /// running. Without a worker the requests stay for the host.
    pub(super) fn send_ledger_creates(&mut self, ctx: &AppCtx) {
        let Some(worker) = ctx.api.as_ref() else {
            return;
        };
        let requests = self.take_master_requests();
        self.create_queue.extend(requests);
        if self.creating.is_some() {
            return;
        }
        if let Some(request) = self.create_queue.pop_front() {
            let ticket = submit::send(worker, Command::CreateLedger(new_ledger(&request)));
            self.creating = Some((request.name, ticket));
        }
    }

    /// Takes the answer of the ledger create in progress, if it has come.
    pub(super) fn poll_ledger_create(&mut self, ui: &Ui) {
        let Some((name, ticket)) = self.creating.as_mut() else {
            return;
        };
        let Some(reply) = submit::settle(ticket) else {
            crate::ui::skeleton::poll_repaint(ui.ctx());
            return;
        };
        let name = std::mem::take(name);
        self.creating = None;
        match created_ledger(reply) {
            Ok(id) => self.resolve_created_ledger(&name, id),
            Err(why) => self.reject_created_ledger(&name, &why),
        }
        ui.ctx().request_repaint();
    }
}
