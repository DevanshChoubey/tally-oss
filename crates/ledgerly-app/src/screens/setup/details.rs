//! Company details (mock `SCREENS.company`, UX review F-25): the open company's own record and
//! features, altered as one change ([`ledgerly_api::Api::alter_company`]). The engine decides what
//! the books allow to change; its reason is shown and nothing is saved.

use egui::{Key, Modifiers};
use ledgerly_core::{Outcome, Pan, StateCode};
use ledgerly_model::{Company, EntityKind, GstRegistration, NegativeStockPolicy};

use super::form::{
    GstinCheck, REGISTRATIONS, Registration, check_gstin, feature_rows, financial_year_end,
    more_feature_rows, parse_books_begin,
};
use super::{
    FIELD_GAP_X, FIELD_GAP_Y, company_form, feature_table, field, field_column, gstin_hint, input,
    kind_options, line, long_date, outline_bad, pick_in_form, read_only, rule_pill, span,
    state_options,
};
use crate::i18n::Tr;
use crate::shell::{KeyHint, submit};
use crate::theme::TEXT_INPUT;
use crate::ui::button::{ButtonKind, button_icon};
use crate::ui::card::card;
use crate::ui::icon::Icon;
use crate::ui::note::{NoteKind, note};
use crate::ui::page_head::page_head;
use crate::ui::pick::PickOption;
use crate::ui::{bold_font, skeleton, tokens};
use crate::worker::{Poll, Ticket};
use crate::{AppCtx, Screen, ScreenAction};

/// The company as the fields hold it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Draft {
    name: String,
    mailing: String,
    address: String,
    pincode: String,
    kind: EntityKind,
    gstin: String,
    state: Option<StateCode>,
    registration: Registration,
    books_begin: String,
    features: ledgerly_model::Features,
    /// The company as the books held it when the fields were filled: what a save is over, so
    /// no field changes it.
    company: Company,
}

impl Draft {
    fn of(company: &Company) -> Self {
        Self {
            name: company.name.clone(),
            mailing: company.mailing_name.clone().unwrap_or_default(),
            address: company.address.lines.join("\n"),
            pincode: company.address.pincode.clone().unwrap_or_default(),
            kind: company.entity_kind,
            gstin: company
                .registrations
                .first()
                .map_or_default(|r| r.gstin.as_str().to_owned()),
            state: Some(company.state),
            registration: match company.registrations.first() {
                Some(r) if r.latest_composition() => Registration::Composition,
                Some(_) | None => Registration::Regular,
            },
            books_begin: long_date(company.books_begin),
            features: company.features,
            company: company.clone(),
        }
    }

    /// The company the fields describe.
    fn read(&self) -> Result<Company, String> {
        let state = self
            .state
            .ok_or_else(|| crate::i18n::t("setup.notice.choose_state"))?;
        let mut new = self.company.clone();
        let typed = |text: &str| Some(text.trim().to_owned()).filter(|t| !t.is_empty());
        new.name = typed(&self.name).ok_or_else(|| crate::i18n::t("setup.notice.type_name"))?;
        new.mailing_name = typed(&self.mailing);
        new.address.lines = self.address.lines().filter_map(typed).collect();
        new.address.pincode = typed(&self.pincode);
        new.entity_kind = self.kind;
        new.features = self.features;
        // A company whose address names no state keeps it so.
        if new.state != state {
            new.address.state = Some(state);
        }
        new.state = state;
        if self.books_begin != long_date(new.books_begin) {
            let end = financial_year_end(new.fy_start)?;
            new.books_begin = parse_books_begin(&self.books_begin, new.fy_start, end)?;
        }
        self.read_gstin(&mut new, state)?;
        Ok(new)
    }

