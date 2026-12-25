//! Drawing the TDS screen's tabs, as the mock's `tds.*` states lay them out.

#![allow(clippy::float_arithmetic, reason = "layout in points")]

use egui::{Align, Align2, Layout, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::deposit::LateDeposit;
use ledgerly_api::tds::masters::ReceiptCollection;
use ledgerly_api::tds::payment::PendingDeduction;
use ledgerly_api::tds::reports::{OutstandingRow, ReturnData, SalaryOutstanding};
use ledgerly_api::tds::rules::statement::GovernmentCategory;
use ledgerly_api::tds::rules::{
    DeducteeType, DeductorOffice, DeductorStatus, NonResidentAnswers, NonResidentIncome, Regime,
    SurchargeBand,
};
use ledgerly_api::tds::untaxed::UntaxedSum;
use ledgerly_core::{Date, DrCr, Outcome, Paise};

use super::fetch::{AgeKind, RoleKind, RolePick, TdsData, year_label, year_of};
use super::{Cmd, Listed, TdsFeed, TdsScreen, TdsTab, natures};
use crate::i18n::Tr;
use crate::screens::home::draw::{split, split_from, title};
use crate::screens::voucher_sheet::{InputSpec, Look, input};
use crate::screens::wire::unsupported_text;
use crate::theme::{RADIUS_S, RADIUS_XS, SPACE_3, TEXT_BODY, TEXT_META, border_width};
use crate::ui::button::{ButtonKind, button};
use crate::ui::card::{card, card_flush};
use crate::ui::keycap::keycap;
use crate::ui::mock_table::{self, Cell, Width};
use crate::ui::note::{NoteKind, note, note_with_icon};
use crate::ui::table::{CELL_PAD_X, T_TOTAL_HEIGHT, paint_engine_tag, paint_total_rules};
use crate::ui::{bold_font, kind, para, para_text, tokens};

/// What a figure the engine did not work out shows; the reason is listed with it.
const DASH: &str = "\u{2014}";

/// The outstandings table's columns (mock `tds.outstandings`).
const OUT_WIDTHS: [Width; 8] = [
    Width::Fixed(54.0),
    Width::Fixed(74.0),
    Width::Rest,
    Width::Fixed(74.0),
    Width::Fixed(86.0),
    Width::Fixed(86.0),
    Width::Fixed(54.0),
    Width::Fixed(91.0),
];

/// The width [`OUT_WIDTHS`] needs with a party name of 90 points: 54 + 74 + 90 + 74 + 86 + 86 +
/// 54 + 91.
const OUT_LEAST: f32 = 609.0;

/// A cell of right-aligned text in `color` (`td.num`).
fn num<'a>(value: String, color: egui::Color32) -> Cell<'a> {
    Box::new(move |ui| {
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            ui.label(para_text(&value, TEXT_BODY, color));
        });
    })
}

/// A cell of right-aligned body text.
fn num_text<'a>(value: String) -> Cell<'a> {
    Box::new(move |ui| {
        let t = tokens(ui);
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            ui.label(para_text(&value, TEXT_BODY, t.text));
        });
    })
}

fn amount(p: Paise) -> String {
    crate::ui::format::amount(p)
}

fn day(d: Date, tr: &Tr) -> String {
    crate::ui::format::date_in(d, tr)
}

/// A bulleted list in secondary ink (the mock's `ul.t2`).
fn bullets(ui: &mut Ui, lines: &[String]) {
    let t = tokens(ui);
    for (i, line) in lines.iter().enumerate() {
        if i > 0 {
            ui.add_space(6.0);
        }
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(6.0);
            ui.label(RichText::new("\u{2022}").size(TEXT_BODY).color(t.text_2));
            ui.add_space(8.0);
            ui.add(
                egui::Label::new(RichText::new(line.as_str()).size(TEXT_BODY).color(t.text_2))
                    .wrap(),
            );
        });
    }
}

/// A caption over a field (`.fld label`).
fn caption(ui: &mut Ui, text: &str) {
    let t = tokens(ui);
    ui.label(para_text(text, TEXT_META, t.text_2));
}

/// The resident form of a regime: Form 26Q under the 1961 Act, Form 140 under the 2025 Act.
const fn resident_form(regime: Regime) -> &'static str {
    match regime {
        Regime::Act1961 => "Form 26Q",
        Regime::Act2025 => "Form 140",
    }
}

/// A labelled one-line input.
fn field(ui: &mut Ui, label: &str, id: &str, value: &mut String, hint: &str) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        caption(ui, label);
        let response = input(
            ui,
            value,
            &InputSpec {
                id: egui::Id::unique(("tds-field", id)),
                hint,
                look: Look::Boxed,
                numeric: false,
                invalid: false,
                bad_ink: false,
                width: None,
            },
        );
        // A screen reader (and a scripted click) finds the field by its label.
        crate::ui::a11y::name(ui, &response, egui::Role::TextInput, label);
    });
}

/// A labelled multi-line input, one line of text per line of the value.
fn area(ui: &mut Ui, label: &str, id: &str, value: &mut String, hint: &str) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        caption(ui, label);
        let response = ui.add(
            egui::TextEdit::multiline(value)
                .id(egui::Id::unique(("tds-area", id)))
                .font(egui::FontId::proportional(TEXT_BODY))
                .desired_rows(2)
                .desired_width(ui.available_width()),
        );
        crate::ui::a11y::name(
            ui,
            &response,
            egui::accesskit::Role::MultilineTextInput,
            label,
        );
        if !hint.is_empty() {
            para(ui, hint, TEXT_META, tokens(ui).text_3);
        }
    });
}

/// The ledger, interest and fee of what a challan deposits beside the tax, in a row of three
/// (round s110). `id` tells the payment form's fields from the challan form's.
fn deposit_fields(ui: &mut Ui, tr: &Tr, id: &str, form: &mut super::DepositForm) {
    let ink = tokens(ui).text_3;
    let third = (ui.available_width() - 24.0) / 3.0;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        for (key, name, value) in [
            ("tds.dep.ledger", "dep-ledger", &mut form.ledger),
            ("tds.dep.interest", "dep-interest", &mut form.interest),
            ("tds.dep.fee", "dep-fee", &mut form.fee),
        ] {
            ui.allocate_ui_with_layout(vec2(third, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(third);
                field(ui, &tr.t(key), &format!("{id}-{name}"), value, "");
            });
        }
    });
    ui.add_space(4.0);
    para(ui, &tr.t("tds.dep.hint"), TEXT_META, ink);
}

/// What a late payment comes to in interest, in the user's language.
fn late_text(tr: &Tr, late: &LateDeposit) -> String {
    let tax = amount(late.tax);
    match &late.interest {
        Outcome::Unsupported(u) => tr.tf(
            "tds.dep.late_unknown",
            &[("tax", &tax), ("reason", &u.reason)],
        ),
        Outcome::Value(i) if i.from_day == i.by_calendar => tr.tf(
            "tds.dep.late",
            &[("tax", &tax), ("interest", &amount(i.from_day))],
        ),
        Outcome::Value(i) => tr.tf(
            "tds.dep.late_two",
            &[
                ("tax", &tax),
                ("from_day", &amount(i.from_day)),
                ("calendar", &amount(i.by_calendar)),
            ],
        ),
    }
}

/// A caption over a bordered list of choices with the chosen one marked (the mock's `.plist`).
/// Returns the place of a clicked choice.
fn plist(ui: &mut Ui, label: &str, options: &[&str], chosen: usize) -> Option<usize> {
    let mut clicked = None;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        caption(ui, label);
        let t = tokens(ui);
        egui::Frame::new()
            .fill(t.surface)
            .stroke(Stroke::new(border_width(kind(ui)), t.border_strong))
            .corner_radius(RADIUS_S)
            .inner_margin(egui::Margin::same(4))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 2.0;
                // A screen reader hears the options as one radio group named by the caption;
                // the capture tool finds an option inside its list by that name (round s62).
                let group = egui::UiBuilder::new()
                    .accessibility_role(egui::accesskit::Role::RadioGroup)
                    .accessibility_label(label);
                ui.scope_builder(group, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for (i, option) in options.iter().enumerate() {
                        let (rect, response) = ui
                            .allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
                        let on = i == chosen;
                        if on {
                            ui.painter().rect_filled(rect, RADIUS_XS, t.accent_soft);
                        }
                        let (font, ink) = if on {
                            (bold_font(ui, TEXT_BODY), t.accent_ink)
                        } else {
                            (egui::FontId::proportional(TEXT_BODY), t.text)
                        };
                        ui.painter().text(
                            pos2(rect.left() + 8.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            *option,
                            font,
                            ink,
                        );
                        // A screen reader hears each option as a radio button, chosen or not.
                        crate::ui::a11y::name_selected(
                            ui,
                            &response,
                            egui::Role::RadioButton,
                            on,
                            option,
                        );
                        if response.clicked() {
                            clicked = Some(i);
                        }
                    }
                });
            });
    });
    clicked
}

/// Two fields side by side, as the mock's two-column form rows.
fn pair(ui: &mut Ui, left: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) {
    let width = ui.available_width();
    let gap = 12.0;
    let half = (width - gap) / 2.0;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        ui.allocate_ui_with_layout(vec2(half, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(half);
            left(ui);
        });
        ui.allocate_ui_with_layout(vec2(half, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(half);
            right(ui);
        });
    });
}

/// Paints a total line: `label` and the engine tag on the left, `value` right-aligned ending at
/// `right` points from the line's left edge, between the total rules.
pub(crate) fn total_line(ui: &mut Ui, label: &str, value: &str, right: f32) {
    let t = tokens(ui);
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, T_TOTAL_HEIGHT), Sense::hover());
    paint_total_rules(ui, rect);
    let bold = bold_font(ui, TEXT_BODY);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), bold.clone(), t.text);
    let label_w = galley.size().x;
    ui.painter().galley(
        pos2(
            rect.left() + CELL_PAD_X,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        t.text,
    );
    let tag = Rect::from_min_max(
        pos2(rect.left() + CELL_PAD_X + label_w + 6.0, rect.top()),
        rect.max,
    );
    paint_engine_tag(ui, tag, "engine", &bold_font(ui, 11.0));
    ui.painter().text(
        pos2(rect.left() + right - CELL_PAD_X, rect.center().y),
        Align2::RIGHT_CENTER,
        value,
        bold,
        t.text,
    );
}

