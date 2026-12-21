//! GSTINs of the company (mock `SCREENS['gst-registrations']`, round s110): the registrations it
//! holds, another one added, and the vouchers entered before that recorded as one GSTIN's.
//!
//! The product adds one from the company's features, F11, in the GST details: "Create another GST
//! Registration for the Company" (<https://help.tallysolutions.com/set-up-gst-details-in-company/>,
//! read 2026-12-21). So this screen opens from the Company details, which F11 opens here.
//!
//! Which GSTIN a saved voucher belongs to is the user's to say (each registration is a distinct
//! person, CGST Act s.25(4)): the vouchers of the dates typed are counted first, and only what was
//! counted can be recorded. Nothing is filled in from the State, the date or the party.

use egui::{Key, Modifiers};
use ledgerly_api::{Api, ApiError};
use ledgerly_core::{Date, Gstin, Outcome};
use ledgerly_model::{Company, GstRegistration};

use super::form::{REGISTRATIONS, Registration, parse_books_begin, state_from_gstin};
use super::{
    FIELD_GAP_X, FIELD_GAP_Y, company_form, field, field_column, hint, input, line, long_date,
    pick_in_form, read_only, span,
};
use crate::i18n::Tr;
use crate::screens::gstin_choice::gstin_label;
use crate::screens::wire::{Done, Latest};
use crate::shell::{KeyHint, submit};
use crate::ui::button::{ButtonKind, button, button_icon};
use crate::ui::card::card;
use crate::ui::icon::Icon;
use crate::ui::mock_table::{self, Width, panel_title};
use crate::ui::note::{NoteKind, note};
use crate::ui::page_head::page_head;
use crate::ui::pick::PickOption;
use crate::{AppCtx, Screen, ScreenAction};

/// The vouchers that record no GSTIN between two days.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Counted {
    from: Date,
    to: Date,
    count: usize,
}

/// The vouchers recorded as one GSTIN's.
struct Recorded {
    /// How many.
    count: usize,
    /// Those of the dates whose tax is not what the GSTIN's State gives, each with the difference,
    /// or why that could not be read.
    taxed_otherwise: Vec<String>,
}

/// Records `gstin` on the vouchers of `c` that have none, then reads which of them have another
/// tax than its State gives.
fn record_all(api: &mut Api, gstin: &Gstin, c: Counted) -> Result<Recorded, String> {
    let count = plain(api.record_registration_between(gstin, c.from, c.to))?;
    let read = plain(api.vouchers_taxed_otherwise(gstin, c.from, c.to));
    Ok(Recorded {
        count,
        taxed_otherwise: read.unwrap_or_else(|why| vec![why]),
    })
}

/// What the engine answered; an error is why nothing was done.
enum Answer {
    /// How many vouchers of any date record no GSTIN.
    Left(Result<usize, String>),
    /// The GSTIN was added.
    Added(Gstin, Result<(), String>),
    /// The GSTIN was removed.
    Removed(Gstin, Result<(), String>),
    /// The vouchers of the dates typed were counted.
    Counted(Result<Counted, String>),
    /// What was recorded.
    Recorded(Gstin, Result<Recorded, String>),
}

/// The fields of a GSTIN to add.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct NewGstin {
    /// The GSTIN as typed.
    pub gstin: String,
    /// The day it takes effect, as typed.
    pub from: String,
    /// Regular or composition on that day.
    pub registration: Registration,
}

/// The dates and the GSTIN of the vouchers to record.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct OldVouchers {
    /// The first date, as typed.
    pub from: String,
    /// The last date, as typed.
    pub to: String,
    /// The place of the GSTIN chosen in the company's list.
    pub gstin: Option<usize>,
}

/// The GSTINs of the company.
#[derive(Default)]
pub struct GstRegistrationsScreen {
    new: NewGstin,
    old: OldVouchers,
    /// The vouchers of any date that record no GSTIN, once the engine has answered.
    left: Option<usize>,
    counted: Option<Counted>,
    /// The GSTIN the user is asked whether to remove.
    removing: Option<Gstin>,
    call: Latest<Answer>,
    asked: bool,
    /// Esc on typed text asks first.
    typed: crate::ui::leave::Typed,
    notice: Option<(NoteKind, String)>,
}

