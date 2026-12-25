//! Drawing the payroll screen's tabs, as the mock's `payroll.*` states lay them out.

#![allow(clippy::float_arithmetic, reason = "layout in points")]

use egui::{Align, Align2, Layout, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use ledgerly_api::payroll::reports::{PaySlip, SlipLine};
use ledgerly_api::payroll::rules::Process;
use ledgerly_api::payroll::rules::masters::{EmployeeId, PayHeadType};
use ledgerly_core::{Date, Decimal, DrCr, LedgerId, Outcome, Paise, Unsupported};

use super::fetch::PayrollData;
use super::{Cmd, PayrollFeed, PayrollScreen, PayrollTab};
use crate::i18n::Tr;
use crate::screens::home::draw::{split, title};
use crate::screens::voucher_sheet::FIELD_HEIGHT;
use crate::theme::{RADIUS_S, SPACE_3, TEXT_BODY, TEXT_INPUT, TEXT_META, border_width};
use crate::ui::button::{ButtonKind, button};
use crate::ui::card::{card, card_flush};
use crate::ui::keycap::keycap;
use crate::ui::mock_table::{self, Cell, Width};
use crate::ui::note::{NoteKind, note, note_with_icon};
use crate::ui::table::{paint_engine_tag, paint_total_rules};
use crate::ui::{bold_font, kind, para, para_text, tokens};

/// What a figure the engine did not work out shows.
const DASH: &str = "\u{2014}";

/// A cell of right-aligned body text (`td.num`).
pub(super) fn num_text<'a>(value: String) -> Cell<'a> {
    Box::new(move |ui| {
        let t = tokens(ui);
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            ui.label(para_text(&value, TEXT_BODY, t.text));
        });
    })
}

/// A cell of bold text, for a total line.
pub(super) fn bold<'a>(value: String) -> Cell<'a> {
    Box::new(move |ui| {
        let t = tokens(ui);
        ui.label(
            RichText::new(value)
                .font(bold_font(ui, TEXT_BODY))
                .color(t.text),
        );
    })
}

/// A cell of right-aligned bold text, for a total line.
pub(super) fn bold_num<'a>(value: String) -> Cell<'a> {
    Box::new(move |ui| {
        let t = tokens(ui);
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            ui.label(
                RichText::new(value)
                    .font(bold_font(ui, TEXT_BODY))
                    .color(t.text),
            );
        });
    })
}

pub(super) fn amount(p: Paise) -> String {
    crate::ui::format::amount(p)
}

/// An amount the engine may not have given: empty when it did not.
fn maybe(p: Option<Paise>) -> String {
    p.map_or_else(String::new, amount)
}

pub(super) fn day(d: Date, tr: &Tr) -> String {
    crate::ui::format::date_in(d, tr)
}

/// "November 2026".
pub(super) fn month_year(d: Date, tr: &Tr) -> String {
    format!(
        "{} {}",
        crate::ui::format::month_name_in(d.month(), tr),
        d.year()
    )
}

/// A count of days as the engine gave it; empty for none (the mock leaves a zero blank).
fn days(d: Decimal) -> String {
    if d.is_zero() {
        String::new()
    } else {
        d.normalize().to_string()
    }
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

/// A box drawn like an input, showing `value` under `label`; true when it was clicked.
fn field_box(ui: &mut Ui, label: &str, value: &str) -> bool {
    let mut clicked = false;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        let t = tokens(ui);
        ui.label(para_text(label, TEXT_META, t.text_2));
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), FIELD_HEIGHT), Sense::click());
        let painter = ui.painter();
        painter.rect_filled(rect, RADIUS_S, t.surface);
        painter.rect_stroke(
            rect,
            RADIUS_S,
            Stroke::new(border_width(kind(ui)), t.border_strong),
            StrokeKind::Inside,
        );
        painter.text(
            pos2(rect.left() + 10.0, rect.center().y),
            Align2::LEFT_CENTER,
            value,
            egui::FontId::proportional(TEXT_INPUT),
            t.text,
        );
        clicked = response.clicked();
    });
    clicked
}

/// A field typed in under `label`, as the mock's `fld`; true when it gave up the keyboard (Enter
/// or Tab), so what was typed is processed.
fn typed_input(ui: &mut Ui, label: &str, value: &mut String) -> bool {
    let mut done = false;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        let t = tokens(ui);
        ui.label(para_text(label, TEXT_META, t.text_2));
        done = crate::screens::masters::form_ui::input(ui, label, value).lost_focus();
    });
    done
}

/// The fields for the amounts typed for the voucher, two on a line; whether one gave up the
/// keyboard (Enter or Tab), so the voucher is filled with it.
fn typed_fields(ui: &mut Ui, data: &PayrollData, typed: &mut super::TypedAmounts, tr: &Tr) -> bool {
    if data.typed_heads.is_empty() {
        return false;
    }
    let mut done = false;
    ui.add_space(12.0);
    ui.label(para_text(
        &tr.t("payroll.process.typed_title"),
        TEXT_META,
        tokens(ui).text_2,
    ));
    let mut field = |ui: &mut Ui, of: &(EmployeeId, LedgerId)| {
        let label = super::process_typed::field_label(data, *of, tr);
        done |= typed_input(ui, &label, typed.text_mut(of.0, of.1));
    };
    for line in data.typed_heads.chunks(2) {
        ui.add_space(8.0);
        let (first, second) = (line.first(), line.get(1));
        // One closure at a time borrows the fields, so the second column follows the first.
        let width = (ui.available_width() - 12.0) / 2.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            for of in first.into_iter().chain(second) {
                ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(width);
                    field(ui, of);
                });
            }
        });
    }
    done
}