impl TdsScreen {
    /// Draws the screen and returns what was clicked.
    pub(super) fn draw(&mut self, ui: &mut Ui) -> Vec<Cmd> {
        let mut clicked = Vec::new();
        self.draw_head(ui, &mut clicked);
        if let Some((text, bad)) = &self.notice {
            let kind_of = if *bad { NoteKind::Bad } else { NoteKind::Ok };
            note(ui, kind_of, text);
            ui.add_space(SPACE_3);
        }
        // The form's request reads the feed, so it is taken before the feed is lent to the tabs.
        let request = self.request();
        let feed = std::mem::replace(&mut self.feed, TdsFeed::Loading);
        egui::ScrollArea::vertical()
            .id_salt("tds-body")
            .auto_shrink([false, false])
            .show(ui, |ui| match &feed {
                TdsFeed::Loading => {
                    // The rows are on their way: a table skeleton in the outstandings' card,
                    // never a figure (s28, mock `tds.loading`).
                    card_flush(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        crate::ui::skeleton::table(
                            ui,
                            &crate::ui::skeleton::loading(&self.tr.t("tds.title")),
                            &[
                                crate::ui::skeleton::Col::text(1.0, 0.7),
                                crate::ui::skeleton::Col::text(1.0, 0.6),
                                crate::ui::skeleton::Col::text(2.0, 0.55),
                                crate::ui::skeleton::Col::text(1.0, 0.6),
                                crate::ui::skeleton::Col::figure(1.0, 0.7),
                                crate::ui::skeleton::Col::figure(0.6, 0.5),
                                crate::ui::skeleton::Col::figure(1.0, 0.7),
                                crate::ui::skeleton::Col::text(1.0, 0.6),
                            ],
                            8,
                        );
                    });
                }
                TdsFeed::Failed(text) => {
                    note(ui, NoteKind::Bad, text);
                }
                TdsFeed::NotEnabled { .. } => self.draw_not_enabled(ui, &mut clicked),
                TdsFeed::Ready(data) => match self.tab {
                    TdsTab::Outstandings => self.draw_outstandings(ui, data),
                    TdsTab::Payment => self.draw_payment(ui, data, request, &mut clicked),
                    TdsTab::Return => self.draw_return(ui, data, &mut clicked),
                    TdsTab::Details => self.draw_details(ui, data, &mut clicked),
                    TdsTab::Challans => self.draw_challans(ui, data, &mut clicked),
                },
            });
        self.feed = feed;
        clicked
    }

    fn draw_head(&self, ui: &mut Ui, clicked: &mut Vec<Cmd>) {
        let tr = &self.tr;
        let subtitle = self.subtitle_text(tr);
        crate::ui::page_head::page_head(ui, &tr.t("tds.title"), Some(&subtitle), |ui| {
            if button(
                ui,
                &tr.t("tds.alter"),
                Some("Ctrl+Enter"),
                ButtonKind::Secondary,
            )
            .clicked()
            {
                clicked.push(Cmd::Alter);
            }
            if button(ui, self.tax.label(), Some("T"), ButtonKind::Secondary).clicked() {
                clicked.push(Cmd::Toggle);
            }
        });
        let labels = [
            tr.t("tds.tab.outstandings"),
            tr.t("tds.tab.payment"),
            tr.t("tds.tab.return"),
            tr.t("tds.tab.details"),
            tr.t("tds.tab.challans"),
        ];
        let items: Vec<(&str, &str)> = labels
            .iter()
            .map(String::as_str)
            .zip(["1", "2", "3", "4", "5"])
            .collect();
        let r = crate::ui::tabs::tabs_with_keys(ui, &items, self.tab.index());
        if let Some(tab) = r.clicked.and_then(|i| TdsTab::ALL.get(i)) {
            clicked.push(Cmd::Tab(*tab));
        }
    }

    /// TDS or TCS not set up: the neutral empty state (an icon, one sentence, the action with its
    /// key), never a warning (UX review F-21).
    fn draw_not_enabled(&mut self, ui: &mut Ui, clicked: &mut Vec<Cmd>) {
        let tax = self.tax.label();
        let empty_title = self.tr.tf("tds.off.empty_title", &[("tax", tax)]);
        let empty_text = self.tr.t("tds.off.empty_text");
        let action = self.tr.t("tds.off.empty_action");
        let mut record = false;
        let left = |ui: &mut Ui| {
            card(ui, |ui| {
                record = crate::ui::empty::empty_state_with_icon(
                    ui,
                    Some(crate::ui::icon::Icon::Shield),
                    &empty_title,
                    &empty_text,
                    Some((None, &action, "Ctrl+Enter")),
                );
            });
        };
        if self.tab == TdsTab::Details {
            let mut form_clicks = Vec::new();
            split(ui, left, |ui| self.details_card(ui, None, &mut form_clicks));
            clicked.extend(form_clicks);
            if record {
                clicked.push(Cmd::Alter);
            }
            return;
        }
        let needs = [
            self.tr.t("tds.off.need1"),
            self.tr.t("tds.off.need2"),
            self.tr.tf("tds.off.need3", &[("tax", tax)]),
        ];
        split(ui, left, |ui| {
            card(ui, |ui| {
                title(ui, &self.tr.tf("tds.off.title", &[("tax", tax)]));
                bullets(ui, &needs);
            });
        });
        if record {
            clicked.push(Cmd::Alter);
        }
    }

    #[allow(
        clippy::too_many_lines,
        reason = "the outstandings table and the by-provision card, as the mock lays them out"
    )]
    fn draw_outstandings(&self, ui: &mut Ui, data: &TdsData) {
        let tr = &self.tr;
        let o = match &data.outstandings {
            Outcome::Value(o) => o,
            Outcome::Unsupported(u) => {
                note(ui, NoteKind::Bad, &unsupported_text(u));
                return;
            }
        };
        // Under this the figures would not fit beside the card, so it goes below (round s110).
        split_from(
            ui,
            OUT_LEAST,
            |ui| {
                card_flush(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    let head = [
                        tr.t("tds.col.date"),
                        tr.t("tds.col.voucher"),
                        tr.t("tds.col.party"),
                        tr.t("tds.col.provision"),
                        tr.t("tds.col.deducted"),
                        tr.t("tds.col.pending"),
                        tr.t("tds.col.due"),
                        tr.t("tds.col.days_late"),
                    ];
                    let head: Vec<&str> = head.iter().map(String::as_str).collect();
                    let rows = o.rows.iter().map(|r| self.outstanding_row(ui, r)).collect();
                    let selected = if o.rows.is_empty() { None } else { Some(0) };
                    mock_table::table_rows(ui, &OUT_WIDTHS, Some(&head), rows, selected);
                    let fixed: f32 = [54.0, 74.0, 74.0, 86.0, 86.0, 54.0, 91.0].iter().sum();
                    let party = ui.available_width() - fixed;
                    let right = 54.0 + 74.0 + party + 74.0 + 86.0 + 86.0;
                    let label = tr.tf("tds.total_pending", &[("date", &day(o.as_of, tr))]);
                    total_line(ui, &label, &amount(o.total_pending), right);
                    if o.rows.is_empty() {
                        egui::Frame::new()
                            .inner_margin(egui::Margin::symmetric(16, 10))
                            .show(ui, |ui| {
                                para(
                                    ui,
                                    &tr.t("tds.nothing_pending"),
                                    TEXT_META,
                                    tokens(ui).text_3,
                                );
                            });
                    }
                    if let Some(text) = self.salary_line(&o.salary) {
                        egui::Frame::new()
                            .inner_margin(egui::Margin::symmetric(16, 10))
                            .show(ui, |ui| para(ui, &text, TEXT_META, tokens(ui).text_2));
                    }
                    ui.add_space(8.0);
                });
            },
            |ui| {
                card(ui, |ui| {
                    title(ui, &tr.t("tds.by_provision"));
                    let t = tokens(ui);
                    for (section, pending) in &o.by_section {
                        ui.horizontal(|ui| {
                            ui.label(para_text(section, TEXT_BODY, t.text));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(para_text(&amount(*pending), TEXT_BODY, t.text));
                            });
                        });
                        ui.add_space(4.0);
                        ui.separator();
                    }
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(tr.t("tds.total"))
                                .font(bold_font(ui, TEXT_META))
                                .color(t.text),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(amount(o.total_pending))
                                    .font(bold_font(ui, TEXT_BODY))
                                    .color(t.text),
                            );
                        });
                    });
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        keycap(ui, "2");
                        ui.label(para_text(&tr.t("tds.pays_hint"), TEXT_META, t.text_2));
                    });
                });
            },
        );
    }

    /// What the outstandings say of the tax on salary, which they do not list.
    fn salary_line(&self, salary: &Outcome<Option<SalaryOutstanding>>) -> Option<String> {
        let tr = &self.tr;
        match salary {
            Outcome::Value(None) => None,
            Outcome::Value(Some(s)) => Some(match s.overdue {
                Some(late) if !late.is_zero() => tr.tf(
                    "tds.salary_overdue",
                    &[("amount", &amount(s.pending)), ("late", &amount(late))],
                ),
                Some(_) | None => tr.tf("tds.salary_pending", &[("amount", &amount(s.pending))]),
            }),
            Outcome::Unsupported(u) => Some(unsupported_text(u)),
        }
    }

    fn outstanding_row<'a>(&self, ui: &Ui, r: &'a OutstandingRow) -> Vec<Cell<'a>> {
        let tr = &self.tr;
        let t = tokens(ui);
        let d = &r.deduction;
        let due = match &d.due {
            Outcome::Value(date) => day(*date, tr),
            Outcome::Unsupported(u) => format!("{DASH} {}", unsupported_text(u)),
        };
        let late: Cell<'a> = match r.overdue_days {
            Some(0) => mock_table::muted_owned(tr.t("tds.not_yet_due")),
            Some(n) => num(n.to_string(), t.bad),
            None => mock_table::muted_owned(DASH.to_owned()),
        };
        vec![
            mock_table::text_owned(day(d.date, tr)),
            mock_table::text_owned(
                d.number
                    .clone()
                    .unwrap_or_else(crate::ui::format::no_number),
            ),
            mock_table::text(&d.party_name),
            mock_table::text_owned(d.section.clone().unwrap_or_else(|| DASH.to_owned())),
            num_text(amount(d.deducted)),
            num_text(amount(d.pending)),
            mock_table::text_owned(due),
            late,
        ]
    }

    #[allow(
        clippy::too_many_lines,
        reason = "the stat payment form drawn in the order of the mock"
    )]
    fn draw_payment(
        &mut self,
        ui: &mut Ui,
        data: &TdsData,
        request: Option<super::PayRequest>,
        clicked: &mut Vec<Cmd>,
    ) {
        let tr = self.tr.clone();
        let mut picked_bank = None;
        split(
            ui,
            |ui| {
                card(ui, |ui| {
                    let heading = match request
                        .as_ref()
                        .and_then(|r| super::month_of(r.from).filter(|m| *m == (r.from, r.to)))
                    {
                        Some((from, _)) => tr.tf(
                            "tds.pay.title_month",
                            &[(
                                "month",
                                &format!(
                                    "{} {}",
                                    crate::ui::format::month_name_in(from.month(), &tr),
                                    from.year()
                                ),
                            )],
                        ),
                        None => tr.t("tds.pay.title"),
                    };
                    title(ui, &heading);
                    let form = &mut self.form;
                    pair(
                        ui,
                        |ui| {
                            field(
                                ui,
                                &tr.t("tds.pay.from"),
                                "from",
                                &mut form.from,
                                "dd-mm-yyyy",
                            );
                        },
                        |ui| field(ui, &tr.t("tds.pay.to"), "to", &mut form.to, "dd-mm-yyyy"),
                    );
                    ui.add_space(8.0);
                    let no_bank = tr.t("tds.pay.no_bank");
                    let banks: Vec<&str> = if data.banks.is_empty() {
                        vec![no_bank.as_str()]
                    } else {
                        data.banks.iter().map(|(_, n)| n.as_str()).collect()
                    };
                    let at = form.bank;
                    pair(
                        ui,
                        |ui| picked_bank = plist(ui, &tr.t("tds.pay.bank"), &banks, at),
                        |ui| {
                            field(
                                ui,
                                &tr.t("tds.pay.date"),
                                "date",
                                &mut form.date,
                                "dd-mm-yyyy",
                            );
                        },
                    );
                    ui.add_space(8.0);
                    self.instrument_fields(ui);
                    ui.add_space(8.0);
                    deposit_fields(ui, &tr, "pay", &mut self.form.deposit);
                    ui.add_space(12.0);
                    self.payment_table(ui, data, request);
                    if let Some(late) = &data.draft_late {
                        ui.add_space(8.0);
                        note(ui, NoteKind::Warn, &late_text(&tr, late));
                    }
                    ui.add_space(14.0);
                    let t = tokens(ui);
                    ui.label(
                        RichText::new(tr.t("tds.challan"))
                            .font(bold_font(ui, 15.0))
                            .color(t.text),
                    );
                    ui.add_space(8.0);
                    let form = &mut self.form;
                    let width = ui.available_width();
                    let third = (width - 24.0) / 3.0;
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        for (label, id, value, hint) in [
                            (tr.t("tds.bsr"), "bsr", &mut form.bsr, tr.t("tds.bsr_hint")),
                            (
                                tr.t("tds.challan_no"),
                                "number",
                                &mut form.number,
                                String::new(),
                            ),
                            (
                                tr.t("tds.challan_date"),
                                "challan-date",
                                &mut form.challan_date,
                                "dd-mm-yyyy".to_owned(),
                            ),
                        ] {
                            ui.allocate_ui_with_layout(
                                vec2(third, 0.0),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.set_width(third);
                                    field(ui, &label, id, value, "");
                                    if !hint.is_empty() {
                                        ui.add_space(4.0);
                                        ui.add(
                                            egui::Label::new(para_text(&hint, TEXT_META, t.text_3))
                                                .wrap(),
                                        );
                                    }
                                },
                            );
                        }
                    });
                    ui.add_space(14.0);
                    if button(
                        ui,
                        &tr.t("tds.pay.post"),
                        Some("Ctrl+A"),
                        ButtonKind::Primary,
                    )
                    .clicked()
                    {
                        clicked.push(Cmd::Save);
                    }
                });
            },
            |ui| {
                card(ui, |ui| {
                    title(
                        ui,
                        &tr.tf("tds.pay.help_title", &[("tax", data.tax.label())]),
                    );
                    let due = match (data.tax, &data.regime) {
                        (TaxKind::Tds, Outcome::Value(Regime::Act2025)) => {
                            tr.t("tds.pay.help_due_2025")
                        }
                        (TaxKind::Tds, Outcome::Value(Regime::Act1961)) => {
                            tr.t("tds.pay.help_due_1961")
                        }
                        (TaxKind::Tcs, _) | (TaxKind::Tds, Outcome::Unsupported(_)) => {
                            tr.t("tds.pay.help_due_other")
                        }
                    };
                    bullets(
                        ui,
                        &[
                            tr.t("tds.pay.help_debits"),
                            tr.t("tds.pay.help_portal"),
                            due,
                        ],
                    );
                });
            },
        );
        if let Some(i) = picked_bank
            && i < data.banks.len()
        {
            self.form.bank = i;
        }
    }

    /// The transaction type, Inst No. and Inst date of the payment from the bank, in a row of
    /// three (round s32, mock `tds.payment`).
    fn instrument_fields(&mut self, ui: &mut Ui) {
        let tr = self.tr.clone();
        let t = tokens(ui);
        let form = &mut self.form;
        let width = ui.available_width();
        let third = (width - 24.0) / 3.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            for (label, id, value, hint) in [
                (
                    tr.t("paid_from.mode"),
                    "mode",
                    &mut form.mode,
                    tr.t("paid_from.mode_hint"),
                ),
                (
                    tr.t("paid_from.inst_no"),
                    "inst-no",
                    &mut form.inst_no,
                    String::new(),
                ),
                (
                    tr.t("paid_from.inst_date"),
                    "inst-date",
                    &mut form.inst_date,
                    "dd-mm-yyyy".to_owned(),
                ),
            ] {
                ui.allocate_ui_with_layout(vec2(third, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(third);
                    field(ui, &label, id, value, "");
                    if !hint.is_empty() {
                        ui.add_space(4.0);
                        ui.add(egui::Label::new(para_text(&hint, TEXT_META, t.text_3)).wrap());
                    }
                });
            }
        });
    }

    /// The deductions the payment covers and the engine's draft total.
    #[allow(
        clippy::too_many_lines,
        reason = "the deductions paid and the engine's draft total"
    )]
    fn payment_table(&self, ui: &mut Ui, data: &TdsData, request: Option<super::PayRequest>) {
        let tr = &self.tr;
        let Some(r) = request else {
            para(ui, &self.form_problem(), TEXT_META, tokens(ui).text_3);
            return;
        };
        let pending: Vec<&PendingDeduction> = match &data.pending {
            Outcome::Value(p) => p
                .iter()
                .filter(|d| d.date >= r.from && d.date <= r.to)
                .collect(),
            Outcome::Unsupported(u) => {
                note(ui, NoteKind::Bad, &unsupported_text(u));
                return;
            }
        };
        let head = [
            tr.t("tds.col.date"),
            tr.t("tds.col.voucher"),
            tr.t("tds.col.party"),
            tr.t("tds.col.provision"),
            tr.t("tds.col.duty_ledger"),
            tr.t("tds.col.pending"),
        ];
        let head: Vec<&str> = head.iter().map(String::as_str).collect();
        let widths = [
            Width::Fixed(85.0),
            Width::Fixed(74.0),
            Width::Rest,
            Width::Fixed(100.0),
            Width::Fixed(94.0),
            Width::Fixed(87.0),
        ];
        let rows = pending
            .iter()
            .map(|d| {
                vec![
                    mock_table::text_owned(day(d.date, tr)),
                    mock_table::text_owned(
                        d.number
                            .clone()
                            .unwrap_or_else(crate::ui::format::no_number),
                    ),
                    mock_table::text(&d.party_name),
                    mock_table::text_owned(d.section.clone().unwrap_or_else(|| DASH.to_owned())),
                    mock_table::text_owned(
                        data.names.get(&d.duty_ledger).cloned().unwrap_or_default(),
                    ),
                    num_text(amount(d.pending)),
                ]
            })
            .collect();
        let selected = if pending.is_empty() { None } else { Some(0) };
        mock_table::table_rows(ui, &widths, Some(&head), rows, selected);
        match &data.draft {
            Some(Outcome::Value(v)) if data.request.as_ref() == Some(&r) => {
                let debits: Vec<String> = v
                    .ledger_lines
                    .iter()
                    .filter(|l| l.amount.side == DrCr::Dr)
                    .filter_map(|l| data.names.get(&l.ledger).cloned())
                    .collect();
                let bank = v.ledger_lines.iter().find(|l| l.ledger == r.bank);
                match bank {
                    Some(line) => {
                        let label = tr.tf(
                            "tds.pay.total",
                            &[
                                ("debits", &debits.join(", ")),
                                ("bank", data.names.get(&r.bank).map_or("", String::as_str)),
                            ],
                        );
                        let right = ui.available_width();
                        total_line(ui, &label, &amount(line.amount.amount), right);
                    }
                    None => {
                        note(ui, NoteKind::Bad, &tr.t("tds.pay.no_bank_line"));
                    }
                }
            }
            Some(Outcome::Unsupported(u)) if data.request.as_ref() == Some(&r) => {
                ui.add_space(8.0);
                note(ui, NoteKind::Warn, &unsupported_text(u));
            }
            Some(_) | None => {
                para(ui, &tr.t("tds.loading"), TEXT_META, tokens(ui).text_3);
            }
        }
    }

    #[allow(
        clippy::too_many_lines,
        reason = "the challan table, the corrections and the form card, in the mock's order"
    )]
    fn draw_return(&mut self, ui: &mut Ui, data: &TdsData, clicked: &mut Vec<Cmd>) {
        let tr = &self.tr.clone();
        self.quarter_row(ui, data, clicked);
        let r = match self.shown_ret(data) {
            Outcome::Value(r) => r,
            Outcome::Unsupported(u) => {
                note(ui, NoteKind::Bad, &unsupported_text(u));
                return;
            }
        };
        self.deductee_table(ui, data, r);
        if self.abroad() {
            ui.add_space(SPACE_3);
            self.abroad_table(ui, data, r);
        }
        ui.add_space(SPACE_3);
        card_flush(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let head = [
                tr.t("tds.col.payment"),
                tr.t("tds.col.date"),
                tr.t("tds.bsr"),
                tr.t("tds.challan_no"),
                tr.t("tds.challan_date"),
                tr.t("tds.col.tax_paid"),
                tr.t("tds.col.deductions"),
            ];
            let head: Vec<&str> = head.iter().map(String::as_str).collect();
            let widths = [
                Width::Fixed(132.0),
                Width::Fixed(163.0),
                Width::Fixed(139.0),
                Width::Fixed(152.0),
                Width::Fixed(163.0),
                Width::Fixed(122.0),
                Width::Rest,
            ];
            let opt = |s: &Option<String>| s.clone().unwrap_or_else(|| DASH.to_owned());
            let rows = r
                .challans
                .iter()
                .map(|c| {
                    vec![
                        mock_table::text_owned(
                            data.numbers
                                .get(&c.payment)
                                .cloned()
                                .unwrap_or_else(crate::ui::format::no_number),
                        ),
                        mock_table::text_owned(day(c.date, tr)),
                        mock_table::text_owned(opt(&c.bsr_code)),
                        mock_table::text_owned(opt(&c.challan_number)),
                        mock_table::text_owned(
                            c.challan_date
                                .map_or_else(|| DASH.to_owned(), |d| day(d, tr)),
                        ),
                        num_text(amount(c.amount)),
                        num_text(c.deductions.to_string()),
                    ]
                })
                .collect();
            mock_table::table_rows(ui, &widths, Some(&head), rows, None);
        });
        if !r.uncertain.is_empty() {
            ui.add_space(SPACE_3);
            note_with_icon(
                ui,
                NoteKind::Warn,
                crate::ui::icon::Icon::Alert,
                |ui, ink| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(tr.t("tds.ret.correct"))
                                .font(bold_font(ui, TEXT_BODY))
                                .color(ink),
                        );
                        for line in &r.uncertain {
                            ui.label(para_text(line, TEXT_BODY, ink));
                        }
                    });
                },
            );
        }
        if !r.uncertain.is_empty() {
            ui.add_space(8.0);
            let label = tr.t("tds.imported.button");
            if button(ui, &label, None, ButtonKind::Secondary).clicked() {
                clicked.push(Cmd::Imported);
            }
            para(ui, &tr.t("tds.imported.hint"), TEXT_META, tokens(ui).text_3);
        }
        untaxed_note(ui, tr, &r.untaxed);
        ui.add_space(SPACE_3);
        let quarter = format!(
            "{} to {} {}",
            crate::ui::format::month_name_in(r.from.month(), tr),
            crate::ui::format::month_name_in(r.to.month(), tr),
            r.to.year()
        );
        if self.statement_form.is_some() {
            self.statement_card(ui, r.form, &quarter, clicked);
            return;
        }
        card(ui, |ui| {
            title(
                ui,
                &tr.tf("tds.ret.title", &[("form", r.form), ("quarter", &quarter)]),
            );
            let mut lines = Vec::new();
            if self.abroad() {
                let key = match r.regime {
                    Regime::Act1961 => "tds.ret.abroad_27q",
                    Regime::Act2025 => "tds.ret.abroad_144",
                };
                lines.push(tr.t(key));
                lines.push(tr.tf("tds.ret.n_residents", &[("form", resident_form(r.regime))]));
                lines.push(tr.t("tds.ret.ctrl_e"));
                bullets(ui, &lines);
                return;
            }
            match (r.tax, r.regime) {
                (TaxKind::Tds, Regime::Act2025) => lines.push(tr.t("tds.ret.replaces_26q")),
                (TaxKind::Tcs, Regime::Act2025) => lines.push(tr.t("tds.ret.replaces_27eq")),
                (TaxKind::Tds | TaxKind::Tcs, Regime::Act1961) => {}
            }
            lines.push(tr.t("tds.ret.ctrl_e"));
            lines.push(tr.t("tds.ret.pannotavbl"));
            match r.tax {
                TaxKind::Tds => {
                    let form = match r.regime {
                        Regime::Act1961 => "Form 27Q",
                        Regime::Act2025 => "Form 144",
                    };
                    lines.push(tr.tf("tds.ret.n_abroad", &[("form", form)]));
                }
                TaxKind::Tcs => {}
            }
            bullets(ui, &lines);
        });
    }

    /// Form 27Q or 144 (mock `tds.return-abroad`): each row's income-tax, surcharge and cess, as
    /// the engine's working held them, and the country of the party's address.
    fn abroad_table(&self, ui: &mut Ui, data: &TdsData, r: &ReturnData) {
        let tr = &self.tr;
        card_flush(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let head = [
                tr.t("tds.col.voucher"),
                tr.tf("tds.col.deductee", &[]),
                tr.t("tds.col.country"),
                tr.t("tds.col.income_tax"),
                tr.t("tds.col.surcharge"),
                tr.t("tds.col.cess"),
            ];
            let head: Vec<&str> = head.iter().map(String::as_str).collect();
            let widths = [
                Width::Fixed(122.0),
                Width::Fixed(271.0),
                Width::Rest,
                Width::Fixed(130.0),
                Width::Fixed(130.0),
                Width::Fixed(108.0),
            ];
            let rows = r
                .deductees
                .iter()
                .filter_map(|d| d.abroad.as_ref().map(|a| (d, a)))
                .map(|(d, a)| {
                    vec![
                        mock_table::text_owned(
                            data.numbers
                                .get(&d.voucher)
                                .cloned()
                                .unwrap_or_else(crate::ui::format::no_number),
                        ),
                        mock_table::text(&d.party_name),
                        mock_table::text(&a.country),
                        num_text(amount(a.income_tax)),
                        num_text(amount(a.surcharge)),
                        num_text(amount(a.cess)),
                    ]
                })
                .collect();
            mock_table::table_rows(ui, &widths, Some(&head), rows, None);
        });
    }

    fn deductee_table(&self, ui: &mut Ui, data: &TdsData, r: &ReturnData) {
        let tr = &self.tr;
        card_flush(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let head = [
                tr.t("tds.col.date"),
                tr.t("tds.col.voucher"),
                tr.tf("tds.col.deductee", &[]),
                tr.t("tds.col.pan"),
                tr.t("tds.col.provision"),
                tr.t("tds.col.rate"),
                tr.t("tds.col.amount_paid"),
                tr.t("tds.col.tax"),
                tr.t("tds.col.challan"),
            ];
            let head: Vec<&str> = head.iter().map(String::as_str).collect();
            let widths = [
                Width::Fixed(107.0),
                Width::Fixed(77.0),
                Width::Rest,
                Width::Fixed(111.0),
                Width::Fixed(119.0),
                Width::Fixed(92.0),
                Width::Fixed(170.0),
                Width::Fixed(90.0),
                Width::Fixed(75.0),
            ];
            let t = tokens(ui);
            let rows = r
                .deductees
                .iter()
                .map(|d| {
                    let basis = match d.rate_basis {
                        ledgerly_api::tds::rules::RateBasis::Normal => String::new(),
                        ledgerly_api::tds::rules::RateBasis::NoPan => {
                            format!(" {}", tr.t("tds.no_pan"))
                        }
                        ledgerly_api::tds::rules::RateBasis::LowerCertificate => {
                            format!(" {}", tr.t("tds.lower_cert"))
                        }
                        ledgerly_api::tds::rules::RateBasis::NonFiler => match r.tax {
                            TaxKind::Tds => format!(" {}", tr.t("tds.non_filer_tds")),
                            TaxKind::Tcs => format!(" {}", tr.t("tds.non_filer")),
                        },
                    };
                    let challan: Cell<'_> = match &d.challan {
                        Some(c) => {
                            mock_table::text_owned(c.challan_number.clone().unwrap_or_else(|| {
                                data.numbers.get(&c.payment).cloned().unwrap_or_default()
                            }))
                        }
                        None => mock_table::muted_owned(tr.t("tds.not_paid")),
                    };
                    vec![
                        mock_table::text_owned(day(d.date, tr)),
                        mock_table::text_owned(
                            data.numbers
                                .get(&d.voucher)
                                .cloned()
                                .unwrap_or_else(crate::ui::format::no_number),
                        ),
                        mock_table::text(&d.party_name),
                        mock_table::text(&d.pan),
                        mock_table::text(&d.section),
                        num(format!("{}{basis}", d.rate.0.normalize()), t.text),
                        num_text(amount(d.amount)),
                        num_text(amount(d.tax)),
                        challan,
                    ]
                })
                .collect();
            let selected = if r.deductees.is_empty() {
                None
            } else {
                Some(0)
            };
            mock_table::table_rows(ui, &widths, Some(&head), rows, selected);
        });
    }

    fn draw_details(&mut self, ui: &mut Ui, data: &TdsData, clicked: &mut Vec<Cmd>) {
        let tr = self.tr.clone();
        let mut form_clicks = Vec::new();
        let role_row = self.role_row;
        split_from(
            ui,
            // The two fixed columns, and a nature of payment in words.
            207.0 + 161.0 + 120.0,
            |ui| {
                card_flush(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    let head = [
                        tr.t("tds.col.ledger"),
                        tr.tf("tds.col.role", &[("tax", data.tax.label())]),
                        tr.t("tds.col.nature"),
                    ];
                    let head: Vec<&str> = head.iter().map(String::as_str).collect();
                    let widths = [Width::Fixed(207.0), Width::Fixed(161.0), Width::Rest];
                    let rows = data
                        .roles
                        .iter()
                        .map(|r| {
                            vec![
                                mock_table::text(&r.ledger),
                                mock_table::text_owned(
                                    r.role.map_or_else(|| DASH.to_owned(), |k| tr.t(k)),
                                ),
                                mock_table::text(&r.kind),
                            ]
                        })
                        .collect();
                    let last = data.roles.len().checked_sub(1);
                    let selected = last.map(|l| role_row.min(l));
                    mock_table::table_rows(ui, &widths, Some(&head), rows, selected);
                    egui::Frame::new()
                        .inner_margin(egui::Margin::symmetric(16, 10))
                        .show(ui, |ui| {
                            let t = tokens(ui);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                keycap(ui, "\u{2191}");
                                keycap(ui, "\u{2193}");
                                ui.label(para_text(&tr.t("tds.roles_choose"), TEXT_META, t.text_2));
                                keycap(ui, "Enter");
                                ui.label(para_text(
                                    &tr.tf("tds.roles_alter", &[("tax", data.tax.label())]),
                                    TEXT_META,
                                    t.text_2,
                                ));
                            });
                        });
                });
            },
            |ui| {
                if self.role_form.is_some() {
                    self.role_card(ui, &mut form_clicks);
                } else {
                    self.details_card(ui, Some(data), &mut form_clicks);
                }
            },
        );
        clicked.extend(form_clicks);
    }

    /// The role form of a ledger (mock `tds.role`): the role and its type or nature, as lists.
    #[allow(
        clippy::too_many_lines,
        reason = "the role card: its two lists, the kept note and the buttons, in the mock's order"
    )]
    fn role_card(&mut self, ui: &mut Ui, clicked: &mut Vec<Cmd>) {
        let Some(f) = self.role_form.as_mut() else {
            return;
        };
        let tr = &self.tr;
        let tax = self.tax.label();
        let (party, kind_name, nature_list, kept) = match self.tax {
            TaxKind::Tds => (
                "tds.role.deductee",
                "tds.role.deductee_type",
                "tds.role.expense",
                if f.pick.certificates == 0 {
                    tr.t("tds.role.kept_none")
                } else {
                    tr.tf(
                        "tds.role.kept_some",
                        &[("count", &f.pick.certificates.to_string())],
                    )
                },
            ),
            TaxKind::Tcs => (
                "tds.role.buyer",
                "tds.role.buyer_type",
                "tds.role.goods",
                tr.t("tds.role.kept_tcs"),
            ),
        };
        let duty = match self.tax {
            TaxKind::Tds => "tds.role.duty",
            TaxKind::Tcs => "tds.role.tcs_duty",
        };
        card(ui, |ui| {
            title(
                ui,
                &tr.tf("tds.role.title", &[("tax", tax), ("ledger", &f.name)]),
            );
            ui.add_space(8.0);
            let kinds = [
                tr.t("tds.role.none"),
                tr.t(party),
                tr.t(nature_list),
                tr.t(duty),
            ];
            let kinds: Vec<&str> = kinds.iter().map(String::as_str).collect();
            let at = RoleKind::ALL
                .iter()
                .position(|k| *k == f.pick.kind)
                .unwrap_or(0);
            if let Some(i) = plist(ui, &tr.tf("tds.col.role", &[("tax", tax)]), &kinds, at) {
                clicked.push(Cmd::Pick(0, i));
            }
            let any = tr.t("tds.any_nature");
            let all_natures = natures(self.tax);
            let all_natures = all_natures.iter().map(String::as_str);
            let second: Option<(String, Vec<&str>, usize)> = match f.pick.kind {
                RoleKind::None => None,
                RoleKind::Party => Some((
                    tr.t(kind_name),
                    DeducteeType::ALL.iter().map(|t| t.label()).collect(),
                    DeducteeType::ALL
                        .iter()
                        .position(|t| *t == f.pick.party)
                        .unwrap_or(0),
                )),
                RoleKind::Nature => Some((tr.t(nature_list), all_natures.collect(), f.pick.nature)),
                RoleKind::Duty => Some((
                    tr.t("tds.role.duty_nature"),
                    std::iter::once(any.as_str()).chain(all_natures).collect(),
                    f.pick.duty,
                )),
            };
            if let Some((label, options, at)) = second {
                ui.add_space(10.0);
                if let Some(i) = plist(ui, &label, &options, at) {
                    clicked.push(Cmd::Pick(1, i));
                }
            }
            if f.pick.kind == RoleKind::Party && self.tax == TaxKind::Tds {
                ui.add_space(10.0);
                let names: Vec<String> = AgeKind::ALL.iter().map(|a| tr.t(a.key())).collect();
                let names: Vec<&str> = names.iter().map(String::as_str).collect();
                let at = AgeKind::ALL.iter().position(|a| *a == f.age).unwrap_or(0);
                if let Some(i) = plist(ui, &tr.t("tds.role.age"), &names, at)
                    && let Some(age) = AgeKind::ALL.get(i)
                {
                    clicked.push(Cmd::SetAge(*age));
                }
                if f.age == AgeKind::BornOn {
                    ui.add_space(8.0);
                    field(
                        ui,
                        &tr.t("tds.role.born"),
                        "born",
                        &mut f.born,
                        &tr.t("tds.role.born_hint"),
                    );
                }
                ui.add_space(4.0);
                para(ui, &tr.t("tds.role.age_hint"), TEXT_META, tokens(ui).text_3);
            }
            if f.pick.kind == RoleKind::Party && self.tax == TaxKind::Tcs {
                ui.add_space(10.0);
                let all = [
                    ReceiptCollection::NotApplicable,
                    ReceiptCollection::Collect,
                    ReceiptCollection::BuyerDeductsTds,
                ];
                let names = [
                    tr.t("tds.role.sale_of_goods_none"),
                    tr.t("tds.role.sale_of_goods_collect"),
                    tr.t("tds.role.sale_of_goods_buyer_tds"),
                ];
                let names: Vec<&str> = names.iter().map(String::as_str).collect();
                let at = all
                    .iter()
                    .position(|c| *c == f.pick.sale_of_goods)
                    .unwrap_or(0);
                if let Some(i) = plist(ui, &tr.t("tds.role.sale_of_goods"), &names, at)
                    && let Some(c) = all.get(i)
                {
                    clicked.push(Cmd::SetSaleOfGoods(*c));
                }
                ui.add_space(4.0);
                para(
                    ui,
                    &tr.t("tds.role.sale_of_goods_hint"),
                    TEXT_META,
                    tokens(ui).text_3,
                );
            }
            if f.pick.kind == RoleKind::Party {
                ui.add_space(10.0);
                let all = [None, Some(false), Some(true)];
                let names = [
                    tr.t("tds.details.buyer_unanswered"),
                    tr.t("tds.details.buyer_no"),
                    tr.t("tds.details.buyer_yes"),
                ];
                let names: Vec<&str> = names.iter().map(String::as_str).collect();
                let at = all.iter().position(|a| *a == f.pick.non_filer).unwrap_or(0);
                let label = match self.tax {
                    TaxKind::Tds => tr.t("tds.role.non_filer_tds"),
                    TaxKind::Tcs => tr.t("tds.role.non_filer_tcs"),
                };
                if let Some(i) = plist(ui, &label, &names, at)
                    && let Some(a) = all.get(i)
                {
                    clicked.push(Cmd::SetNonFiler(*a));
                }
                ui.add_space(4.0);
                para(
                    ui,
                    &tr.t("tds.role.non_filer_hint"),
                    TEXT_META,
                    tokens(ui).text_3,
                );
                // TDS on payments to residents (round s60) and TCS (round s61) are built from
                // 1-4-2023: the 2023-24 answer is asked apart.
                ui.add_space(10.0);
                let at = all
                    .iter()
                    .position(|a| *a == f.pick.non_filer_2023_24)
                    .unwrap_or(0);
                let label = match self.tax {
                    TaxKind::Tds => tr.t("tds.role.non_filer_tds_2023_24"),
                    TaxKind::Tcs => tr.t("tds.role.non_filer_tcs_2023_24"),
                };
                if let Some(i) = plist(ui, &label, &names, at)
                    && let Some(a) = all.get(i)
                {
                    clicked.push(Cmd::SetNonFiler2023(*a));
                }
                ui.add_space(4.0);
                para(
                    ui,
                    &tr.t("tds.role.non_filer_2023_24_hint"),
                    TEXT_META,
                    tokens(ui).text_3,
                );
                if self.tax == TaxKind::Tds {
                    transporter_list(
                        ui,
                        tr,
                        &year_label(year_of(self.today)),
                        f.pick.transporter,
                        clicked,
                    );
                    non_resident_lists(ui, tr, f.pick.non_resident, clicked);
                } else {
                    let year = year_label(year_of(self.today));
                    tcs_abroad_lists(ui, tr, &year, f.pick, clicked);
                }
                ui.add_space(8.0);
                para(ui, &kept, TEXT_META, tokens(ui).text_2);
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if button(
                    ui,
                    &tr.t("tds.key.save"),
                    Some("Ctrl+A"),
                    ButtonKind::Primary,
                )
                .clicked()
                {
                    clicked.push(Cmd::Save);
                }
                if button(
                    ui,
                    &tr.t("tds.key.cancel"),
                    Some("Esc"),
                    ButtonKind::Secondary,
                )
                .clicked()
                {
                    clicked.push(Cmd::Back);
                }
            });
        });
    }

    /// The deductor details form; `data` is `None` while the tax is not enabled.
    #[allow(
        clippy::too_many_lines,
        reason = "the deductor details form, with its two lists, in the mock's order"
    )]
    fn details_card(&mut self, ui: &mut Ui, data: Option<&TdsData>, clicked: &mut Vec<Cmd>) {
        let tr = self.tr.clone();
        let tax = self.tax.label();
        card(ui, |ui| {
            title(ui, &tr.tf("tds.details.title", &[("tax", tax)]));
            let d = &mut self.details;
            field(ui, &tr.t("tds.details.tan"), "tan", &mut d.tan, "");
            ui.add_space(4.0);
            para(
                ui,
                &tr.t("tds.details.tan_hint"),
                TEXT_META,
                tokens(ui).text_3,
            );
            ui.add_space(8.0);
            // The help's order: TAN, TAN registration number, income tax circle/ward, deductor
            // type, then the person responsible, son/daughter of and designation. Its branch/
            // division and PAN are in the statement section below.
            field(
                ui,
                &tr.t("tds.details.tan_registration"),
                "tan-registration",
                &mut d.tan_registration,
                "",
            );
            ui.add_space(8.0);
            field(
                ui,
                &tr.t("tds.details.circle_ward"),
                "circle-ward",
                &mut d.circle_ward,
                "",
            );
            ui.add_space(8.0);
            let statuses: Vec<&str> = DeductorStatus::ALL.iter().map(|s| s.label()).collect();
            let at = DeductorStatus::ALL
                .iter()
                .position(|s| *s == d.status)
                .unwrap_or(0);
            if let Some(i) = plist(ui, &tr.t("tds.details.status"), &statuses, at)
                && let Some(status) = DeductorStatus::ALL.get(i)
            {
                clicked.push(Cmd::SetStatus(*status));
            }
            ui.add_space(8.0);
            let offices = [DeductorOffice::Other, DeductorOffice::Government];
            let names = [
                tr.t("tds.details.other_office"),
                tr.t("tds.details.government"),
            ];
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            let at = offices.iter().position(|o| *o == d.office).unwrap_or(0);
            if let Some(i) = plist(ui, &tr.t("tds.details.office"), &names, at)
                && let Some(office) = offices.get(i)
            {
                clicked.push(Cmd::SetOffice(*office));
            }
            // Round s61: how a Government office deposits sets its due date (Income-tax Rules
            // 1962 r.30(1) and r.37CA(1); Rules 2026 r.218(1)); mock `tds.details-government`.
            if d.office == DeductorOffice::Government {
                ui.add_space(8.0);
                let answers = [None, Some(false), Some(true)];
                let names = [
                    tr.t("tds.details.government_unanswered"),
                    tr.t("tds.details.government_without_challan"),
                    tr.t("tds.details.government_with_challan"),
                ];
                let names: Vec<&str> = names.iter().map(String::as_str).collect();
                let at = answers
                    .iter()
                    .position(|a| *a == d.government_challan)
                    .unwrap_or(0);
                if let Some(i) = plist(ui, &tr.t("tds.details.government_deposit"), &names, at)
                    && let Some(answer) = answers.get(i)
                {
                    clicked.push(Cmd::SetGovernmentChallan(*answer));
                }
                ui.add_space(4.0);
                para(
                    ui,
                    &tr.t("tds.details.government_deposit_hint"),
                    TEXT_META,
                    tokens(ui).text_3,
                );
            }
            ui.add_space(8.0);
            field(ui, &tr.t("tds.details.person"), "person", &mut d.name, "");
            ui.add_space(8.0);
            field(ui, &tr.t("tds.details.parent"), "parent", &mut d.parent, "");
            ui.add_space(8.0);
            field(
                ui,
                &tr.t("tds.details.designation"),
                "designation",
                &mut d.designation,
                "",
            );
            if self.tax == TaxKind::Tds {
                ui.add_space(8.0);
                let answers = [None, Some(true), Some(false)];
                let names = [
                    tr.t("tds.details.buyer_unanswered"),
                    tr.t("tds.details.buyer_yes"),
                    tr.t("tds.details.buyer_no"),
                ];
                let names: Vec<&str> = names.iter().map(String::as_str).collect();
                let at = answers.iter().position(|a| *a == d.buyer).unwrap_or(0);
                if let Some(i) = plist(ui, &tr.t("tds.details.buyer"), &names, at)
                    && let Some(answer) = answers.get(i)
                {
                    clicked.push(Cmd::SetBuyer(*answer));
                }
                ui.add_space(4.0);
                para(
                    ui,
                    &tr.t("tds.details.buyer_hint"),
                    TEXT_META,
                    tokens(ui).text_3,
                );
                ui.add_space(8.0);
                let names = [tr.t("tds.details.buyer_no"), tr.t("tds.details.buyer_yes")];
                let names: Vec<&str> = names.iter().map(String::as_str).collect();
                if let Some(i) = plist(ui, &tr.t("tds.details.bank"), &names, usize::from(d.bank)) {
                    clicked.push(Cmd::SetBank(i == 1));
                }
                ui.add_space(4.0);
                para(
                    ui,
                    &tr.t("tds.details.bank_hint"),
                    TEXT_META,
                    tokens(ui).text_3,
                );
            } else {
                ui.add_space(8.0);
                let answers = [None, Some(true), Some(false)];
                let names = [
                    tr.t("tds.details.buyer_unanswered"),
                    tr.t("tds.details.buyer_yes"),
                    tr.t("tds.details.buyer_no"),
                ];
                let names: Vec<&str> = names.iter().map(String::as_str).collect();
                let at = answers.iter().position(|a| *a == d.seller).unwrap_or(0);
                if let Some(i) = plist(ui, &tr.t("tds.details.seller"), &names, at)
                    && let Some(answer) = answers.get(i)
                {
                    clicked.push(Cmd::SetSeller(*answer));
                }
                ui.add_space(4.0);
                para(
                    ui,
                    &tr.t("tds.details.seller_hint"),
                    TEXT_META,
                    tokens(ui).text_3,
                );
            }
            ui.add_space(14.0);
            ui.label(
                RichText::new(tr.t("tds.details.for_statement"))
                    .font(bold_font(ui, TEXT_BODY))
                    .color(tokens(ui).text),
            );
            ui.add_space(8.0);
            field(ui, &tr.t("tds.details.branch"), "branch", &mut d.branch, "");
            ui.add_space(8.0);
            field(ui, &tr.t("tds.details.email"), "email", &mut d.email, "");
            ui.add_space(8.0);
            pair(
                ui,
                |ui| {
                    field(
                        ui,
                        &tr.t("tds.details.phone_country"),
                        "phone-country",
                        &mut d.phone_country,
                        "",
                    );
                    ui.add_space(4.0);
                    para(
                        ui,
                        &tr.t("tds.details.phone_country_hint"),
                        TEXT_META,
                        tokens(ui).text_3,
                    );
                },
                |ui| field(ui, &tr.t("tds.details.phone"), "phone", &mut d.phone, ""),
            );
            ui.add_space(8.0);
            field(
                ui,
                &tr.t("tds.details.responsible_pan"),
                "responsible-pan",
                &mut d.responsible_pan,
                "",
            );
            ui.add_space(8.0);
            area(
                ui,
                &tr.t("tds.details.responsible_address"),
                "responsible-address",
                &mut d.responsible_address,
                &tr.t("tds.details.address_hint"),
            );
            ui.add_space(8.0);
            let state = super::typed_state(&d.responsible_state);
            pair(
                ui,
                |ui| {
                    field(
                        ui,
                        &tr.t("tds.details.state"),
                        "responsible-state",
                        &mut d.responsible_state,
                        "",
                    );
                    ui.add_space(4.0);
                    let hint = match state {
                        Ok(Some(s)) => s.name().to_owned(),
                        Ok(None) | Err(()) => tr.t("tds.details.state_hint"),
                    };
                    para(ui, &hint, TEXT_META, tokens(ui).text_3);
                },
                |ui| {
                    field(
                        ui,
                        &tr.t("tds.details.pin"),
                        "responsible-pin",
                        &mut d.responsible_pin,
                        "",
                    );
                },
            );
            ui.add_space(8.0);
            field(
                ui,
                &tr.t("tds.details.responsible_email"),
                "responsible-email",
                &mut d.responsible_email,
                "",
            );
            ui.add_space(8.0);
            pair(
                ui,
                |ui| {
                    field(
                        ui,
                        &tr.t("tds.details.responsible_phone_country"),
                        "responsible-phone-country",
                        &mut d.responsible_phone_country,
                        "",
                    );
                },
                |ui| {
                    field(
                        ui,
                        &tr.t("tds.details.responsible_mobile"),
                        "responsible-mobile",
                        &mut d.responsible_mobile,
                        "",
                    );
                },
            );
            // Round s62: what the statement file of a Government office adds (batch header
            // fields 54 to 61 and 68; mock `tds.details-government`).
            if d.office == DeductorOffice::Government {
                government_fields(ui, &tr, &mut d.government, clicked);
            }
            ui.add_space(12.0);
            if button(
                ui,
                &tr.t("tds.key.save"),
                Some("Ctrl+A"),
                ButtonKind::Primary,
            )
            .clicked()
            {
                clicked.push(Cmd::Save);
            }
            if let Some(data) = data {
                ui.add_space(10.0);
                let other = match data.tax {
                    TaxKind::Tds => TaxKind::Tcs,
                    TaxKind::Tcs => TaxKind::Tds,
                };
                let state = if data.other_enabled {
                    tr.t("tds.details.enabled")
                } else {
                    tr.t("tds.details.not_enabled")
                };
                let t = tokens(ui);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(para_text(
                        &format!("{}: {state}", other.label()),
                        TEXT_META,
                        t.text_2,
                    ));
                    keycap(ui, "T");
                    ui.label(para_text(
                        &tr.tf("tds.details.shows", &[("tax", other.label())]),
                        TEXT_META,
                        t.text_2,
                    ));
                });
            }
        });
    }

    /// The quarter the return is for, with the quarters before and after it.
    fn quarter_row(&self, ui: &mut Ui, data: &TdsData, clicked: &mut Vec<Cmd>) {
        let tr = &self.tr;
        let (year, quarter) = data.quarter;
        let months = ledgerly_api::tds::reports::quarter_dates(year, quarter);
        let ended = months.is_none_or(|(_, last)| last < self.today);
        ui.horizontal(|ui| {
            if self.earlier_quarter().is_some()
                && button(
                    ui,
                    &tr.t("tds.ret.earlier"),
                    Some("PgUp"),
                    ButtonKind::Secondary,
                )
                .clicked()
            {
                clicked.push(Cmd::Quarter(false));
            }
            if self.later_quarter().is_some()
                && button(
                    ui,
                    &tr.t("tds.ret.later"),
                    Some("PgDn"),
                    ButtonKind::Secondary,
                )
                .clicked()
            {
                clicked.push(Cmd::Quarter(true));
            }
            if let Some((from, to)) = months {
                let name = format!(
                    "{} to {} {}",
                    crate::ui::format::month_name_in(from.month(), tr),
                    crate::ui::format::month_name_in(to.month(), tr),
                    to.year()
                );
                let key = if ended {
                    "tds.ret.quarter"
                } else {
                    "tds.ret.quarter_running"
                };
                let number = quarter.to_string();
                let words = tr.tf(
                    key,
                    &[
                        ("months", &name),
                        ("quarter", &number),
                        ("year", &year_label(year)),
                    ],
                );
                ui.label(para_text(&words, TEXT_BODY, tokens(ui).text_2));
            }
        });
        ui.add_space(SPACE_3);
    }

    /// The statement form (mock `tds.statement`): the sequence number and the yes-or-no
    /// questions, none chosen until answered.
    #[allow(
        clippy::too_many_lines,
        reason = "the form's fields and questions in the order the mock lays them out"
    )]
    fn statement_card(&mut self, ui: &mut Ui, form: &str, quarter: &str, clicked: &mut Vec<Cmd>) {
        let tr = self.tr.clone();
        let scroll = std::mem::replace(&mut self.statement_scroll, super::Reveal::Shown)
            == super::Reveal::Pending;
        let Some(f) = &mut self.statement_form else {
            return;
        };
        card(ui, |ui| {
            if scroll && statement_needs_reveal(ui.cursor().top(), ui.clip_rect().bottom()) {
                ui.scroll_to_cursor(Some(egui::Align::Min));
            }
            title(
                ui,
                &tr.tf("tds.stmt.title", &[("form", form), ("quarter", quarter)]),
            );
            let no_yes = [tr.t("tds.stmt.no"), tr.t("tds.stmt.yes")];
            let no_yes: Vec<&str> = no_yes.iter().map(String::as_str).collect();
            let chosen = |a: Option<bool>| a.map_or(usize::MAX, usize::from);
            field(
                ui,
                &tr.t("tds.stmt.sequence"),
                "stmt-sequence",
                &mut f.sequence,
                "",
            );
            for (place, q) in f.questions().into_iter().enumerate() {
                ui.add_space(8.0);
                let label = match q {
                    super::Question::Earlier => tr.t("tds.stmt.earlier"),
                    super::Question::Address => tr.t("tds.stmt.address"),
                    super::Question::ResponsibleAddress => tr.t("tds.stmt.responsible_address"),
                    super::Question::Confirm if f.deductees => tr.t("tds.stmt.confirm_deductees"),
                    super::Question::Confirm => tr.t("tds.stmt.confirm"),
                    super::Question::OptedOut(i) => format!(
                        "{}: {}",
                        f.opted_out.get(i).map_or("", |c| c.1.as_str()),
                        tr.t("tds.stmt.opted_out")
                    ),
                };
                if let Some(i) = plist(ui, &label, &no_yes, chosen(f.answer(q))) {
                    clicked.push(Cmd::Answer(place, i == 1));
                }
                if q == super::Question::Earlier {
                    ui.add_space(8.0);
                    field(
                        ui,
                        &tr.t("tds.stmt.token"),
                        "stmt-token",
                        &mut f.previous_token,
                        "",
                    );
                    ui.add_space(4.0);
                    para(
                        ui,
                        &tr.t("tds.stmt.token_hint"),
                        TEXT_META,
                        tokens(ui).text_3,
                    );
                }
            }
            for (i, c) in f.splits.iter_mut().enumerate() {
                ui.add_space(8.0);
                caption(
                    ui,
                    &tr.tf(
                        "tds.stmt.split",
                        &[("challan", &c.label), ("date", &day(c.date, &tr))],
                    ),
                );
                ui.add_space(4.0);
                let gap = 12.0;
                let third = (ui.available_width() - 2.0 * gap) / 3.0;
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for (n, (value, hint)) in [
                        (&mut c.income_tax, tr.t("tds.col.income_tax")),
                        (&mut c.surcharge, tr.t("tds.col.surcharge")),
                        (&mut c.cess, tr.t("tds.col.cess")),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        ui.allocate_ui_with_layout(
                            vec2(third, 0.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(third);
                                input(
                                    ui,
                                    value,
                                    &InputSpec {
                                        id: egui::Id::unique(("tds-split", i, n)),
                                        hint: &hint,
                                        look: Look::Boxed,
                                        numeric: true,
                                        invalid: false,
                                        bad_ink: false,
                                        width: None,
                                    },
                                );
                            },
                        );
                    }
                });
            }
            if !f.tcs && !f.deductees {
                ui.add_space(8.0);
                ui.checkbox(&mut f.within_limit, tr.t("tds.stmt.within_limit"));
                para(
                    ui,
                    &tr.t("tds.stmt.within_limit_hint"),
                    TEXT_META,
                    tokens(ui).text_3,
                );
            }
            ui.add_space(10.0);
            para(
                ui,
                &tr.t("tds.stmt.from_books"),
                TEXT_META,
                tokens(ui).text_2,
            );
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if button(
                    ui,
                    &tr.t("tds.key.write"),
                    Some("Ctrl+A"),
                    ButtonKind::Primary,
                )
                .clicked()
                {
                    clicked.push(Cmd::Save);
                }
                if button(
                    ui,
                    &tr.t("tds.key.cancel"),
                    Some("Esc"),
                    ButtonKind::Secondary,
                )
                .clicked()
                {
                    clicked.push(Cmd::Back);
                }
            });
        });
    }

    /// The Challans tab (mock `tds.challans`, `tds.challan-reconcile`): the stat payments with
    /// their challans, pending ones only until F8, and the challan form of one.
    #[allow(
        clippy::too_many_lines,
        reason = "the payments table and the side card, as the mock lays them out"
    )]
    fn draw_challans(&mut self, ui: &mut Ui, data: &TdsData, out: &mut Vec<Cmd>) {
        let tr = self.tr.clone();
        if let Outcome::Unsupported(u) = &data.payments {
            note(ui, NoteKind::Bad, &unsupported_text(u));
            return;
        }
        let listed = self.listed_payments(data);
        let last = listed.len().checked_sub(1);
        if let Some(l) = last {
            self.challan_row = self.challan_row.min(l);
        }
        let selected = last.map(|_| self.challan_row);
        let show_all = self.listed == Listed::All;
        let mut clicked = Vec::new();
        split(
            ui,
            |ui| {
                card_flush(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    let head = [
                        tr.t("tds.col.payment"),
                        tr.t("tds.col.date"),
                        tr.t("tds.col.deductions_of"),
                        tr.t("tds.col.tax_paid"),
                        tr.t("tds.bsr"),
                        tr.t("tds.challan_no"),
                        tr.t("tds.challan_date"),
                    ];
                    let head: Vec<&str> = head.iter().map(String::as_str).collect();
                    let widths = [
                        Width::Fixed(80.0),
                        Width::Fixed(64.0),
                        Width::Rest,
                        Width::Fixed(86.0),
                        Width::Fixed(72.0),
                        Width::Fixed(84.0),
                        Width::Fixed(86.0),
                    ];
                    let or_dash = |v: Option<String>| v.unwrap_or_else(|| DASH.to_owned());
                    let rows = listed
                        .iter()
                        .map(|p| {
                            let c = &p.challan;
                            vec![
                                mock_table::text_owned(
                                    p.number
                                        .clone()
                                        .unwrap_or_else(crate::ui::format::no_number),
                                ),
                                mock_table::text_owned(day(p.date, &tr)),
                                mock_table::text_owned(tr.tf(
                                    "tds.chl.period",
                                    &[
                                        ("from", &day(c.period_from, &tr)),
                                        ("to", &day(c.period_to, &tr)),
                                    ],
                                )),
                                num_text(amount(p.amount)),
                                mock_table::text_owned(or_dash(c.bsr_code.clone())),
                                mock_table::text_owned(or_dash(c.challan_number.clone())),
                                mock_table::text_owned(or_dash(
                                    c.challan_date.map(|d| day(d, &tr)),
                                )),
                            ]
                        })
                        .collect();
                    mock_table::table_rows(ui, &widths, Some(&head), rows, selected);
                    egui::Frame::new()
                        .inner_margin(egui::Margin::symmetric(16, 10))
                        .show(ui, |ui| {
                            let t = tokens(ui);
                            if listed.is_empty() {
                                let empty = if show_all {
                                    tr.t("tds.chl.none_all")
                                } else {
                                    tr.t("tds.chl.none_pending")
                                };
                                ui.label(para_text(&empty, TEXT_META, t.text_2));
                            }
                            let (now, then) = if show_all {
                                (tr.t("tds.chl.all"), tr.t("tds.chl.shows_pending"))
                            } else {
                                (tr.t("tds.chl.pending"), tr.t("tds.chl.shows_all"))
                            };
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                ui.label(para_text(&now, TEXT_META, t.text_2));
                                keycap(ui, "F8");
                                ui.label(para_text(&then, TEXT_META, t.text_2));
                            });
                        });
                });
            },
            |ui| {
                if self.challan_form.is_some() {
                    self.challan_card(ui, data, &mut clicked);
                } else {
                    card(ui, |ui| {
                        title(ui, &tr.t("tds.chl.title"));
                        bullets(
                            ui,
                            &[
                                tr.t("tds.chl.help1"),
                                tr.t("tds.chl.help2"),
                                tr.t("tds.chl.help3"),
                            ],
                        );
                    });
                }
            },
        );
        out.extend(clicked);
    }

    /// The challan form of a payment (mock `tds.challan-reconcile`).
    #[allow(
        clippy::too_many_lines,
        reason = "the challan form or the book-entry form, in the mock's order"
    )]
    fn challan_card(&mut self, ui: &mut Ui, shown: &TdsData, clicked: &mut Vec<Cmd>) {
        let tr = self.tr.clone();
        // From the details being drawn: the screen's own feed is lent out while it draws.
        let book_entry = super::is_book_entry(&shown.details);
        let Some(f) = &mut self.challan_form else {
            return;
        };
        // Round s62: a Government office that deposits by book entry quotes its transfer
        // voucher, the Form 24G receipt number and DDO serial number from the Accounts Officer
        // (mock `tds.challan-book-entry`).
        let (title_key, bsr, bsr_hint, number, date) = if book_entry {
            (
                "tds.chl.book_title",
                "tds.chl.receipt",
                "tds.chl.receipt_hint",
                "tds.chl.ddo_serial",
                "tds.chl.voucher_date",
            )
        } else {
            (
                "tds.chl.form_title",
                "tds.bsr",
                "tds.chl.bsr_hint",
                "tds.challan_no",
                "tds.challan_date",
            )
        };
        if f.focus {
            // The form opens with the keyboard in the BSR code, as Enter on a payment is followed
            // by typing its challan.
            ui.memory_mut(|m| m.request_focus(egui::Id::unique(("tds-field", "chl-bsr"))));
            f.focus = false;
        }
        card(ui, |ui| {
            title(ui, &tr.tf(title_key, &[("payment", &f.label)]));
            ui.add_space(8.0);
            pair(
                ui,
                |ui| {
                    field(ui, &tr.t(bsr), "chl-bsr", &mut f.bsr, "");
                    ui.add_space(4.0);
                    para(ui, &tr.t(bsr_hint), TEXT_META, tokens(ui).text_3);
                },
                |ui| {
                    field(ui, &tr.t(number), "chl-no", &mut f.number, "");
                    if book_entry {
                        ui.add_space(4.0);
                        para(
                            ui,
                            &tr.t("tds.chl.ddo_serial_hint"),
                            TEXT_META,
                            tokens(ui).text_3,
                        );
                    }
                },
            );
            ui.add_space(8.0);
            pair(
                ui,
                |ui| {
                    field(ui, &tr.t(date), "chl-date", &mut f.date, "");
                    ui.add_space(4.0);
                    para(ui, &tr.t("tds.chl.date_hint"), TEXT_META, tokens(ui).text_3);
                },
                |_| {},
            );
            if book_entry {
                ui.add_space(8.0);
                para(ui, &tr.t("tds.chl.book_note"), TEXT_META, tokens(ui).text_3);
            } else {
                ui.add_space(8.0);
                pair(
                    ui,
                    |ui| {
                        field(ui, &tr.t("tds.chl.cheque"), "chl-cheque", &mut f.cheque, "");
                        ui.add_space(4.0);
                        para(
                            ui,
                            &tr.t("tds.chl.cheque_hint"),
                            TEXT_META,
                            tokens(ui).text_3,
                        );
                    },
                    |ui| {
                        field(
                            ui,
                            &tr.t("tds.chl.cheque_date"),
                            "chl-cheque-date",
                            &mut f.cheque_date,
                            "",
                        );
                    },
                );
            }
            ui.add_space(8.0);
            deposit_fields(ui, &tr, "chl", &mut f.deposit);
            if let Some(late) = shown.late.get(&f.payment) {
                ui.add_space(8.0);
                note(ui, NoteKind::Warn, &late_text(&tr, late));
            }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if button(
                    ui,
                    &tr.t("tds.chl.reconcile"),
                    Some("Alt+R"),
                    ButtonKind::Primary,
                )
                .clicked()
                {
                    clicked.push(Cmd::Reconcile);
                }
                if button(
                    ui,
                    &tr.t("tds.key.cancel"),
                    Some("Esc"),
                    ButtonKind::Secondary,
                )
                .clicked()
                {
                    clicked.push(Cmd::Back);
                }
            });
        });
    }
}