    /// Puts the GSTIN typed in the company's first registration, and its PAN with it.
    fn read_gstin(&self, new: &mut Company, state: StateCode) -> Result<(), String> {
        let gstin = match check_gstin(&self.gstin, state) {
            GstinCheck::Blank if new.registrations.len() > 1 => {
                // Another GSTIN would become the first, whose State and address are the company's.
                return Err(crate::i18n::t("setup.notice.gstin_of_several"));
            }
            GstinCheck::Blank => {
                if !new.registrations.is_empty() {
                    new.registrations.remove(0);
                }
                return Ok(());
            }
            GstinCheck::Valid(gstin) => gstin,
            GstinCheck::Invalid(reason)
            | GstinCheck::Mismatch {
                message: reason, ..
            } => return Err(reason),
        };
        match new.registrations.first_mut() {
            Some(r) if r.gstin == gstin => {}
            Some(r) => {
                new.pan = Some(Pan::parse(gstin.pan_str()).map_err(|e| e.to_string())?);
                r.gstin = gstin;
                r.state = state;
            }
            None => {
                new.pan = Some(Pan::parse(gstin.pan_str()).map_err(|e| e.to_string())?);
                new.registrations.push(GstRegistration {
                    gstin,
                    state,
                    effective_from: new.books_begin,
                    composition: false,
                    type_changes: Vec::new(),
                    address: None,
                });
            }
        }
        if let Some(r) = new.registrations.first_mut() {
            let chosen = self.registration == Registration::Composition;
            match r.type_changes.last() {
                None => r.composition = chosen,
                // The field shows the latest type; the dated changes are not altered here.
                Some(last) if last.composition == chosen => {}
                Some(last) => {
                    return Err(crate::i18n::tf(
                        "company.type_dated",
                        &[("date", &long_date(last.from))],
                    ));
                }
            }
        }
        Ok(())
    }
}

/// What the company does with a voucher that would take stock below zero: as kept, as chosen on
/// the screen, and the read of it. `None` until the engine has answered; it is then not shown.
#[derive(Debug, Default)]
struct StockChoice {
    kept: Option<NegativeStockPolicy>,
    chosen: Option<NegativeStockPolicy>,
    read: Option<Ticket<Result<NegativeStockPolicy, String>>>,
}

impl StockChoice {
    /// The choice to store, when it is another than the kept one.
    fn change(&self) -> Option<NegativeStockPolicy> {
        self.chosen.filter(|_| self.chosen != self.kept)
    }
}

/// The answer to a save: the record the company has now, when it was saved, and what went wrong in
/// it or after it.
type Saved = (Option<Company>, Result<(), String>);

/// The Company details screen.
#[derive(Debug, Default)]
pub struct CompanyDetailsScreen {
    stock: StockChoice,
    draft: Option<Draft>,
    save: Option<Ticket<Saved>>,
    /// Esc on typed text asks first.
    typed: crate::ui::leave::Typed,
    notice: Option<(NoteKind, String)>,
}

