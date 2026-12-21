//! Invoice printing (mock `SCREENS['invoice-printing']`, round s110): what the open company prints
//! on its invoices besides the figures. Every field is blank until somebody sets it, and a blank
//! field prints nothing. The engine checks each one; its reason is shown and nothing is saved.

use egui::{Key, Modifiers};
use ledgerly_api::{Api, InvoiceSettings};
use ledgerly_core::Outcome;

use super::{FIELD_GAP_Y, company_form, field};
use crate::i18n::Tr;
use crate::screens::wire::{Done, Latest};
use crate::shell::KeyHint;
use crate::theme::{TEXT_INPUT, TEXT_META};
use crate::ui::button::{ButtonKind, button_icon};
use crate::ui::card::card;
use crate::ui::icon::Icon;
use crate::ui::note::{NoteKind, note};
use crate::ui::page_head::page_head;
use crate::ui::{para, skeleton, tokens};
use crate::{AppCtx, Screen, ScreenAction};

/// What the engine answered.
enum Answer {
    /// The settings in force, or why they cannot be read.
    Read(Result<InvoiceSettings, String>),
    /// The settings in force after a save, or why it was refused.
    Saved(Result<InvoiceSettings, String>),
}

/// The Invoice printing screen.
#[derive(Default)]
pub struct InvoicePrintingScreen {
    /// The settings in force, once read.
    stored: Option<InvoiceSettings>,
    /// The settings as the fields hold them.
    draft: InvoiceSettings,
    call: Latest<Answer>,
    asked: bool,
    notice: Option<(NoteKind, String)>,
}

/// `words` as a sentence: a capital first, and a full stop.
fn sentence(words: &str) -> String {
    let mut chars = words.chars();
    chars.next().map_or_else(String::new, |first| {
        format!("{}{}.", first.to_uppercase(), chars.as_str())
    })
}

/// The settings in force.
fn read(api: &Api) -> Result<InvoiceSettings, String> {
    api.invoice_settings().map_err(|e| e.to_string())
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
        self.stored.as_ref().is_some_and(|s| *s != self.draft)
    }

    /// Sends the fields to the engine.
    pub fn save(&mut self, ctx: &AppCtx) {
        let (Some(worker), false) = (&ctx.api, self.call.is_pending()) else {
            return;
        };
        let new = self.draft.clone();
        self.call.start(worker, move |api| {
            Answer::Saved(match api.set_invoice_settings(&new) {
                Ok(Outcome::Value(())) => read(api),
                Ok(Outcome::Unsupported(u)) => Err(sentence(&u.reason)),
                Err(e) => Err(e.to_string()),
            })
        });
    }

    fn take(&mut self, settings: InvoiceSettings) {
        self.draft = settings.clone();
        self.stored = Some(settings);
    }

    fn tick(&mut self, ctx: &AppCtx) {
        if let (false, Some(worker)) = (self.asked, &ctx.api) {
            self.asked = true;
            self.call.start(worker, |api| Answer::Read(read(api)));
        }
        let bad = |why| Some((NoteKind::Bad, why));
        match self.call.poll() {
            None => {}
            Some(Done::Ready(Answer::Read(Ok(s)))) => self.take(s),
            Some(Done::Ready(Answer::Saved(Ok(s)))) => {
                self.take(s);
                self.notice = Some((NoteKind::Ok, crate::i18n::t("invoice_print.saved")));
            }
            Some(Done::Ready(Answer::Read(Err(why)) | Answer::Saved(Err(why)))) => {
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
        if self.stored.is_none() {
            if self.call.is_pending() {
                card(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    skeleton::form(ui, &skeleton::loading(&title), 2, 1);
                });
            }
            return ScreenAction::Stay;
        }
        egui::ScrollArea::vertical().show(ui, |ui| {
            card(ui, |ui| {
                ui.set_min_width(ui.available_width());
                draw_terms(ui, &mut self.draft.terms);
            });
        });
        if save {
            self.save(ctx);
        }
        ScreenAction::Stay
    }
}
