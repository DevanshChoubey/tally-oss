//! Invoice printing (mock `SCREENS['invoice-printing']`, round s110): what the open company prints
//! on its invoices besides the figures. Every field is blank until somebody sets it, and a blank
//! field prints nothing. The engine checks each one; its reason is shown and nothing is saved.

use std::path::PathBuf;

use egui::{Key, Modifiers};
use ledgerly_api::{Api, InvoiceSettings, Logo, invoice_banks};
use ledgerly_core::Outcome;
use ledgerly_model::Books;

use super::{FIELD_GAP_X, FIELD_GAP_Y, company_form, field, field_column, input, line, span};
use crate::i18n::Tr;
use crate::screens::wire::{Done, Latest};
use crate::shell::KeyHint;
use crate::shell::submit::save_opened;
use crate::theme::{TEXT_INPUT, TEXT_META};
use crate::ui::button::{ButtonKind, button, button_icon};
use crate::ui::card::card;
use crate::ui::icon::Icon;
use crate::ui::note::{NoteKind, note};
use crate::ui::page_head::page_head;
use crate::ui::pick::PickOption;
use crate::ui::{para, skeleton, tokens};
use crate::{AppCtx, Screen, ScreenAction};

/// The box the logo is shown in, in points: the largest it prints.
const LOGO_BOX: egui::Vec2 = egui::vec2(140.0, 50.0);

/// What the engine has: the settings and the logo.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Stored {
    settings: InvoiceSettings,
    /// The logo, none, or why the stored one cannot be used.
    logo: Result<Option<Logo>, String>,
}

/// What the engine answered; an error is why nothing was read or saved.
enum Answer {
    /// What is in force.
    Read(Result<Stored, String>),
    /// What is in force after the fields were saved.
    Saved(Result<Stored, String>),
    /// What is in force after the logo was chosen or removed: the fields keep what was typed.
    Logo(Result<Stored, String>),
}

/// The Invoice printing screen.
#[derive(Default)]
pub struct InvoicePrintingScreen {
    /// What is in force, once read.
    stored: Option<Stored>,
    /// The settings as the fields hold them.
    draft: InvoiceSettings,
    /// Esc on typed text asks first.
    typed: crate::ui::leave::Typed,
    /// The settings the fields were filled from.
    opened: InvoiceSettings,
    call: Latest<Answer>,
    asked: bool,
    notice: Option<(NoteKind, String)>,
}

/// What was asked in the logo row.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LogoAsk {
    Choose,
    Remove,
}

/// `words` as a sentence: a capital first, and a full stop.
fn sentence(words: &str) -> String {
    let mut chars = words.chars();
    chars.next().map_or_else(String::new, |first| {
        format!("{}{}.", first.to_uppercase(), chars.as_str())
    })
}

/// What is in force.
fn read(api: &Api) -> Result<Stored, String> {
    Ok(Stored {
        settings: api.invoice_settings().map_err(|e| e.to_string())?,
        logo: match api.invoice_logo().map_err(|e| e.to_string())? {
            Outcome::Value(logo) => Ok(logo),
            Outcome::Unsupported(u) => Err(sentence(&u.reason)),
        },
    })
}

/// What is in force after a change, or why the engine refused it.
fn after(api: &Api, change: Result<Outcome<()>, ledgerly_api::ApiError>) -> Result<Stored, String> {
    match change {
        Ok(Outcome::Value(())) => read(api),
        Ok(Outcome::Unsupported(u)) => Err(sentence(&u.reason)),
        Err(e) => Err(e.to_string()),
    }
}