impl CompanyDetailsScreen {
    /// What the last save said, if anything.
    #[must_use]
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_ref().map(|(_, text)| text.as_str())
    }

    /// The Company name field, to change as typing does.
    pub fn name_mut(&mut self) -> Option<&mut String> {
        self.draft.as_mut().map(|d| &mut d.name)
    }

    /// The feature switches, to change as clicking them does.
    pub fn features_mut(&mut self) -> Option<&mut ledgerly_model::Features> {
        self.draft.as_mut().map(|d| &mut d.features)
    }

    /// Chooses what a voucher that would take stock below zero does, as picking it does.
    pub fn choose_stock_policy(&mut self, policy: NegativeStockPolicy) {
        self.stock.chosen = Some(policy);
    }

    /// What such a voucher does as chosen on the screen; `None` until the engine has answered.
    #[must_use]
    pub fn stock_policy(&self) -> Option<NegativeStockPolicy> {
        self.stock.chosen
    }

    /// Takes the engine's answer about the company's choice.
    fn read_stock_policy(&mut self) {
        if let Some(ticket) = self.stock.read.as_mut() {
            match ticket.poll() {
                Poll::Pending => return,
                Poll::Ready(Ok(policy)) => {
                    self.stock.kept = Some(policy);
                    self.stock.chosen = self.stock.chosen.or(Some(policy));
                }
                Poll::Ready(Err(why)) => self.notice = Some((NoteKind::Bad, why)),
                Poll::Taken | Poll::Lost => {}
            }
            self.stock.read = None;
        }
    }

    /// Takes in what changed on the further GSTINs of `company` since the fields were filled, one
    /// added, removed or given an address, so that saving the fields does not undo it.
    fn keep_added_gstins(&mut self, company: &Company) {
        let Some(d) = self.draft.as_mut() else {
            return;
        };
        let held = &mut d.company.registrations;
        let further = company.registrations.get(1..).unwrap_or_default();
        if held.len() < company.registrations.len() {
            held.clone_from(&company.registrations);
        } else if held.get(1..).unwrap_or_default() != further {
            held.truncate(1);
            held.extend_from_slice(further);
        }
    }

    /// Whether the fields differ from `company` (a field that cannot be read does).
    fn changed(&self, company: &Company) -> bool {
        self.stock.change().is_some()
            || self
                .draft
                .as_ref()
                .is_some_and(|d| d.read().map_or(true, |new| new != *company))
    }

    /// Sends the fields to the engine, or says which one cannot be read.
    pub fn save(&mut self, ctx: &AppCtx) {
        let (Some(draft), Some(worker), None) = (&self.draft, &ctx.api, &self.save) else {
            return;
        };
        let new = match draft.read() {
            Ok(new) => new,
            Err(why) => {
                self.notice = Some((NoteKind::Bad, why));
                return;
            }
        };
        let stock = self.stock.change();
        let stock_kept = self.stock.kept;
        let opened = draft.company.clone();
        let tr = crate::i18n::current();
        self.save = Some(worker.save(move |api| {
            // Looked at first, so that a refusal leaves nothing saved.
            let looked = match (stock, stock_kept) {
                (Some(chosen), Some(kept)) => {
                    let now = |api: &ledgerly_api::Api| {
                        let now = api.stock_policy()?;
                        Ok(if now == chosen { kept } else { now })
                    };
                    submit::save_opened(api, "sidebar.company_details", &kept, now, |_| Ok(()))
                }
                (Some(_) | None, _) => Ok(()),
            };
            if let Err(why) = looked {
                return (None, Err(why));
            }
            match api.alter_company_from(&opened, &new) {
                Ok(Outcome::Value(())) => {
                    submit::note_changed();
                    let kept = stock.map_or(Ok(()), |policy| {
                        api.set_stock_policy(policy).map_err(|e| e.to_string())
                    });
                    (Some(new), kept)
                }
                // A change the books do not allow: its reason says the whole of it.
                Ok(Outcome::Unsupported(u)) => (None, Err(sentence(&u.reason))),
                Err(e) => (None, Err(submit::changed_or(&tr, &e))),
            }
        }));
    }

    fn collect(&mut self) {
        let Some(ticket) = self.save.as_mut() else {
            return;
        };
        let answer = match ticket.poll() {
            Poll::Pending => return,
            Poll::Ready((saved, answer)) => {
                // The next save is an alteration of the record just saved.
                if let (Some(saved), Some(draft)) = (saved, self.draft.as_mut()) {
                    draft.company = saved;
                }
                Some(answer)
            }
            Poll::Taken | Poll::Lost => None,
        };
        self.notice = Some(match answer {
            Some(Ok(())) => {
                self.stock.kept = self.stock.chosen;
                self.typed.saved();
                (NoteKind::Ok, crate::i18n::t("company.saved"))
            }
            Some(Err(why)) => (NoteKind::Bad, why),
            None => (NoteKind::Bad, crate::i18n::t("company.save_lost")),
        });
        self.save = None;
    }
}

/// `words` as a sentence: a capital first, and a full stop.
fn sentence(words: &str) -> String {
    crate::i18n::sentence(words)
}