/// What was clicked.
#[derive(Clone, PartialEq, Eq)]
enum Ask {
    Add,
    Remove(Gstin),
    Count,
    Record,
}

/// `words` as a sentence: a capital first, and a full stop.
fn sentence(words: &str) -> String {
    let mut chars = words.chars();
    chars.next().map_or_else(String::new, |first| {
        format!("{}{}.", first.to_uppercase(), chars.as_str())
    })
}

/// The value of an answer, or its reason in a sentence.
fn plain<T>(answer: Result<Outcome<T>, ApiError>) -> Result<T, String> {
    match answer {
        Ok(Outcome::Value(value)) => Ok(value),
        Ok(Outcome::Unsupported(u)) => Err(sentence(&u.reason)),
        Err(e) => Err(sentence(&e.to_string())),
    }
}

/// How many vouchers of any date record no GSTIN.
fn left(api: &Api) -> Answer {
    Answer::Left(plain(
        api.vouchers_without_registration(Date::MIN, Date::MAX),
    ))
}

fn day(text: &str) -> Result<Date, String> {
    parse_books_begin(text, Date::MIN, Date::MAX)
}

impl OldVouchers {
    /// The dates typed.
    fn dates(&self) -> Result<(Date, Date), String> {
        let (from, to) = (day(&self.from)?, day(&self.to)?);
        if from > to {
            return Err(crate::i18n::t("gstins.dates_order"));
        }
        Ok((from, to))
    }
}