impl InvoicePrintingScreen {
    /// What the last save said, if anything.
    #[must_use]
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_ref().map(|(_, text)| text.as_str())
    }

    /// The fields, to change as typing does; `None` until the settings are read.
    pub fn draft_mut(&mut self) -> Option<&mut InvoiceSettings> {
        self.stored.is_some().then_some(&mut self.draft)
    }

    /// Whether the fields differ from what is stored.
    fn changed(&self) -> bool {
        self.stored
            .as_ref()
            .is_some_and(|s| s.settings != self.draft)
    }

    /// Sends the fields to the engine.
    pub fn save(&mut self, ctx: &AppCtx) {
        let (Some(worker), false) = (&ctx.api, self.call.is_pending()) else {
            return;
        };
        let (opened, new) = (self.opened.clone(), self.draft.clone());
        self.call.start(worker, move |api| {
            let done = save_opened(
                api,
                "invoice_print.title",
                &opened,
                Api::invoice_settings,
                |api| api.set_invoice_settings(&new),
            );
            Answer::Saved(done.and_then(|done| after(api, Ok(done))))
        });
    }

    /// The logo in force, once read.
    #[must_use]
    pub fn logo(&self) -> Option<&Logo> {
        self.stored.as_ref()?.logo.as_ref().ok()?.as_ref()
    }

    /// Stores the PNG file at `path` as the logo, or takes the logo away with `None`. What is
    /// typed in the fields stays, unsaved.
    pub fn set_logo(&mut self, ctx: &AppCtx, path: Option<PathBuf>) {
        let (Some(worker), false) = (&ctx.api, self.call.is_pending()) else {
            return;
        };
        self.call.start(worker, move |api| {
            let done = match &path {
                Some(path) => api.set_invoice_logo_file(path),
                None => api.set_invoice_logo(None),
            };
            Answer::Logo(after(api, done))
        });
    }

    fn ask_logo(&mut self, ctx: &AppCtx, ask: LogoAsk) {
        match ask {
            LogoAsk::Choose => {
                let title = crate::i18n::t("invoice_print.logo.choose");
                if let Some(path) = crate::ui::dialogs::open_file(&title, &[("PNG", &["png"])]) {
                    self.set_logo(ctx, Some(path));
                }
            }
            LogoAsk::Remove => self.set_logo(ctx, None),
        }
    }

    fn tick(&mut self, ctx: &AppCtx) {
        if let (false, Some(worker)) = (self.asked, &ctx.api) {
            self.asked = true;
            self.call.start(worker, |api| Answer::Read(read(api)));
        }
        let bad = |why| Some((NoteKind::Bad, why));
        let ok = |key: &str| Some((NoteKind::Ok, crate::i18n::t(key)));
        match self.call.poll() {
            None => {}
            Some(Done::Ready(Answer::Read(Ok(s)))) => {
                self.draft = s.settings.clone();
                self.opened = s.settings.clone();
                self.stored = Some(s);
            }
            Some(Done::Ready(Answer::Saved(Ok(s)))) => {
                self.draft = s.settings.clone();
                self.opened = s.settings.clone();
                self.stored = Some(s);
                self.typed.saved();
                self.notice = ok("invoice_print.saved");
            }
            Some(Done::Ready(Answer::Logo(Ok(s)))) => {
                self.notice = ok(if matches!(s.logo, Ok(None)) {
                    "invoice_print.logo.removed"
                } else {
                    "invoice_print.logo.saved"
                });
                self.stored = Some(s);
            }
            Some(Done::Ready(
                Answer::Read(Err(why)) | Answer::Saved(Err(why)) | Answer::Logo(Err(why)),
            )) => {
                self.notice = bad(why);
            }
            Some(Done::Lost) => self.notice = bad(crate::i18n::t("invoice_print.lost")),
        }
    }
}

/// The muted words under a field.
fn hint(ui: &mut egui::Ui, key: &str) {
    let ink = tokens(ui).text_2;
    para(ui, &crate::i18n::t(key), TEXT_META, ink);
}

/// The terms or declaration.
fn draw_terms(ui: &mut egui::Ui, terms: &mut String) {
    let name = crate::i18n::t("invoice_print.terms");
    let width = ui.available_width();
    field(ui, width, &name, |ui, w| {
        // Enter starts a new line here; Tab moves on.
        let r = ui.add(
            egui::TextEdit::multiline(terms)
                .margin(egui::Margin::symmetric(10, 7))
                .font(egui::FontId::proportional(TEXT_INPUT))
                .desired_rows(4)
                .desired_width(w),
        );
        crate::ui::a11y::name(ui, &r, egui::accesskit::Role::MultilineTextInput, &name);
        hint(ui, "invoice_print.terms_hint");
    });
}

/// The bank account to pay into and the signatory line, side by side.
fn draw_bank_and_signatory(ui: &mut egui::Ui, draft: &mut InvoiceSettings, books: Option<&Books>) {
    let col = field_column(ui);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = FIELD_GAP_X;
        let name = crate::i18n::t("invoice_print.bank");
        field(ui, span(col, 2), &name, |ui, w| {
            let mut options = vec![PickOption::new(
                None,
                crate::i18n::t("invoice_print.bank.none"),
            )];
            let banks = books.map_or_default(invoice_banks);
            options.extend(
                banks
                    .iter()
                    .map(|(id, name)| PickOption::new(Some(*id), name)),
            );
            let mut chosen = Some(draft.bank);
            crate::ui::pick::pick(
                ui,
                company_form(),
                egui::Id::unique("invoice-printing-bank"),
                &name,
                w,
                &mut chosen,
                &options,
                &crate::i18n::t("invoice_print.bank.missing"),
            );
            draft.bank = chosen.unwrap_or(draft.bank);
            hint(ui, "invoice_print.bank_hint");
        });
        let name = crate::i18n::t("invoice_print.signatory");
        field(ui, span(col, 2), &name, |ui, w| {
            let r =
                crate::ui::a11y::text_edit(ui, &name, input(&mut draft.signatory).desired_width(w));
            line(ui, &r);
            hint(ui, "invoice_print.signatory_hint");
        });
    });
}