/// The kinds of income a party outside India can be answered with, and their names
/// (round s58: the Part II lines worked out; round s59: a non-resident Indian's investment income).
fn income_choices(tr: &Tr) -> ([Option<NonResidentIncome>; 10], [String; 10]) {
    let incomes = [
        None,
        Some(NonResidentIncome::OtherIncome),
        Some(NonResidentIncome::ForeignCurrencyInterest),
        Some(NonResidentIncome::Royalty),
        Some(NonResidentIncome::RoyaltyAgreementBefore1976),
        Some(NonResidentIncome::TechnicalServices),
        Some(NonResidentIncome::TechnicalServicesAgreementBefore1976),
        Some(NonResidentIncome::DividendProviso),
        Some(NonResidentIncome::OtherDividend),
        Some(NonResidentIncome::InvestmentIncome),
    ];
    let names = [
        tr.t("tds.details.buyer_unanswered"),
        tr.t("tds.role.nr_other_income"),
        tr.t("tds.role.nr_fc_interest"),
        tr.t("tds.role.nr_royalty"),
        tr.t("tds.role.nr_royalty_1976"),
        tr.t("tds.role.nr_fts"),
        tr.t("tds.role.nr_fts_1976"),
        tr.t("tds.role.nr_dividend_proviso"),
        tr.t("tds.role.nr_other_dividend"),
        tr.t("tds.role.nr_investment_income"),
    ];
    (incomes, names)
}