impl GstRegistrationsScreen {
    /// What the last action said, if anything.
    #[must_use]
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_ref().map(|(_, text)| text.as_str())
    }

    /// The fields of the GSTIN to add, to change as typing does.
    pub fn new_mut(&mut self) -> &mut NewGstin {
        &mut self.new
    }

    /// The dates and GSTIN of the old vouchers, to change as typing and picking do.
    pub fn old_mut(&mut self) -> &mut OldVouchers {
        &mut self.old
    }

    /// How many vouchers of any date record no GSTIN, once the engine has answered.
    #[must_use]
    pub fn left(&self) -> Option<usize> {
        self.left
    }

    /// The count of the dates typed; `None` when they were not counted, or changed since.
    #[must_use]
    pub fn counted(&self) -> Option<usize> {
        let dates = self.old.dates().ok()?;
        self.counted
            .filter(|c| (c.from, c.to) == dates)
            .map(|c| c.count)
    }

    /// Adds the GSTIN typed, or says what is wrong with the fields.
    pub fn add(&mut self, ctx: &AppCtx) {
        let (Some(worker), false) = (&ctx.api, self.call.is_pending()) else {
            return;
        };
        let read = Gstin::parse(&self.new.gstin)
            .map_err(|e| crate::screens::masters::view::gstin_message(&e))
            .and_then(|gstin| Ok((gstin, day(&self.new.from)?)));
        let (gstin, from) = match read {
            Ok(read) => read,
            Err(why) => {
                self.notice = Some((NoteKind::Bad, why));
                return;
            }
        };
        let composition = self.new.registration == Registration::Composition;
        self.call.start(worker, move |api| {
            let done = plain(api.add_gst_registration(&gstin, from, composition));
            if done.is_ok() {
                submit::note_changed();
            }
            Answer::Added(gstin, done)
        });
    }

    /// Asks whether to remove `gstin`; [`Self::answer_removal`] takes the answer.
    pub fn ask_removal(&mut self, gstin: &Gstin) {
        if !self.call.is_pending() {
            self.removing = Some(gstin.clone());
        }
    }

    /// The GSTIN the user is asked whether to remove, while the question is on screen.
    #[must_use]
    pub fn removing(&self) -> Option<&Gstin> {
        self.removing.as_ref()
    }

    /// Closes the question; `yes` removes the GSTIN, unless the engine refuses it.
    pub fn answer_removal(&mut self, ctx: &AppCtx, yes: bool) {
        let (Some(gstin), true, Some(worker)) = (self.removing.take(), yes, &ctx.api) else {
            return;
        };
        self.call.start(worker, move |api| {
            let done = plain(api.remove_gst_registration(&gstin));
            if done.is_ok() {
                submit::note_changed();
            }
            Answer::Removed(gstin, done)
        });
    }

    /// Draws the question and reads its keys.
    fn draw_removal(&mut self, ui: &egui::Ui, ctx: &AppCtx) {
        let Some(gstin) = &self.removing else {
            return;
        };
        let pressed = |key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        let (y, n, esc) = (pressed(Key::Y), pressed(Key::N), pressed(Key::Escape));
        let answer = crate::ui::ask::ask(
            ui,
            &crate::i18n::tf("gstins.remove_ask", &[("gstin", &gstin_label(gstin))]),
            &crate::i18n::t("gstins.remove_body"),
            Some((&crate::i18n::t("gstins.remove"), "Y")),
            Some((&crate::i18n::t("gstins.keep"), "N")),
        );
        if n || esc || answer.no {
            self.answer_removal(ctx, false);
        } else if y || answer.yes {
            self.answer_removal(ctx, true);
        }
    }

    /// Counts the vouchers of the dates typed that record no GSTIN.
    pub fn count(&mut self, ctx: &AppCtx) {
        let (Some(worker), false) = (&ctx.api, self.call.is_pending()) else {
            return;
        };
        match self.old.dates() {
            Ok((from, to)) => self.call.start(worker, move |api| {
                let count = plain(api.vouchers_without_registration(from, to));
                Answer::Counted(count.map(|count| Counted { from, to, count }))
            }),
            Err(why) => self.notice = Some((NoteKind::Bad, why)),
        }
    }

    /// Records the GSTIN chosen on the vouchers just counted; nothing while the dates are not
    /// counted, none was found, or no GSTIN is chosen.
    pub fn record(&mut self, ctx: &AppCtx) {
        let (Some(worker), false) = (&ctx.api, self.call.is_pending()) else {
            return;
        };
        let (Some(1..), Some(c)) = (self.counted(), self.counted) else {
            return;
        };
        let Some(gstin) = ctx.books.as_ref().and_then(|b| {
            let held = b.company.registrations.get(self.old.gstin?)?;
            Some(held.gstin.clone())
        }) else {
            self.notice = Some((NoteKind::Bad, crate::i18n::t("gstin_choice.choose")));
            return;
        };
        self.call.start(worker, move |api| {
            let done = record_all(api, &gstin, c);
            if done.is_ok() {
                submit::note_changed();
            }
            Answer::Recorded(gstin, done)
        });
    }

    fn tick(&mut self, ctx: &AppCtx) {
        let done = self.call.poll();
        // The count over all dates is read when the screen opens and after every change.
        let mut again = !self.asked;
        match done {
            None => {}
            Some(Done::Ready(Answer::Left(Ok(count)))) => self.left = Some(count),
            Some(Done::Ready(Answer::Added(gstin, Ok(())))) => {
                self.notice = Some((
                    NoteKind::Ok,
                    crate::i18n::tf("gstins.added", &[("gstin", &gstin_label(&gstin))]),
                ));
                self.new = NewGstin::default();
                self.typed.saved();
                self.counted = None;
                again = true;
            }
            Some(Done::Ready(Answer::Removed(gstin, Ok(())))) => {
                self.notice = Some((
                    NoteKind::Ok,
                    crate::i18n::tf("gstins.removed", &[("gstin", &gstin_label(&gstin))]),
                ));
                // The places in the list have moved.
                self.old.gstin = None;
                self.counted = None;
                again = true;
            }
            Some(Done::Ready(Answer::Counted(Ok(counted)))) => {
                self.counted = Some(counted);
                self.notice = None;
            }
            Some(Done::Ready(Answer::Recorded(gstin, Ok(done)))) => {
                self.notice = Some(recorded_notice(&gstin, &done));
                self.typed.saved();
                self.counted = None;
                again = true;
            }
            Some(Done::Ready(
                Answer::Left(Err(why))
                | Answer::Added(_, Err(why))
                | Answer::Removed(_, Err(why))
                | Answer::Counted(Err(why))
                | Answer::Recorded(_, Err(why)),
            )) => self.notice = Some((NoteKind::Bad, why)),
            Some(Done::Lost) => {
                self.notice = Some((NoteKind::Bad, crate::i18n::t("company.save_lost")));
            }
        }
        if let (true, false, Some(worker)) = (again, self.call.is_pending(), &ctx.api) {
            self.asked = true;
            self.call.start(worker, |api| left(api));
        }
    }

    fn act(&mut self, ctx: &AppCtx, ask: Ask) {
        match ask {
            Ask::Add => self.add(ctx),
            Ask::Remove(gstin) => self.ask_removal(&gstin),
            Ask::Count => self.count(ctx),
            Ask::Record => self.record(ctx),
        }
    }
}