/// The logo in force, with the buttons that choose another and take it away.
fn draw_logo(ui: &mut egui::Ui, stored: &Stored, busy: bool) -> Option<LogoAsk> {
    let t = tokens(ui);
    let mut ask = None;
    let name = crate::i18n::t("invoice_print.logo");
    let width = ui.available_width();
    field(ui, width, &name, |ui, _| {
        match &stored.logo {
            Ok(Some(logo)) => {
                let (rect, response) = ui.allocate_exact_size(LOGO_BOX, egui::Sense::hover());
                crate::ui::a11y::name(ui, &response, egui::accesskit::Role::Image, &name);
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, 0.0, egui::Color32::WHITE);
                crate::screens::print_preview::draw_logo(&painter, logo, fitted(logo, rect));
                let words = crate::i18n::tf(
                    "invoice_print.logo.size",
                    &[
                        ("width", &logo.width().to_string()),
                        ("height", &logo.height().to_string()),
                    ],
                );
                para(ui, &words, TEXT_META, t.text_2);
            }
            Ok(None) => {
                para(
                    ui,
                    &crate::i18n::t("invoice_print.logo.none"),
                    TEXT_META,
                    t.text_2,
                );
            }
            Err(why) => {
                para(ui, why, TEXT_META, t.bad);
            }
        }
        ui.add_enabled_ui(!busy, |ui| {
            ui.horizontal(|ui| {
                let choose = crate::i18n::t("invoice_print.logo.choose");
                if button(ui, &choose, None, ButtonKind::Secondary).clicked() {
                    ask = Some(LogoAsk::Choose);
                }
                let remove = crate::i18n::t("invoice_print.logo.remove");
                if !matches!(stored.logo, Ok(None))
                    && button(ui, &remove, None, ButtonKind::Secondary).clicked()
                {
                    ask = Some(LogoAsk::Remove);
                }
            });
        });
        hint(ui, "invoice_print.logo_hint");
    });
    ask
}

/// The largest rectangle at the top left of `room` that keeps the shape of `logo`.
fn fitted(logo: &Logo, room: egui::Rect) -> egui::Rect {
    let points = |v: u32| f32::from(u16::try_from(v).unwrap_or(u16::MAX)).max(1.0);
    let size = egui::vec2(points(logo.width()), points(logo.height()));
    let scale = (room.width() / size.x).min(room.height() / size.y);
    egui::Rect::from_min_size(room.min, size * scale)
}

impl Screen for InvoicePrintingScreen {
    fn title(&self, tr: &Tr) -> String {
        tr.t("invoice_print.title")
    }

    fn keys(&self, tr: &Tr) -> Vec<KeyHint> {
        vec![
            KeyHint::new("Tab", tr.t("setup.key.next_field")),
            KeyHint::new("Ctrl+A", tr.lit("Save")),
        ]
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut AppCtx) -> ScreenAction {
        self.tick(ctx);
        // Not `changed()`: it is false in the frame of the first edit, which would go uncounted.
        self.typed.guard(ui, self.stored.is_some());
        let title = crate::i18n::t("invoice_print.title");
        let press = ui.input_mut(|i| {
            i.consume_key(Modifiers::COMMAND, Key::A) || i.consume_key(Modifiers::COMMAND, Key::S)
        });
        // Enter past the last field stays there: Ctrl+A saves.
        let _last = crate::ui::form::keys(ui, company_form());
        let can_save = self.changed() && !self.call.is_pending();
        let mut save = press && can_save;
        page_head(
            ui,
            &title,
            Some(&crate::i18n::t("invoice_print.lead")),
            |ui| {
                let button = ui.add_enabled_ui(can_save, |ui| {
                    let label = crate::i18n::lit("Save");
                    let save = Some(Icon::Save);
                    button_icon(ui, save, &label, Some("Ctrl+A"), ButtonKind::Primary)
                });
                save |= button.inner.clicked();
            },
        );
        if let Some((kind, text)) = &self.notice {
            note(ui, *kind, text);
            ui.add_space(FIELD_GAP_Y);
        }
        if ctx.api.is_none() {
            ui.label(crate::i18n::t("company.none"));
            return ScreenAction::Stay;
        }
        let Some(stored) = &self.stored else {
            if self.call.is_pending() {
                card(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    skeleton::form(ui, &skeleton::loading(&title), 3, 2);
                });
            }
            return ScreenAction::Stay;
        };
        let busy = self.call.is_pending();
        let draft = &mut self.draft;
        let mut ask = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            card(ui, |ui| {
                ui.set_min_width(ui.available_width());
                draw_bank_and_signatory(ui, draft, ctx.books.as_ref());
                ui.add_space(FIELD_GAP_Y);
                draw_terms(ui, &mut draft.terms);
                ui.add_space(FIELD_GAP_Y);
                crate::screens::print_preview::switch_row(
                    ui,
                    &mut draft.declaration,
                    &crate::i18n::t("invoice_print.declaration"),
                );
                hint(ui, "invoice_print.declaration_hint");
            });
            ui.add_space(FIELD_GAP_Y);
            card(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ask = draw_logo(ui, stored, busy);
            });
        });
        if let Some(ask) = ask {
            self.ask_logo(ctx, ask);
        }
        if save {
            self.save(ctx);
        }
        ScreenAction::Stay
    }
}