/// The name, mailing name, address, PIN code and type.
fn draw_names(ui: &mut egui::Ui, d: &mut Draft, col: f32) {
    let text = |ui: &mut egui::Ui, w: f32, key: &str, value: &mut String, hint: String| {
        let name = crate::i18n::t(key);
        field(ui, w, &name, |ui, w| {
            let r = crate::ui::a11y::text_edit(
                ui,
                &name,
                input(value).hint_text(hint).desired_width(w),
            );
            line(ui, &r);
        });
    };
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = FIELD_GAP_X;
        text(
            ui,
            span(col, 2),
            "setup.field.name",
            &mut d.name,
            String::new(),
        );
        text(
            ui,
            span(col, 2),
            "company.mailing",
            &mut d.mailing,
            crate::i18n::t("company.mailing_hint"),
        );
    });
    ui.add_space(FIELD_GAP_Y);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = FIELD_GAP_X;
        let name = crate::i18n::t("masters.field.address");
        field(ui, span(col, 2), &name, |ui, w| {
            // Enter starts a new line here; Tab moves on.
            let r = ui.add(
                egui::TextEdit::multiline(&mut d.address)
                    .id_salt("company-address")
                    .margin(egui::Margin::symmetric(10, 7))
                    .font(egui::FontId::proportional(TEXT_INPUT))
                    .desired_rows(2)
                    .desired_width(w),
            );
            crate::ui::a11y::name(ui, &r, egui::accesskit::Role::MultilineTextInput, &name);
        });
        text(ui, col, "company.pincode", &mut d.pincode, String::new());
        field(ui, col, &crate::i18n::t("setup.field.type"), |ui, w| {
            let mut kind = Some(d.kind);
            pick_in_form(
                ui,
                "company-kind",
                "setup.field.type",
                w,
                &mut kind,
                &kind_options(),
            );
            d.kind = kind.unwrap_or(d.kind);
        });
    });
}

/// The GSTIN, the state and the two dates.
fn draw_registration(ui: &mut egui::Ui, d: &mut Draft, col: f32) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = FIELD_GAP_X;
        field(ui, span(col, 2), "GSTIN", |ui, w| {
            let r = crate::ui::a11y::text_edit(
                ui,
                "GSTIN",
                input(&mut d.gstin)
                    .hint_text(crate::i18n::t("setup.field.gstin_hint"))
                    .desired_width(w),
            );
            line(ui, &r);
            if matches!(
                d.state.map(|s| check_gstin(&d.gstin, s)),
                Some(GstinCheck::Invalid(_) | GstinCheck::Mismatch { .. })
            ) {
                outline_bad(ui, r.rect);
            }
            gstin_hint(ui, d.state, &d.gstin);
        });
        let name = crate::i18n::t("masters.field.state");
        field(ui, col, &name, |ui, w| {
            crate::ui::pick::pick(
                ui,
                company_form(),
                egui::Id::unique("company-state"),
                &name,
                w,
                &mut d.state,
                &state_options(),
                &crate::i18n::t("setup.field.state_pick"),
            );
        });
        let name = crate::i18n::t("setup.field.registration");
        field(ui, col, &name, |ui, w| {
            let mut chosen = Some(d.registration);
            pick_in_form(
                ui,
                "company-registration",
                "setup.field.registration",
                w,
                &mut chosen,
                &REGISTRATIONS.map(|r| PickOption::new(r, r.label())),
            );
            d.registration = chosen.unwrap_or(d.registration);
        });
    });
    ui.add_space(FIELD_GAP_Y);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = FIELD_GAP_X;
        field(
            ui,
            span(col, 2),
            &crate::i18n::t("setup.field.fy"),
            |ui, _| {
                let from = d.company.fy_start;
                let to = financial_year_end(from)
                    .map_or_else(|_| crate::i18n::t("setup.value.fy_end"), long_date);
                ui.horizontal(|ui| {
                    read_only(
                        ui,
                        &crate::i18n::tf(
                            "setup.fy_range",
                            &[("from", &long_date(from)), ("to", &to)],
                        ),
                    );
                    rule_pill(ui, &crate::i18n::t("setup.rule.april_march"));
                });
            },
        );
        let name = crate::i18n::t("setup.field.books_begin");
        field(ui, span(col, 2), &name, |ui, w| {
            let r =
                crate::ui::a11y::text_edit(ui, &name, input(&mut d.books_begin).desired_width(w));
            line(ui, &r);
        });
    });
}