/// The deductee's three answers for a party outside India (s.195), each a list whose first
/// choice is "Not answered"; a click sends the answers with that one changed. The kind of income
/// is last, as the mock has it: its "Other income" is the one option no other list of the form
/// has, so the capture scrolls to it.
fn non_resident_lists(ui: &mut Ui, tr: &Tr, now: NonResidentAnswers, clicked: &mut Vec<Cmd>) {
    let answers = [None, Some(false), Some(true)];
    let names = [
        tr.t("tds.details.buyer_unanswered"),
        tr.t("tds.details.buyer_no"),
        tr.t("tds.details.buyer_yes"),
    ];
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    ui.add_space(10.0);
    let at = answers
        .iter()
        .position(|a| *a == now.treaty_claimed)
        .unwrap_or(0);
    if let Some(i) = plist(ui, &tr.t("tds.role.nr_treaty"), &names, at)
        && let Some(a) = answers.get(i)
    {
        clicked.push(Cmd::SetNonResident(NonResidentAnswers {
            treaty_claimed: *a,
            ..now
        }));
    }
    ui.add_space(10.0);
    let at = answers
        .iter()
        .position(|a| *a == now.within_surcharge_threshold)
        .unwrap_or(0);
    if let Some(i) = plist(ui, &tr.t("tds.role.nr_within"), &names, at)
        && let Some(a) = answers.get(i)
    {
        clicked.push(Cmd::SetNonResident(NonResidentAnswers {
            within_surcharge_threshold: *a,
            ..now
        }));
    }
    // Round s54: the band past the first threshold, which gives the surcharge rate.
    ui.add_space(10.0);
    let bands = [
        None,
        Some(SurchargeBand::Over50LakhTo1Crore),
        Some(SurchargeBand::Over1CroreTo2Crore),
        Some(SurchargeBand::Over2CroreTo10Crore),
        Some(SurchargeBand::Over10Crore),
    ];
    let band_names = [
        tr.t("tds.details.buyer_unanswered"),
        tr.t("tds.role.nr_band_50l"),
        tr.t("tds.role.nr_band_1cr"),
        tr.t("tds.role.nr_band_2cr"),
        tr.t("tds.role.nr_band_10cr"),
    ];
    let band_names: Vec<&str> = band_names.iter().map(String::as_str).collect();
    let at = bands
        .iter()
        .position(|b| *b == now.past_threshold)
        .unwrap_or(0);
    if let Some(i) = plist(ui, &tr.t("tds.role.nr_band"), &band_names, at)
        && let Some(b) = bands.get(i)
    {
        clicked.push(Cmd::SetNonResident(NonResidentAnswers {
            past_threshold: *b,
            ..now
        }));
    }
    ui.add_space(10.0);
    let (incomes, names) = income_choices(tr);
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let at = incomes.iter().position(|a| *a == now.income).unwrap_or(0);
    if let Some(i) = plist(ui, &tr.t("tds.role.nr_income"), &names, at)
        && let Some(income) = incomes.get(i)
    {
        clicked.push(Cmd::SetNonResident(NonResidentAnswers {
            income: *income,
            ..now
        }));
    }
    ui.add_space(4.0);
    para(ui, &tr.t("tds.role.nr_hint"), TEXT_META, tokens(ui).text_3);
}