/// Two columns side by side, as the mock's `grid g2`.
pub(super) fn pair(ui: &mut Ui, left: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) {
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

/// A table whose last line is a total: the double rule under it and, when `tag` is given, the
/// engine tag after that label.
pub(super) fn total_table<'a>(
    ui: &mut Ui,
    widths: &[Width],
    head: &[String],
    mut rows: Vec<Vec<Cell<'a>>>,
    total: Vec<Cell<'a>>,
    selected: Option<usize>,
    tag: Option<&str>,
) {
    let head: Vec<&str> = head.iter().map(String::as_str).collect();
    rows.push(total);
    let (_, lines) = mock_table::table_rows(ui, widths, Some(&head), rows, selected);
    if let Some(line) = lines.last() {
        paint_total_rules(ui, *line);
        if let Some(label) = tag {
            paint_engine_tag(ui, *line, label, &bold_font(ui, TEXT_BODY));
        }
    }
}

/// A heading inside a flush card (`h2` with `padding:12px 16px 0`).
pub(super) fn flush_title(ui: &mut Ui, text: &str) {
    egui::Frame::new()
        .inner_margin(egui::Margin {
            left: 16,
            right: 16,
            top: 12,
            bottom: 8,
        })
        .show(ui, |ui| title(ui, text));
}

/// A line of meta text in a flush card (`p.meta` with `padding:10px 16px`).
pub(super) fn flush_meta(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(16, 10))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                add(ui);
            });
        });
}

/// Whether a pay head goes on the earnings side of the slip.
fn is_plus(kind: PayHeadType) -> Option<bool> {
    match kind {
        PayHeadType::Earnings | PayHeadType::Reimbursements => Some(true),
        PayHeadType::Deductions
        | PayHeadType::LoansAndAdvances
        | PayHeadType::EmployeeStatutoryDeductions => Some(false),
        PayHeadType::EmployerStatutoryContributions
        | PayHeadType::EmployerOtherCharges
        | PayHeadType::Gratuity
        | PayHeadType::NotApplicable => None,
    }
}

/// An employee's name; its number when the masters have no such employee.
fn name_of(data: &PayrollData, id: ledgerly_api::payroll::rules::masters::EmployeeId) -> String {
    data.employees
        .get(&id)
        .map_or_else(|| id.0.to_string(), |e| e.name.clone())
}

/// A pay head's name on the pay slip: its "Name to be displayed in payslip" when it has one,
/// else its ledger's name (help, read 2026-11-30:
/// <https://help.tallysolutions.com/earnings-pay-head-with-calculation-type-as-attendance-payroll/>).
fn slip_name(data: &PayrollData, pay_head: LedgerId) -> String {
    match data.masters.pay_heads.get(&pay_head) {
        Some(h) if !h.payslip_name.is_empty() => h.payslip_name.clone(),
        Some(_) | None => data.names.get(&pay_head).cloned().unwrap_or_default(),
    }
}