/// What a voucher that would take stock below zero does, with a line on what the choice means.
fn draw_stock_choice(ui: &mut egui::Ui, chosen: &mut Option<NegativeStockPolicy>) {
    use NegativeStockPolicy::{Allow, Block, Warn};
    ui.add_space(FIELD_GAP_Y);
    let col = field_column(ui);
    let label = crate::i18n::t("stock.policy.label");
    field(ui, span(col, 2), &label, |ui, w| {
        let options = [
            (Warn, "stock.policy.ask"),
            (Block, "stock.policy.refuse"),
            (Allow, "stock.policy.allow"),
        ]
        .map(|(policy, key)| PickOption::new(policy, crate::i18n::t(key)));
        pick_in_form(
            ui,
            "company-stock-policy",
            "stock.policy.label",
            w,
            chosen,
            &options,
        );
        let hint = match chosen {
            Some(Block) => "stock.policy.refuse_note",
            Some(Allow) => "stock.policy.allow_note",
            Some(Warn) | None => "stock.policy.ask_note",
        };
        super::hint(ui, &crate::i18n::t(hint));
    });
}

impl Screen for CompanyDetailsScreen {
    fn title(&self, tr: &Tr) -> String {
        tr.t("sidebar.company_details")
    }

    fn keys(&self, tr: &Tr) -> Vec<KeyHint> {
        vec![
            KeyHint::new("Enter", tr.t("setup.key.next_field")),
            KeyHint::new("Ctrl+A", tr.lit("Save")),
            KeyHint::new("Alt+S", tr.t("lan.title")),
            KeyHint::new("Alt+I", tr.t("invoice_print.title")),
            KeyHint::new("Alt+N", tr.t("gstins.title")),
        ]
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut AppCtx) -> ScreenAction {
        let saved = self.save.is_some();
        self.collect();
        self.read_stock_policy();
        let Some(company) = ctx.books.as_ref().map(|b| b.company.clone()) else {
            let title = crate::i18n::t("sidebar.company_details");
            if ctx.api.is_some() {
                // The mock's `company.loading`: the head as when loaded, Save off, and the form's
                // card holding its skeleton.
                if let Some(next) = head(ui, false).opens() {
                    return next;
                }
                card(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    skeleton::form(ui, &skeleton::loading(&title), 6, 2);
                });
            } else {
                ui.label(crate::i18n::t("company.none"));
            }
            return ScreenAction::Stay;
        };
        self.keep_added_gstins(&company);
        if self.draft.is_none() {
            self.draft = Some(Draft::of(&company));
            self.stock.read = ctx
                .api
                .as_ref()
                .map(|worker| worker.run(|api| api.stock_policy().map_err(|e| e.to_string())));
        }
        if self.stock.read.is_some() {
            skeleton::poll_repaint(ui.ctx());
        }
        let changed = self.changed(&company);
        // Not `changed`: it is false in the frame of the first edit, which would go uncounted.
        self.typed.guard(ui, true);
        let press = ui.input_mut(|i| {
            i.consume_key(Modifiers::COMMAND, Key::A) || i.consume_key(Modifiers::COMMAND, Key::S)
        });
        let mut save = press && changed;
        // Enter past the last field stays there: Ctrl+A saves.
        let _last = crate::ui::form::keys(ui, company_form());
        let clicks = head(ui, changed && !saved);
        save |= clicks.save;
        if let Some(next) = clicks.opens() {
            return next;
        }
        if let Some((kind, text)) = &self.notice {
            note(ui, *kind, text);
            ui.add_space(FIELD_GAP_Y);
        }
        egui::ScrollArea::vertical().show(ui, |ui| {
            let stock = &mut self.stock.chosen;
            let Some(d) = self.draft.as_mut() else {
                return;
            };
            card(ui, |ui| {
                ui.set_min_width(ui.available_width());
                let col = field_column(ui);
                draw_names(ui, d, col);
                ui.add_space(FIELD_GAP_Y);
                draw_registration(ui, d, col);
            });
            ui.add_space(FIELD_GAP_Y);
            card(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(crate::i18n::t("setup.step.features"))
                            .font(bold_font(ui, TEXT_INPUT))
                            .color(tokens(ui).text),
                    );
                    crate::ui::keycap::keycap(ui, "F11");
                });
                let mut rows = feature_rows();
                rows.extend(more_feature_rows());
                feature_table(ui, &mut d.features, rows);
                if d.features.inventory && stock.is_some() {
                    draw_stock_choice(ui, stock);
                }
            });
        });
        if save {
            self.save(ctx);
        }
        ScreenAction::Stay
    }
}