/// A TCS buyer's answers for a sale to a buyer whose address is outside India, below the
/// specified-person lists (mock `tds.tcs-role-abroad`): whether the year's sums stay within the
/// first surcharge threshold (not answered, yes, no) and, when no, the band; and whether the
/// buyer has a permanent establishment in India (not answered, no, yes). The first two are for
/// the financial year `year` names. A click sends the answer; the engine reads them only for a
/// buyer outside India.
fn tcs_abroad_lists(ui: &mut Ui, tr: &Tr, year: &str, now: RolePick, clicked: &mut Vec<Cmd>) {
    let within_now = now.tcs_surcharge.map(|a| a.within_surcharge_threshold);
    let within = [None, Some(true), Some(false)];
    let names = [
        tr.t("tds.details.buyer_unanswered"),
        tr.t("tds.details.buyer_yes"),
        tr.t("tds.details.buyer_no"),
    ];
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    ui.add_space(10.0);
    let at = within.iter().position(|a| *a == within_now).unwrap_or(0);
    if let Some(i) = plist(
        ui,
        &tr.tf("tds.role.tcs_within", &[("year", year)]),
        &names,
        at,
    ) && let Some(a) = within.get(i)
    {
        clicked.push(Cmd::SetTcsWithin(*a));
    }
    if within_now == Some(false) {
        ui.add_space(10.0);
        let bands = [
            None,
            Some(SurchargeBand::Over50LakhTo1Crore),
            Some(SurchargeBand::Over1CroreTo2Crore),
            Some(SurchargeBand::Over2CroreTo10Crore),
            Some(SurchargeBand::Over10Crore),
        ];
        let band_names = [
            tr.t("tds.details.buyer_unanswered"),
            tr.t("tds.role.nr_band_50l"),
            tr.t("tds.role.nr_band_1cr"),
            tr.t("tds.role.nr_band_2cr"),
            tr.t("tds.role.nr_band_10cr"),
        ];
        let band_names: Vec<&str> = band_names.iter().map(String::as_str).collect();
        let band_now = now.tcs_surcharge.and_then(|a| a.past_threshold);
        let at = bands.iter().position(|b| *b == band_now).unwrap_or(0);
        if let Some(i) = plist(
            ui,
            &tr.tf("tds.role.tcs_band", &[("year", year)]),
            &band_names,
            at,
        ) && let Some(b) = bands.get(i)
        {
            clicked.push(Cmd::SetTcsBand(*b));
        }
    }
    let establishment = [None, Some(false), Some(true)];
    let names = [
        tr.t("tds.details.buyer_unanswered"),
        tr.t("tds.details.buyer_no"),
        tr.t("tds.details.buyer_yes"),
    ];
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    ui.add_space(10.0);
    let at = establishment
        .iter()
        .position(|a| *a == now.permanent_establishment)
        .unwrap_or(0);
    if let Some(i) = plist(ui, &tr.t("tds.role.tcs_pe"), &names, at)
        && let Some(a) = establishment.get(i)
    {
        clicked.push(Cmd::SetPermanentEstablishment(*a));
    }
    ui.add_space(4.0);
    para(
        ui,
        &tr.t("tds.role.tcs_abroad_hint"),
        TEXT_META,
        tokens(ui).text_3,
    );
}