impl PayrollScreen {
    /// Draws the screen and returns what was clicked.
    pub(super) fn draw(&mut self, ui: &mut Ui) -> Vec<Cmd> {
        let mut clicked = Vec::new();
        self.draw_head(ui, &mut clicked);
        // The F4 and Alt+F2 lists open under the tabs.
        let below_tabs = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(360.0, 0.0));
        if let Some((text, bad)) = &self.notice {
            let kind_of = if *bad { NoteKind::Bad } else { NoteKind::Ok };
            note(ui, kind_of, text);
            ui.add_space(SPACE_3);
        }
        let feed = std::mem::replace(&mut self.feed, PayrollFeed::Loading);
        egui::ScrollArea::vertical()
            .id_salt("payroll-body")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.draw_features(ui, &mut clicked) {
                    return;
                }
                match &feed {
                    PayrollFeed::NotMaintained { .. } => self.draw_not_maintained(ui),
                    PayrollFeed::Loading => {
                        let what = self.tr.t("payroll.title");
                        card(ui, |ui| {
                            crate::ui::skeleton::form(
                                ui,
                                &crate::ui::skeleton::loading(&what),
                                6,
                                2,
                            );
                        });
                    }
                    PayrollFeed::Failed(text) => {
                        note(ui, NoteKind::Bad, text);
                    }
                    PayrollFeed::NotSet { deductor, .. } => {
                        if self.masters.settings().is_some() {
                            let none = ledgerly_api::payroll::masters::PayrollMasters::default();
                            let cmds = super::masters_draw::draw(
                                ui,
                                &mut self.masters,
                                (&none, deductor.as_deref()),
                                &self.tr,
                            );
                            clicked.extend(cmds.into_iter().map(Cmd::Master));
                        } else {
                            self.draw_not_set(ui, &mut clicked);
                        }
                    }
                    PayrollFeed::Ready(data) => match self.tab {
                        PayrollTab::PaySheet => self.draw_sheet(ui, data),
                        PayrollTab::PaySlip => self.draw_slip(ui, data),
                        PayrollTab::Attendance => self.draw_attendance(ui, data, &mut clicked),
                        PayrollTab::Process => self.draw_process_tab(ui, data, &mut clicked),
                        PayrollTab::Statutory => self.draw_statutory(ui, data),
                        PayrollTab::IncomeTax => self.draw_income_tax(ui, data, &mut clicked),
                        PayrollTab::Masters if self.multi.is_some() => {
                            if let Some(mc) = self.multi.as_mut() {
                                let cmds =
                                    super::multi_create_draw::draw(ui, mc, &data.masters, &self.tr);
                                clicked.extend(cmds.into_iter().map(Cmd::Multi));
                            }
                        }
                        PayrollTab::Masters => {
                            let cmds = super::masters_draw::draw(
                                ui,
                                &mut self.masters,
                                (&data.masters, data.deductor.as_ref()),
                                &self.tr,
                            );
                            clicked.extend(cmds.into_iter().map(Cmd::Master));
                        }
                    },
                }
            });
        self.feed = feed;
        self.draw_pick(ui, below_tabs);
        clicked
    }

    fn draw_head(&self, ui: &mut Ui, clicked: &mut Vec<Cmd>) {
        let tr = &self.tr;
        let subtitle = self.subtitle_text(tr);
        // With no payroll set up there is nothing to process: the button is disabled and says
        // why on hover (UX review F-21).
        let unset = matches!(
            self.feed,
            PayrollFeed::NotSet { .. } | PayrollFeed::NotMaintained { .. }
        );
        crate::ui::page_head::page_head(ui, &tr.t("payroll.title"), Some(&subtitle), |ui| {
            let response = ui
                .add_enabled_ui(!unset, |ui| {
                    button(
                        ui,
                        &tr.t("payroll.tab.process"),
                        Some("Ctrl+F4"),
                        ButtonKind::Secondary,
                    )
                })
                .inner;
            if unset {
                response.on_disabled_hover_text(tr.t("payroll.process.unset_reason"));
            } else if response.clicked() {
                clicked.push(Cmd::Process);
            }
        });
        if matches!(
            self.feed,
            PayrollFeed::NotSet { .. } | PayrollFeed::NotMaintained { .. }
        ) {
            return;
        }
        let labels = [
            tr.t("payroll.tab.pay_sheet"),
            tr.t("payroll.tab.pay_slip"),
            tr.t("payroll.tab.attendance"),
            tr.t("payroll.tab.process"),
            tr.t("payroll.tab.statutory"),
            tr.t("payroll.tab.income_tax"),
            tr.t("payroll.tab.masters"),
        ];
        let items: Vec<(&str, &str)> = labels
            .iter()
            .map(String::as_str)
            .zip(["1", "2", "3", "4", "5", "6", "7"])
            .collect();
        let r = crate::ui::tabs::tabs_with_keys(ui, &items, self.tab.index());
        if let Some(tab) = r.clicked.and_then(|i| PayrollTab::ALL.get(i)) {
            clicked.push(Cmd::Tab(*tab));
        }
    }

    /// The engine's refusal, in a warn note (the mock's "Not shown: ...").
    fn refused(&self, ui: &mut Ui, u: &Unsupported) {
        let text = self.tr.tf(
            "payroll.not_shown",
            &[("what", &u.what), ("reason", &u.reason)],
        );
        note_with_icon(
            ui,
            NoteKind::Warn,
            crate::ui::icon::Icon::Alert,
            |ui, ink| {
                ui.add(egui::Label::new(para_text(&text, TEXT_BODY, ink)).wrap());
            },
        );
    }

    /// Draws the open F11 form in place of the tab; whether one is open.
    fn draw_features(&self, ui: &mut Ui, clicked: &mut Vec<Cmd>) -> bool {
        let Some(form) = self.features.as_ref() else {
            return false;
        };
        let cmds = super::features::draw(ui, form, &self.tr);
        clicked.extend(cmds.into_iter().map(Cmd::Feature));
        true
    }

    fn draw_not_maintained(&self, ui: &mut Ui) {
        let tr = &self.tr;
        let warning = tr.t("payroll.not_maintained.note");
        let steps = [
            tr.t("payroll.not_maintained.step1"),
            tr.t("payroll.not_maintained.step2"),
            tr.t("payroll.not_maintained.step3"),
        ];
        split(
            ui,
            |ui| {
                note_with_icon(
                    ui,
                    NoteKind::Warn,
                    crate::ui::icon::Icon::Alert,
                    |ui, ink| {
                        ui.add(egui::Label::new(para_text(&warning, TEXT_BODY, ink)).wrap());
                    },
                );
            },
            |ui| {
                card(ui, |ui| {
                    title(ui, &tr.t("payroll.not_maintained.title"));
                    bullets(ui, &steps);
                });
            },
        );
    }

    /// No payroll settings yet: the neutral empty state (an icon, one sentence, the action with
    /// its key) and what payroll needs beside it. Nothing here is a warning (UX review F-21).
    fn draw_not_set(&self, ui: &mut Ui, clicked: &mut Vec<Cmd>) {
        let tr = &self.tr;
        let needs = [
            tr.t("payroll.off.need1"),
            tr.t("payroll.off.need2"),
            tr.t("payroll.off.need3"),
        ];
        split(
            ui,
            |ui| {
                card(ui, |ui| {
                    if crate::ui::empty::empty_state_with_icon(
                        ui,
                        Some(crate::ui::icon::Icon::Users),
                        &tr.t("payroll.off.empty_title"),
                        &tr.t("payroll.off.empty_text"),
                        Some((None, &tr.t("payroll.off.empty_action"), "Ctrl+Enter")),
                    ) {
                        clicked.push(Cmd::Settings);
                    }
                });
            },
            |ui| {
                card(ui, |ui| {
                    title(ui, &tr.t("payroll.off.title"));
                    bullets(ui, &needs);
                });
            },
        );
    }

    /// The period and group line over the pay sheet, attendance and statutory tabs.
    fn period_line(&self, ui: &mut Ui, data: &PayrollData) {
        let tr = &self.tr;
        let s = &data.selection;
        let text = tr.tf(
            "payroll.period",
            &[
                ("from", &day(s.period.0, tr)),
                ("to", &day(s.period.1, tr)),
                ("group", &self.group_name(data, s.group)),
            ],
        );
        let t = tokens(ui);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(para_text(&text, TEXT_META, t.text_2));
            keycap(ui, "Alt+F2");
            ui.label(para_text(&tr.t("payroll.line.period"), TEXT_META, t.text_2));
            keycap(ui, "F4");
            ui.label(para_text(&tr.t("payroll.line.group"), TEXT_META, t.text_2));
        });
        ui.add_space(10.0);
    }

    fn draw_sheet(&self, ui: &mut Ui, data: &PayrollData) {
        let tr = &self.tr;
        self.period_line(ui, data);
        let sheet = match &data.sheet {
            Outcome::Value(s) => s,
            Outcome::Unsupported(u) => {
                self.refused(ui, u);
                return;
            }
        };
        card_flush(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            if sheet.rows.is_empty() {
                flush_meta(ui, |ui| {
                    ui.label(para_text(
                        &tr.t("payroll.sheet.none"),
                        TEXT_META,
                        tokens(ui).text_3,
                    ));
                });
                return;
            }
            let mut head = vec![tr.t("payroll.col.employee")];
            head.extend(
                sheet
                    .pay_heads
                    .iter()
                    .map(|h| data.names.get(h).cloned().unwrap_or_default()),
            );
            head.push(tr.t("payroll.col.net"));
            let mut widths = vec![Width::Fixed(120.0)];
            widths.extend(sheet.pay_heads.iter().map(|_| Width::Rest));
            widths.push(Width::Rest);
            let rows = sheet
                .rows
                .iter()
                .map(|r| {
                    let mut cells = vec![mock_table::text_owned(name_of(data, r.employee))];
                    cells.extend(r.amounts.iter().map(|a| num_text(maybe(*a))));
                    cells.push(num_text(amount(r.net)));
                    cells
                })
                .collect();
            let label = tr.t("payroll.total");
            let mut total = vec![bold(label.clone())];
            total.extend(sheet.totals.iter().map(|a| bold_num(amount(*a))));
            total.push(bold_num(amount(sheet.net)));
            let selected = Some(self.row.min(sheet.rows.len().saturating_sub(1)));
            total_table(ui, &widths, &head, rows, total, selected, Some(&label));
            let line = tr.tf(
                "payroll.sheet.foot",
                &[
                    ("earnings", &amount(sheet.earnings)),
                    ("deductions", &amount(sheet.deductions)),
                ],
            );
            flush_meta(ui, |ui| {
                let t = tokens(ui);
                ui.label(para_text(&line, TEXT_META, t.text_2));
                keycap(ui, "Enter");
                ui.label(para_text(&tr.t("payroll.sheet.opens"), TEXT_META, t.text_2));
            });
        });
    }

    /// One side of the slip (earnings or deductions): its lines and its total.
    fn slip_side(
        &self,
        ui: &mut Ui,
        data: &PayrollData,
        lines: &[&SlipLine],
        (head, total_label): (String, String),
        (month, year): (Paise, Option<Paise>),
    ) {
        let tr = &self.tr;
        let head = [
            head,
            tr.t("payroll.col.this_month"),
            tr.t("payroll.col.ytd"),
        ];
        let widths = [Width::Rest, Width::Fixed(100.0), Width::Fixed(100.0)];
        let rows = lines
            .iter()
            .map(|l| {
                vec![
                    mock_table::text_owned(slip_name(data, l.pay_head)),
                    num_text(amount(l.amount)),
                    num_text(amount(l.year_to_date)),
                ]
            })
            .collect();
        let total = vec![
            bold(total_label),
            bold_num(amount(month)),
            bold_num(maybe(year)),
        ];
        total_table(ui, &widths, &head, rows, total, None, None);
    }

    #[allow(
        clippy::too_many_lines,
        reason = "the slip's two sides, the net salary and the attendance card, in the mock's order"
    )]
    fn draw_slip(&self, ui: &mut Ui, data: &PayrollData) {
        let tr = &self.tr;
        let slip: &PaySlip = match &data.slip {
            Some(Outcome::Value(s)) => s,
            Some(Outcome::Unsupported(u)) => {
                self.refused(ui, u);
                return;
            }
            None => {
                note(ui, NoteKind::Warn, &tr.t("payroll.slip.no_employee"));
                return;
            }
        };
        let year = match &data.slip_year {
            Some(Outcome::Value(y)) => Some(y),
            Some(Outcome::Unsupported(_)) | None => None,
        };
        let (plus, minus): (Vec<&SlipLine>, Vec<&SlipLine>) = {
            let shown: Vec<&SlipLine> = slip
                .lines
                .iter()
                .filter(|l| is_plus(l.kind).is_some())
                .collect();
            shown
                .into_iter()
                .partition(|l| is_plus(l.kind) == Some(true))
        };
        let employee = data.employees.get(&slip.employee);
        split(
            ui,
            |ui| {
                card(ui, |ui| {
                    title(
                        ui,
                        &tr.tf(
                            "payroll.slip.title",
                            &[("month", &month_year(slip.from, tr))],
                        ),
                    );
                    if let Some(e) = employee {
                        let group = self.group_name(data, e.group);
                        let meta = tr.tf(
                            "payroll.slip.meta",
                            &[
                                ("name", &e.name),
                                ("number", &e.number),
                                ("designation", &e.designation),
                                ("group", &group),
                                ("pan", e.pan.shown()),
                                ("pf", &e.pf.pf_number),
                            ],
                        );
                        para(ui, &meta, TEXT_META, tokens(ui).text_2);
                        ui.add_space(10.0);
                    }
                    pair(
                        ui,
                        |ui| {
                            self.slip_side(
                                ui,
                                data,
                                &plus,
                                (
                                    tr.t("payroll.col.earnings"),
                                    tr.t("payroll.slip.total_earnings"),
                                ),
                                (slip.earnings, year.map(|y| y.earnings)),
                            );
                        },
                        |ui| {
                            self.slip_side(
                                ui,
                                data,
                                &minus,
                                (
                                    tr.t("payroll.col.deductions"),
                                    tr.t("payroll.slip.total_deductions"),
                                ),
                                (slip.deductions, year.map(|y| y.deductions)),
                            );
                        },
                    );
                    ui.add_space(12.0);
                    let label = tr.t("payroll.col.net");
                    let widths = [Width::Rest, Width::Fixed(100.0), Width::Fixed(100.0)];
                    let rows = vec![vec![
                        bold(label.clone()),
                        bold_num(amount(slip.net)),
                        bold_num(maybe(year.map(|y| y.net))),
                    ]];
                    let (_, lines) = mock_table::table_rows(ui, &widths, None, rows, None);
                    if let Some(line) = lines.last() {
                        paint_total_rules(ui, *line);
                        paint_engine_tag(ui, *line, &label, &bold_font(ui, TEXT_BODY));
                    }
                });
            },
            |ui| {
                card(ui, |ui| {
                    title(ui, &tr.t("payroll.slip.attendance"));
                    let head = [
                        tr.t("payroll.col.type"),
                        tr.t("payroll.col.this_month"),
                        tr.t("payroll.col.ytd"),
                    ];
                    let head: Vec<&str> = head.iter().map(String::as_str).collect();
                    let widths = [Width::Rest, Width::Fixed(96.0), Width::Fixed(96.0)];
                    let rows = slip
                        .attendance
                        .iter()
                        .map(|(ty, value)| {
                            let ytd = slip
                                .attendance_year_to_date
                                .get(ty)
                                .map_or_else(String::new, |d| d.normalize().to_string());
                            vec![
                                mock_table::text_owned(
                                    data.attendance_types.get(ty).cloned().unwrap_or_default(),
                                ),
                                num_text(value.normalize().to_string()),
                                num_text(ytd),
                            ]
                        })
                        .collect();
                    mock_table::table(ui, &widths, Some(&head), rows);
                    ui.add_space(10.0);
                    let t = tokens(ui);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.label(para_text(&tr.t("payroll.slip.read"), TEXT_META, t.text_2));
                        keycap(ui, "F4");
                        ui.label(para_text(
                            &tr.t("payroll.key.another_employee"),
                            TEXT_META,
                            t.text_2,
                        ));
                    });
                });
            },
        );
    }

    fn draw_attendance(&mut self, ui: &mut Ui, data: &PayrollData, clicked: &mut Vec<Cmd>) {
        let mut acts = Vec::new();
        if let Some(heading) = self.attendance.form_title(&self.tr) {
            let tr = self.tr.clone();
            if let Some(form) = self.attendance.form_mut() {
                super::attendance_draw::form(ui, &heading, form, &data.masters, &tr, &mut acts);
            }
            clicked.extend(acts.into_iter().map(Cmd::Attend));
            return;
        }
        let tr = &self.tr;
        self.period_line(ui, data);
        if let Some(number) = self.attendance.asking() {
            let name = super::attendance_tab::voucher_name(number, tr);
            super::attendance_draw::question(ui, &name, tr, &mut acts);
            ui.add_space(SPACE_3);
        }
        let listed =
            super::attendance_tab::in_period(&data.attendance_vouchers, data.selection.period);
        let row = self.attendance.row();
        let sheet = &data.attendance;
        split(
            ui,
            |ui| {
                card_flush(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    if sheet.rows.is_empty() {
                        flush_meta(ui, |ui| {
                            ui.label(para_text(
                                &tr.t("payroll.attendance.none"),
                                TEXT_META,
                                tokens(ui).text_3,
                            ));
                        });
                        return;
                    }
                    let mut head = vec![tr.t("payroll.col.employee")];
                    head.extend(
                        sheet
                            .types
                            .iter()
                            .map(|t| data.attendance_types.get(t).cloned().unwrap_or_default()),
                    );
                    let mut widths = vec![Width::Rest];
                    widths.extend(sheet.types.iter().map(|_| Width::Fixed(110.0)));
                    let rows = sheet
                        .rows
                        .iter()
                        .map(|(e, values)| {
                            let mut cells = vec![mock_table::text_owned(name_of(data, *e))];
                            cells.extend(values.iter().map(|v| num_text(days(*v))));
                            cells
                        })
                        .collect();
                    let mut total = vec![bold(tr.t("payroll.total"))];
                    total.extend(sheet.totals.iter().map(|v| bold_num(days(*v))));
                    total_table(ui, &widths, &head, rows, total, Some(0), None);
                });
            },
            |ui| super::attendance_draw::list_card(ui, &listed, row, tr),
        );
        clicked.extend(acts.into_iter().map(Cmd::Attend));
    }

    fn draw_process_tab(&mut self, ui: &mut Ui, data: &PayrollData, clicked: &mut Vec<Cmd>) {
        let mut dates = std::mem::take(&mut self.dates);
        let mut typed = std::mem::take(&mut self.typed);
        self.draw_process(ui, data, (&mut dates, &mut typed), clicked);
        (self.dates, self.typed) = (dates, typed);
    }

    #[allow(
        clippy::too_many_lines,
        reason = "the four fields, the working, the journal and the auto-fill card, in the mock's order"
    )]
    fn draw_process(
        &self,
        ui: &mut Ui,
        data: &PayrollData,
        (dates, typed): (&mut super::ProcessDates, &mut super::TypedAmounts),
        clicked: &mut Vec<Cmd>,
    ) {
        // Enter moves from field to field, as on the masters' forms; past the last it leaves it.
        let form = crate::screens::masters::form_ui::form_id();
        if crate::ui::form::keys(ui, form) == crate::ui::form::FormKey::PastLast {
            ui.ctx().memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
        }
        let tr = &self.tr;
        let s = &data.selection;
        let process = process_label(s.process, tr);
        let group = self.group_name(data, s.process_group);
        split(
            ui,
            |ui| {
                card(ui, |ui| {
                    title(
                        ui,
                        &tr.tf(
                            "payroll.process.title",
                            &[
                                ("process", &process),
                                ("group", &group),
                                ("month", &month_year(s.process_period.0, tr)),
                            ],
                        ),
                    );
                    let ledger = data
                        .ledger
                        .and_then(|l| data.names.get(&l).cloned())
                        .unwrap_or_else(|| DASH.to_owned());
                    let (mut by_process, mut by_group) = (false, false);
                    pair(
                        ui,
                        |ui| by_process = field_box(ui, &tr.t("payroll.process.for"), &process),
                        |ui| by_group = field_box(ui, &tr.t("payroll.process.group"), &group),
                    );
                    if by_process {
                        clicked.push(Cmd::NextProcess);
                    }
                    if by_group {
                        clicked.push(Cmd::Next);
                    }
                    ui.add_space(8.0);
                    let (mut from_done, mut to_done) = (false, false);
                    pair(
                        ui,
                        |ui| {
                            from_done =
                                typed_input(ui, &tr.t("payroll.process.from"), &mut dates.from);
                        },
                        |ui| {
                            to_done = typed_input(ui, &tr.t("payroll.process.to"), &mut dates.to);
                        },
                    );
                    if from_done || to_done {
                        clicked.push(Cmd::ProcessDates);
                    }
                    ui.add_space(8.0);
                    let (mut by_ledger, mut date_done) = (false, false);
                    pair(
                        ui,
                        |ui| {
                            by_ledger = field_box(ui, &tr.t("payroll.process.ledger"), &ledger);
                        },
                        |ui| {
                            date_done =
                                typed_input(ui, &tr.t("payroll.process.date"), &mut dates.voucher);
                        },
                    );
                    if by_ledger {
                        clicked.push(Cmd::Ledgers);
                    }
                    if date_done {
                        clicked.push(Cmd::ProcessDates);
                    }
                    if typed_fields(ui, data, typed, tr) {
                        clicked.push(Cmd::Typed);
                    }
                    ui.add_space(12.0);
                    match &data.draft {
                        None => {
                            let key = if data.payroll_ledgers.is_empty() {
                                "payroll.process.no_ledger_made"
                            } else {
                                "payroll.process.no_ledger"
                            };
                            note(ui, NoteKind::Warn, &tr.t(key));
                        }
                        Some(Outcome::Unsupported(u)) => self.refused(ui, u),
                        Some(Outcome::Value(draft)) => {
                            self.draft_tables(ui, data, draft);
                            ui.add_space(12.0);
                            if typed_input(
                                ui,
                                &tr.t("payroll.process.narration"),
                                &mut dates.narration,
                            ) {
                                clicked.push(Cmd::ProcessDates);
                            }
                            ui.add_space(12.0);
                            if button(
                                ui,
                                &tr.t("payroll.process.post"),
                                Some("Ctrl+A"),
                                ButtonKind::Primary,
                            )
                            .clicked()
                            {
                                clicked.push(Cmd::Post);
                            }
                        }
                    }
                });
            },
            |ui| {
                card(ui, |ui| {
                    title(ui, &tr.t("payroll.process.autofill"));
                    bullets(
                        ui,
                        &[
                            tr.t("payroll.process.help1"),
                            tr.t("payroll.process.help2"),
                            tr.t("payroll.process.help3"),
                        ],
                    );
                });
            },
        );
    }

    /// The draft's working by employee and pay head, its net salary on the payroll ledger, and
    /// the journal it posts.
    #[allow(
        clippy::too_many_lines,
        reason = "the working table, its total on the payroll ledger and the journal, in the mock's order"
    )]
    fn draft_tables(
        &self,
        ui: &mut Ui,
        data: &PayrollData,
        draft: &ledgerly_api::payroll::vouchers::PayrollDraft,
    ) {
        let tr = &self.tr;
        let head = [
            tr.t("payroll.col.employee"),
            tr.t("payroll.col.pay_head"),
            tr.t("payroll.col.working"),
            tr.t("payroll.col.amount"),
        ];
        let widths = [
            Width::Fixed(90.0),
            Width::Fixed(80.0),
            Width::Rest,
            Width::Fixed(110.0),
        ];
        let mut rows = Vec::new();
        for w in &draft.record.workings {
            for (i, l) in w.lines.iter().filter(|l| l.included).enumerate() {
                let name = if i == 0 {
                    name_of(data, w.employee)
                } else {
                    String::new()
                };
                rows.push(vec![
                    mock_table::text_owned(name),
                    mock_table::text_owned(
                        data.names.get(&l.pay_head).cloned().unwrap_or_default(),
                    ),
                    mock_table::muted_owned(l.working.clone()),
                    num_text(amount(l.amount)),
                ]);
            }
        }
        let label = match draft.record.process {
            Process::Salary => tr.t("payroll.col.net"),
            Process::PfContribution | Process::EsiContribution | Process::NpsContribution => {
                tr.t("payroll.total")
            }
        };
        // The payroll ledger's line of the draft: the engine's total for the voucher.
        let on_ledger = draft
            .voucher
            .ledger_lines
            .iter()
            .find(|l| l.ledger == draft.record.ledger)
            .map(|l| l.amount.amount);
        let total = vec![
            bold(label.clone()),
            bold(String::new()),
            bold(String::new()),
            bold_num(maybe(on_ledger)),
        ];
        let selected = if rows.is_empty() { None } else { Some(0) };
        total_table(ui, &widths, &head, rows, total, selected, Some(&label));
        // Nothing typed is nothing paid or recovered: said before it is posted.
        let typed: Vec<String> = data
            .typed_heads
            .iter()
            .filter(|(e, head)| {
                draft
                    .record
                    .workings
                    .iter()
                    .filter(|w| w.employee == *e)
                    .any(|w| w.amount_of(*head).is_some_and(Paise::is_zero))
            })
            .map(|field| super::process_typed::field_label(data, *field, tr))
            .collect();
        if !typed.is_empty() {
            ui.add_space(12.0);
            note(
                ui,
                NoteKind::Warn,
                &tr.tf("payroll.process.typed", &[("heads", &typed.join("; "))]),
            );
        }
        ui.add_space(16.0);
        let t = tokens(ui);
        ui.label(
            RichText::new(tr.t("payroll.process.journal"))
                .font(bold_font(ui, crate::theme::TEXT_H2))
                .color(t.text),
        );
        ui.add_space(8.0);
        let head = [
            tr.t("payroll.col.ledger"),
            tr.t("payroll.col.debit"),
            tr.t("payroll.col.credit"),
        ];
        let head: Vec<&str> = head.iter().map(String::as_str).collect();
        let widths = [Width::Fixed(200.0), Width::Rest, Width::Rest];
        let rows = draft
            .voucher
            .ledger_lines
            .iter()
            .map(|l| {
                let (dr, cr) = match l.amount.side {
                    DrCr::Dr => (amount(l.amount.amount), String::new()),
                    DrCr::Cr => (String::new(), amount(l.amount.amount)),
                };
                vec![
                    mock_table::text_owned(data.names.get(&l.ledger).cloned().unwrap_or_default()),
                    num_text(dr),
                    num_text(cr),
                ]
            })
            .collect();
        mock_table::table(ui, &widths, Some(&head), rows);
    }

    #[allow(
        clippy::too_many_lines,
        reason = "the PF table, then the ESI and professional tax tables side by side, as the mock"
    )]
    fn draw_statutory(&self, ui: &mut Ui, data: &PayrollData) {
        let tr = &self.tr;
        self.period_line(ui, data);
        let label = tr.t("payroll.total");
        card_flush(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            flush_title(ui, &tr.t("payroll.pf.title"));
            match (&data.pf, &data.config) {
                (Outcome::Unsupported(u), _) => self.refused(ui, u),
                // A PF statement is given only while the statutory features, and so the payroll
                // settings, are recorded; without the rate there is no column heading to show.
                (Outcome::Value(_), None) => self.refused(
                    ui,
                    &Unsupported {
                        what: tr.t("payroll.pf.title"),
                        reason: tr.t("payroll.pf.no_rate"),
                    },
                ),
                (Outcome::Value(rows), Some(config)) => {
                    let head = [
                        tr.t("payroll.col.employee"),
                        tr.t("payroll.col.pf_number"),
                        tr.t("payroll.col.days"),
                        tr.t("payroll.col.pf_wages"),
                        tr.tf(
                            "payroll.col.pf_employee",
                            &[("rate", &config.pf_rate.0.normalize().to_string())],
                        ),
                        tr.t("payroll.col.eps"),
                        tr.t("payroll.col.epf"),
                    ];
                    let widths = [
                        Width::Fixed(116.0),
                        Width::Rest,
                        Width::Fixed(60.0),
                        Width::Fixed(130.0),
                        Width::Fixed(150.0),
                        Width::Fixed(130.0),
                        Width::Fixed(100.0),
                    ];
                    let opt = |p: Option<Paise>| p.map_or_else(|| DASH.to_owned(), amount);
                    let cells = rows
                        .iter()
                        .map(|r| {
                            vec![
                                mock_table::text_owned(name_of(data, r.employee)),
                                mock_table::text(&r.pf_number),
                                num_text(r.worked_days.normalize().to_string()),
                                num_text(amount(r.earned_wages)),
                                num_text(amount(r.employee_share)),
                                num_text(opt(r.eps)),
                                num_text(opt(r.epf)),
                            ]
                        })
                        .collect();
                    let totals = data.pf_totals.as_ref();
                    let total = vec![
                        bold(label.clone()),
                        bold(String::new()),
                        bold(String::new()),
                        bold_num(maybe(totals.map(|t| t.earned_wages))),
                        bold_num(maybe(totals.map(|t| t.employee_share))),
                        bold_num(maybe(totals.and_then(|t| t.eps))),
                        bold_num(maybe(totals.and_then(|t| t.epf))),
                    ];
                    let selected = if rows.is_empty() { None } else { Some(0) };
                    total_table(ui, &widths, &head, cells, total, selected, Some(&label));
                }
            }
        });
        ui.add_space(12.0);
        pair(
            ui,
            |ui| {
                card_flush(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    flush_title(ui, &tr.t("payroll.esi.title"));
                    match &data.esi {
                        Outcome::Unsupported(u) => self.refused(ui, u),
                        Outcome::Value(rows) => {
                            let head = [
                                tr.t("payroll.col.employee"),
                                tr.t("payroll.col.esi_number"),
                                tr.t("payroll.col.days"),
                                tr.t("payroll.col.wages"),
                                tr.t("payroll.col.employee_share"),
                                tr.t("payroll.col.employer_share"),
                            ];
                            let widths = [
                                Width::Rest,
                                Width::Fixed(100.0),
                                Width::Fixed(44.0),
                                Width::Fixed(86.0),
                                Width::Fixed(76.0),
                                Width::Fixed(76.0),
                            ];
                            let cells = rows
                                .iter()
                                .map(|r| {
                                    vec![
                                        mock_table::text_owned(name_of(data, r.employee)),
                                        mock_table::text(&r.esi_number),
                                        num_text(r.worked_days.normalize().to_string()),
                                        num_text(amount(r.earned_wages)),
                                        num_text(amount(r.employee_share)),
                                        num_text(
                                            r.employer_share
                                                .map_or_else(|| DASH.to_owned(), amount),
                                        ),
                                    ]
                                })
                                .collect();
                            let totals = data.esi_totals.as_ref();
                            let total = vec![
                                bold(label.clone()),
                                bold(String::new()),
                                bold(String::new()),
                                bold_num(maybe(totals.map(|t| t.earned_wages))),
                                bold_num(maybe(totals.map(|t| t.employee_share))),
                                bold_num(maybe(totals.and_then(|t| t.employer_share))),
                            ];
                            total_table(ui, &widths, &head, cells, total, None, None);
                        }
                    }
                });
            },
            |ui| {
                card_flush(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    match &data.pt {
                        Outcome::Unsupported(u) => {
                            flush_title(ui, &tr.t("payroll.pt.title"));
                            self.refused(ui, u);
                        }
                        Outcome::Value(rows) => {
                            flush_title(ui, &self.pt_title(data, rows));
                            let head = [
                                tr.t("payroll.col.employee"),
                                tr.t("payroll.col.gross_wages"),
                                tr.t("payroll.col.tax"),
                            ];
                            let widths = [Width::Rest, Width::Fixed(150.0), Width::Fixed(120.0)];
                            let cells = rows
                                .iter()
                                .map(|r| {
                                    vec![
                                        mock_table::text_owned(name_of(data, r.employee)),
                                        num_text(amount(r.gross_wages)),
                                        num_text(amount(r.value)),
                                    ]
                                })
                                .collect();
                            let totals = data.pt_totals.as_ref();
                            let total = vec![
                                bold(label.clone()),
                                bold_num(maybe(totals.map(|t| t.gross_wages))),
                                bold_num(maybe(totals.map(|t| t.value))),
                            ];
                            total_table(ui, &widths, &head, cells, total, None, None);
                        }
                    }
                });
            },
        );
    }

    /// "Professional tax, Maharashtra" when every row's employee works in one state.
    fn pt_title(
        &self,
        data: &PayrollData,
        rows: &[ledgerly_api::payroll::reports::PtRow],
    ) -> String {
        let mut states = rows
            .iter()
            .map(|r| data.employees.get(&r.employee).and_then(|e| e.pt_state));
        let first = states.next().flatten();
        match first {
            Some(state) if states.all(|s| s == Some(state)) => self
                .tr
                .tf("payroll.pt.title_state", &[("state", state.name())]),
            Some(_) | None => self.tr.t("payroll.pt.title"),
        }
    }

    #[allow(
        clippy::too_many_lines,
        reason = "the Form 24Q table and the Form 16 card, in the mock's order"
    )]
    fn draw_income_tax(&mut self, ui: &mut Ui, data: &PayrollData, clicked: &mut Vec<Cmd>) {
        let tr = &self.tr.clone();
        let mut acts = Vec::new();
        let mut tax = std::mem::take(&mut self.salary_tax);
        let cursor = tax.row();
        let s = &data.selection;
        split(
            ui,
            |ui| {
                card_flush(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    let heading = match data.quarter_dates {
                        Some((from, to)) => tr.tf(
                            "payroll.q24.title",
                            &[
                                ("quarter", &s.quarter.to_string()),
                                ("from", &crate::ui::format::month_name_in(from.month(), tr)),
                                ("to", &crate::ui::format::month_name_in(to.month(), tr)),
                                ("year", &to.year().to_string()),
                            ],
                        ),
                        None => tr.tf(
                            "payroll.q24.title_bare",
                            &[("quarter", &s.quarter.to_string())],
                        ),
                    };
                    flush_title(ui, &heading);
                    match &data.form_24q {
                        Outcome::Unsupported(u) => self.refused(ui, u),
                        Outcome::Value(rows) => {
                            let head = [
                                tr.t("payroll.col.employee"),
                                tr.t("payroll.col.pan"),
                                tr.t("payroll.col.date"),
                                tr.t("payroll.col.amount_paid"),
                                tr.t("payroll.col.tax_deducted"),
                            ];
                            let widths = [
                                Width::Fixed(116.0),
                                Width::Fixed(127.0),
                                Width::Rest,
                                Width::Fixed(130.0),
                                Width::Fixed(120.0),
                            ];
                            let cells = rows
                                .iter()
                                .map(|r| {
                                    vec![
                                        mock_table::text_owned(name_of(data, r.employee)),
                                        mock_table::text(&r.pan),
                                        mock_table::text_owned(day(r.date, tr)),
                                        num_text(amount(r.amount_paid)),
                                        num_text(amount(r.tax_deducted)),
                                    ]
                                })
                                .collect();
                            let label = tr.t("payroll.total");
                            let total = vec![
                                bold(label.clone()),
                                bold(String::new()),
                                bold(String::new()),
                                bold_num(maybe(data.tax_totals.as_ref().map(|t| t.amount_paid))),
                                bold_num(maybe(data.tax_totals.as_ref().map(|t| t.tax_deducted))),
                            ];
                            let selected = if rows.is_empty() { None } else { Some(0) };
                            total_table(ui, &widths, &head, cells, total, selected, Some(&label));
                        }
                    }
                    flush_meta(ui, |ui| {
                        keycap(ui, "Ctrl+E");
                        ui.label(para_text(
                            &tr.t("payroll.q24.file_hint"),
                            TEXT_META,
                            tokens(ui).text_2,
                        ));
                    });
                });
                ui.add_space(12.0);
                super::salary_tax_draw::paid_card(ui, data, cursor, tr);
            },
            |ui| {
                if super::salary_tax_draw::side(ui, &mut tax, data, tr, &mut acts) {
                    return;
                }
                card(ui, |ui| {
                    title(ui, &tr.t("payroll.f16.title"));
                    match &data.form_16 {
                        None => {
                            para(
                                ui,
                                &tr.t("payroll.f16.no_employee"),
                                TEXT_BODY,
                                tokens(ui).text_2,
                            );
                        }
                        Some(Outcome::Unsupported(u)) => self.refused(ui, u),
                        Some(Outcome::Value(f)) => {
                            para(ui, &name_of(data, f.employee), TEXT_BODY, tokens(ui).text);
                            ui.add_space(6.0);
                            let head = [
                                tr.t("payroll.col.quarter"),
                                tr.t("payroll.col.amount_paid"),
                                tr.t("payroll.col.tax_deducted"),
                            ];
                            let widths = [Width::Rest, Width::Fixed(120.0), Width::Fixed(110.0)];
                            let rows = f
                                .quarters
                                .iter()
                                .map(|(q, paid, tax)| {
                                    vec![
                                        mock_table::text_owned(q.to_string()),
                                        num_text(amount(*paid)),
                                        num_text(amount(*tax)),
                                    ]
                                })
                                .collect();
                            let total = vec![
                                bold(tr.t("payroll.f16.deducted")),
                                bold(String::new()),
                                bold_num(amount(f.deducted)),
                            ];
                            total_table(ui, &widths, &head, rows, total, None, None);
                        }
                    }
                    ui.add_space(10.0);
                    let t = tokens(ui);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        keycap(ui, "Q");
                        ui.label(para_text(
                            &tr.t("payroll.key.next_quarter"),
                            TEXT_META,
                            t.text_2,
                        ));
                        keycap(ui, "F4");
                        ui.label(para_text(
                            &tr.t("payroll.key.another_employee"),
                            TEXT_META,
                            t.text_2,
                        ));
                    });
                });
            },
        );
        self.salary_tax = tax;
        clicked.extend(acts.into_iter().map(Cmd::Tax));
    }
}

/// What a process is called on screen.
fn process_label(p: Process, tr: &Tr) -> String {
    match p {
        Process::Salary => tr.t("payroll.process.salary"),
        Process::PfContribution => tr.t("payroll.process.pf"),
        Process::EsiContribution => tr.t("payroll.process.esi"),
        Process::NpsContribution => tr.t("payroll.process.nps"),
    }
}