/// What is said after vouchers were recorded: how many, and the first few whose tax is wrong.
fn recorded_notice(gstin: &Gstin, done: &Recorded) -> (NoteKind, String) {
    const LISTED: usize = 5;
    let count = done.count.to_string();
    let words = [("count", count.as_str()), ("gstin", &gstin_label(gstin))];
    let said = crate::i18n::tf("gstins.recorded", &words);
    if done.taxed_otherwise.is_empty() {
        return (NoteKind::Ok, said);
    }
    let all = done.taxed_otherwise.len().to_string();
    let shown: Vec<&str> = done
        .taxed_otherwise
        .iter()
        .take(LISTED)
        .map(String::as_str)
        .collect();
    let words = [("count", all.as_str()), ("list", &shown.join("; "))];
    let wrong = crate::i18n::tf("gstins.taxed_otherwise", &words);
    (NoteKind::Warn, format!("{said} {wrong}"))
}

/// The type of a registration, with the day a recorded change gives it.
fn type_text(r: &GstRegistration) -> String {
    let label = if r.latest_composition() {
        Registration::Composition.label()
    } else {
        Registration::Regular.label()
    };
    r.type_changes.last().map_or_else(
        || label.clone(),
        |change| {
            let day = long_date(change.from);
            crate::i18n::tf("gstins.type_from", &[("type", &label), ("date", &day)])
        },
    )
}

/// The company's GSTINs, and a button to remove each but the first.
fn draw_held(ui: &mut egui::Ui, company: &Company, busy: bool) -> Option<Ask> {
    let heads = [
        "GSTIN".to_owned(),
        crate::i18n::t("masters.field.state"),
        crate::i18n::t("gstins.from"),
        crate::i18n::t("setup.field.registration"),
    ];
    let heads: Vec<&str> = heads.iter().map(String::as_str).collect();
    let rows = company
        .registrations
        .iter()
        .map(|r| {
            vec![
                mock_table::text(r.gstin.as_str()),
                mock_table::text(r.state.name()),
                mock_table::text_owned(long_date(r.effective_from)),
                mock_table::text_owned(type_text(r)),
            ]
        })
        .collect();
    let widths = [Width::Fixed(200.0), Width::Rest, Width::Rest, Width::Rest];
    mock_table::table(ui, &widths, Some(&heads), rows);
    let mut ask = None;
    if company.registrations.len() > 1 {
        ui.add_space(FIELD_GAP_Y);
        ui.horizontal_wrapped(|ui| {
            for r in company.registrations.iter().skip(1) {
                let words = [("gstin", r.gstin.as_str())];
                let label = crate::i18n::tf("gstins.remove_one", &words);
                ui.add_enabled_ui(!busy, |ui| {
                    if button(ui, &label, None, ButtonKind::Secondary).clicked() {
                        // The question's keys must not be typed into a field.
                        ui.memory_mut(egui::Memory::stop_text_input);
                        ask = Some(Ask::Remove(r.gstin.clone()));
                    }
                });
            }
        });
    }
    ask
}