/// A Government office's statement fields: its category (a list whose first choice is "Not
/// answered"), the State of a State one, its ministry, PAO and DDO codes and registration
/// numbers, and its AIN, each typed (round s62).
#[allow(
    clippy::too_many_lines,
    reason = "the Government statement fields, in the mock's order"
)]
fn government_fields(ui: &mut Ui, tr: &Tr, g: &mut super::GovernmentForm, clicked: &mut Vec<Cmd>) {
    ui.add_space(10.0);
    let categories: Vec<Option<GovernmentCategory>> = std::iter::once(None)
        .chain(GovernmentCategory::ALL.into_iter().map(Some))
        .collect();
    let names: Vec<String> = categories
        .iter()
        .map(|c| match c {
            None => tr.t("tds.details.buyer_unanswered"),
            Some(GovernmentCategory::Central) => tr.t("tds.gov.central"),
            Some(GovernmentCategory::State) => tr.t("tds.gov.state"),
            Some(GovernmentCategory::StatutoryCentral) => tr.t("tds.gov.statutory_central"),
            Some(GovernmentCategory::StatutoryState) => tr.t("tds.gov.statutory_state"),
            Some(GovernmentCategory::AutonomousCentral) => tr.t("tds.gov.autonomous_central"),
            Some(GovernmentCategory::AutonomousState) => tr.t("tds.gov.autonomous_state"),
            Some(GovernmentCategory::LocalCentral) => tr.t("tds.gov.local_central"),
            Some(GovernmentCategory::LocalState) => tr.t("tds.gov.local_state"),
        })
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let at = categories
        .iter()
        .position(|c| *c == g.category)
        .unwrap_or(0);
    if let Some(i) = plist(ui, &tr.t("tds.gov.category"), &names, at)
        && let Some(c) = categories.get(i)
    {
        clicked.push(Cmd::SetGovernmentCategory(*c));
    }
    ui.add_space(8.0);
    let state = super::typed_state(&g.state);
    pair(
        ui,
        |ui| {
            field(
                ui,
                &tr.t("tds.gov.state_code"),
                "gov-state",
                &mut g.state,
                "",
            );
            ui.add_space(4.0);
            let hint = match state {
                Ok(Some(s)) => s.name().to_owned(),
                Ok(None) | Err(()) => tr.t("tds.gov.state_hint"),
            };
            para(ui, &hint, TEXT_META, tokens(ui).text_3);
        },
        |ui| {
            field(
                ui,
                &tr.t("tds.gov.ministry"),
                "gov-ministry",
                &mut g.ministry,
                "",
            );
            ui.add_space(4.0);
            para(
                ui,
                &tr.t("tds.gov.ministry_hint"),
                TEXT_META,
                tokens(ui).text_3,
            );
        },
    );
    ui.add_space(8.0);
    field(
        ui,
        &tr.t("tds.gov.ministry_other"),
        "gov-ministry-other",
        &mut g.ministry_other,
        "",
    );
    for (left, left_id, right, right_id, a, b) in [
        (
            "tds.gov.pao_code",
            "gov-pao",
            "tds.gov.pao_registration",
            "gov-pao-reg",
            &mut g.pao_code,
            &mut g.pao_registration,
        ),
        (
            "tds.gov.ddo_code",
            "gov-ddo",
            "tds.gov.ddo_registration",
            "gov-ddo-reg",
            &mut g.ddo_code,
            &mut g.ddo_registration,
        ),
    ] {
        ui.add_space(8.0);
        pair(
            ui,
            |ui| field(ui, &tr.t(left), left_id, a, ""),
            |ui| field(ui, &tr.t(right), right_id, b, ""),
        );
    }
    ui.add_space(8.0);
    field(ui, &tr.t("tds.gov.ain"), "gov-ain", &mut g.ain, "");
    ui.add_space(4.0);
    para(ui, &tr.t("tds.gov.ain_hint"), TEXT_META, tokens(ui).text_3);
    ui.add_space(4.0);
    para(ui, &tr.t("tds.gov.needs"), TEXT_META, tokens(ui).text_3);
}