/// What was clicked in the head of the company details.
struct HeadClicks {
    /// Save.
    save: bool,
    /// The button of another screen.
    opened: Option<Opened>,
}

/// A screen opened from the head.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Opened {
    /// Several computers.
    Computers,
    /// Invoice printing.
    Printing,
    /// GSTINs of the company.
    Gstins,
}

impl HeadClicks {
    /// The screen the click opens, if any.
    fn opens(&self) -> Option<ScreenAction> {
        let screen: Box<dyn Screen> = match self.opened? {
            Opened::Computers => Box::new(crate::screens::lan::LanScreen::default()),
            Opened::Printing => Box::new(super::printing::InvoicePrintingScreen::default()),
            Opened::Gstins => Box::new(super::registrations::GstRegistrationsScreen::default()),
        };
        Some(ScreenAction::Push(screen))
    }
}

/// The head of the company details: title, lead, Save (on only when `save_on`), Several computers,
/// Invoice printing and GSTINs. Drawn the same while the company is still being read (`company.loading`).
fn head(ui: &mut egui::Ui, save_on: bool) -> HeadClicks {
    let mut clicks = HeadClicks {
        save: false,
        opened: ui.input_mut(|i| {
            [
                (Key::S, Opened::Computers),
                (Key::I, Opened::Printing),
                (Key::N, Opened::Gstins),
            ]
            .into_iter()
            .find(|(key, _)| i.consume_key(Modifiers::ALT, *key))
            .map(|(_, opened)| opened)
        }),
    };
    page_head(
        ui,
        &crate::i18n::t("sidebar.company_details"),
        Some(&crate::i18n::t("company.lead")),
        |ui| {
            let button = ui.add_enabled_ui(save_on, |ui| {
                button_icon(
                    ui,
                    Some(Icon::Save),
                    &crate::i18n::lit("Save"),
                    Some("Ctrl+A"),
                    ButtonKind::Primary,
                )
            });
            clicks.save = button.inner.clicked();
            let label = crate::i18n::t("lan.title");
            let link = Some(Icon::Link);
            if button_icon(ui, link, &label, Some("Alt+S"), ButtonKind::Secondary).clicked() {
                clicks.opened = Some(Opened::Computers);
            }
            let label = crate::i18n::t("invoice_print.title");
            if button_icon(
                ui,
                Some(Icon::File),
                &label,
                Some("Alt+I"),
                ButtonKind::Secondary,
            )
            .clicked()
            {
                clicks.opened = Some(Opened::Printing);
            }
            let label = crate::i18n::t("gstins.title");
            if button_icon(
                ui,
                Some(Icon::File),
                &label,
                Some("Alt+N"),
                ButtonKind::Secondary,
            )
            .clicked()
            {
                clicks.opened = Some(Opened::Gstins);
            }
        },
    );
    clicks
}