/// A one-line field of the form.
fn text_field(ui: &mut egui::Ui, width: f32, name: &str, value: &mut String, blank: &str) {
    field(ui, width, name, |ui, w| {
        let r = crate::ui::a11y::text_edit(
            ui,
            name,
            input(value).hint_text(blank.to_owned()).desired_width(w),
        );
        line(ui, &r);
    });
}

/// The fields of another GSTIN and the button that adds it.
fn draw_new(ui: &mut egui::Ui, new: &mut NewGstin, busy: bool) -> Option<Ask> {
    panel_title(ui, None, &crate::i18n::t("gstins.add_title"));
    ui.add_space(FIELD_GAP_Y);
    let col = field_column(ui);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = FIELD_GAP_X;
        text_field(ui, col, "GSTIN", &mut new.gstin, "");
        field(
            ui,
            col,
            &crate::i18n::t("masters.field.state"),
            |ui, _| match state_from_gstin(&new.gstin) {
                Some(state) => read_only(ui, state.name()),
                None => hint(ui, &crate::i18n::t("gstins.state_hint")),
            },
        );
        let name = crate::i18n::t("gstins.from");
        text_field(ui, col, &name, &mut new.from, "1 Apr 2026");
        let name = crate::i18n::t("setup.field.registration");
        field(ui, col, &name, |ui, w| {
            let mut chosen = Some(new.registration);
            pick_in_form(
                ui,
                "gst-registrations-type",
                "setup.field.registration",
                w,
                &mut chosen,
                &REGISTRATIONS.map(|r| PickOption::new(r, r.label())),
            );
            new.registration = chosen.unwrap_or(new.registration);
        });
    });
    ui.add_space(FIELD_GAP_Y);
    hint(ui, &crate::i18n::t("gstins.add_hint"));
    ui.add_space(FIELD_GAP_Y);
    let ready = !busy && !new.gstin.trim().is_empty();
    let add = ui.add_enabled_ui(ready, |ui| {
        let label = crate::i18n::t("gstins.add");
        let plus = Some(Icon::Plus);
        button_icon(ui, plus, &label, Some("Ctrl+A"), ButtonKind::Primary)
    });
    add.inner.clicked().then_some(Ask::Add)
}

/// The dates and GSTIN of the vouchers entered before there were several, with the two buttons.
fn draw_old(
    ui: &mut egui::Ui,
    old: &mut OldVouchers,
    company: &Company,
    (left, counted): (usize, Option<usize>),
    busy: bool,
) -> Option<Ask> {
    panel_title(ui, None, &crate::i18n::t("gstins.old_title"));
    ui.add_space(FIELD_GAP_Y);
    let total = left.to_string();
    let words = crate::i18n::tf("gstins.old_left", &[("count", &total)]);
    hint(ui, &words);
    ui.add_space(FIELD_GAP_Y);
    let col = field_column(ui);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = FIELD_GAP_X;
        let name = crate::i18n::t("gstins.old_from");
        text_field(ui, col, &name, &mut old.from, "1 Apr 2026");
        let name = crate::i18n::t("gstins.old_to");
        text_field(ui, col, &name, &mut old.to, "31 Mar 2027");
        let name = crate::i18n::t("gstin_choice.label");
        field(ui, span(col, 2), &name, |ui, w| {
            let options: Vec<PickOption<usize>> = company
                .registrations
                .iter()
                .enumerate()
                .map(|(place, r)| PickOption::new(place, gstin_label(&r.gstin)))
                .collect();
            crate::ui::pick::pick(
                ui,
                company_form(),
                egui::Id::unique("gst-registrations-gstin"),
                &name,
                w,
                &mut old.gstin,
                &options,
                &crate::i18n::t("gstin_choice.choose"),
            );
        });
    });
    ui.add_space(FIELD_GAP_Y);
    if let Some(count) = counted {
        let count = count.to_string();
        let words = crate::i18n::tf("gstins.old_counted", &[("count", &count)]);
        note(ui, NoteKind::Info, &words);
        ui.add_space(FIELD_GAP_Y);
    }
    let mut ask = None;
    ui.horizontal(|ui| {
        ui.add_enabled_ui(!busy, |ui| {
            let label = crate::i18n::t("gstins.count");
            if button(ui, &label, Some("Alt+N"), ButtonKind::Secondary).clicked() {
                ask = Some(Ask::Count);
            }
        });
        let ready = !busy && old.gstin.is_some() && counted.is_some_and(|count| count > 0);
        ui.add_enabled_ui(ready, |ui| {
            let label = crate::i18n::t("gstins.record");
            if button(ui, &label, Some("Alt+R"), ButtonKind::Primary).clicked() {
                ask = Some(Ask::Record);
            }
        });
    });
    ask
}