/// Room the statement card's title and first field take, in points.
const STATEMENT_HEAD: f32 = 100.0;

/// Whether a statement card that starts at `card_top` must be scrolled up to be seen: its title
/// and first field do not show above `view_bottom`. A card already in view leaves the page where
/// it is, so what sits above it (the deductions behind a refusal) stays in view.
fn statement_needs_reveal(card_top: f32, view_bottom: f32) -> bool {
    card_top + STATEMENT_HEAD > view_bottom
}

/// Whether a contractor's transporter's declaration is held for the year `year`.
fn transporter_list(ui: &mut Ui, tr: &Tr, year: &str, held: bool, clicked: &mut Vec<Cmd>) {
    ui.add_space(10.0);
    let names = [
        tr.t("tds.role.transporter_no"),
        tr.t("tds.role.transporter_yes"),
    ];
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    if let Some(i) = plist(
        ui,
        &tr.tf("tds.role.transporter", &[("year", year)]),
        &names,
        usize::from(held),
    ) {
        clicked.push(Cmd::SetTransporter(i == 1));
    }
    ui.add_space(4.0);
    para(
        ui,
        &tr.t("tds.role.transporter_hint"),
        TEXT_META,
        tokens(ui).text_3,
    );
}

/// The quarter's sums with no tax on them, which have no row in the return.
fn untaxed_note(ui: &mut Ui, tr: &Tr, sums: &[UntaxedSum]) {
    if sums.is_empty() {
        return;
    }
    ui.add_space(SPACE_3);
    note_with_icon(
        ui,
        NoteKind::Info,
        crate::ui::icon::Icon::Info,
        |ui, ink| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(tr.t("tds.ret.untaxed"))
                        .font(bold_font(ui, TEXT_BODY))
                        .color(ink),
                );
                for sum in sums {
                    ui.label(para_text(&sum.text(), TEXT_BODY, ink));
                }
            });
        },
    );
}

#[cfg(test)]
mod reveal_tests {
    use super::statement_needs_reveal;

    #[test]
    fn the_statement_card_is_scrolled_to_only_when_its_head_is_out_of_view() {
        // s31 recapture: scrolling to the card on every open hid the deductions table above the
        // refusal (`tds.statement-refused`), which the mock keeps in view. derived: the card's
        // title and first field take about 100 points; while they show above the bottom of the
        // view the page is left where it is, and only a card further down is brought up (the
        // Form 27Q statement in `tds.statement-27q`).
        assert!(!statement_needs_reveal(340.0, 480.0));
        assert!(statement_needs_reveal(420.0, 480.0));
        assert!(statement_needs_reveal(900.0, 480.0));
    }
}