impl Screen for GstRegistrationsScreen {
    fn title(&self, tr: &Tr) -> String {
        tr.t("gstins.title")
    }

    fn keys(&self, tr: &Tr) -> Vec<KeyHint> {
        let mut hints = vec![
            KeyHint::new("Tab", tr.t("setup.key.next_field")),
            KeyHint::new("Ctrl+A", tr.t("gstins.add")),
        ];
        if matches!(self.left, Some(1..)) {
            hints.push(KeyHint::new("Alt+N", tr.t("gstins.count")));
            hints.push(KeyHint::new("Alt+R", tr.t("gstins.record")));
        }
        hints
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut AppCtx) -> ScreenAction {
        self.tick(ctx);
        // The question about a removal has Esc for itself. The guard is not told whether the fields
        // differ: they do not yet in the frame of the first edit, which would go uncounted.
        let asking = self.removing.is_some();
        if !asking {
            self.typed.guard(ui, true);
        }
        self.draw_removal(ui, ctx);
        let old = !asking && matches!(self.left, Some(1..));
        let (press, count, record) = ui.input_mut(|i| {
            (
                !asking && i.consume_key(Modifiers::COMMAND, Key::A),
                old && i.consume_key(Modifiers::ALT, Key::N),
                old && i.consume_key(Modifiers::ALT, Key::R),
            )
        });
        // Enter past the last field stays there: a button acts.
        let _last = crate::ui::form::keys(ui, company_form());
        page_head(
            ui,
            &crate::i18n::t("gstins.title"),
            Some(&crate::i18n::t("gstins.lead")),
            |_| {},
        );
        if let Some((kind, text)) = &self.notice {
            note(ui, *kind, text);
            ui.add_space(FIELD_GAP_Y);
        }
        let Some(company) = ctx.books.as_ref().map(|b| &b.company) else {
            ui.label(crate::i18n::t("company.none"));
            return ScreenAction::Stay;
        };
        if company.registrations.is_empty() {
            ui.label(crate::i18n::t("gstins.none"));
            return ScreenAction::Stay;
        }
        let busy = self.call.is_pending();
        let counted = self.counted();
        let mut ask = if press && !self.new.gstin.trim().is_empty() {
            Some(Ask::Add)
        } else if count {
            Some(Ask::Count)
        } else {
            record.then_some(Ask::Record)
        };
        egui::ScrollArea::vertical().show(ui, |ui| {
            card(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ask = draw_held(ui, company, busy).or(ask.take());
            });
            ui.add_space(FIELD_GAP_Y);
            card(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ask = draw_new(ui, &mut self.new, busy).or(ask.take());
            });
            if let Some(left @ 1..) = self.left {
                ui.add_space(FIELD_GAP_Y);
                card(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ask =
                        draw_old(ui, &mut self.old, company, (left, counted), busy).or(ask.take());
                });
            }
        });
        if let Some(ask) = ask {
            self.act(ctx, ask);
        }
        ScreenAction::Stay
    }
}
