//! Drawing the income tax tab's salary tax: the quarter's payments with their challans, and
//! the payment, challan and statement forms (mock `payroll.income-tax`,
//! `payroll.salary-tax-pay`, `payroll.salary-challan` and `payroll.form138`).

#![allow(clippy::float_arithmetic, reason = "layout in points")]

use egui::Ui;
use ledgerly_core::Outcome;

use super::draw::{amount, day, flush_meta, flush_title, num_text, pair};
use super::fetch::PayrollData;
use super::salary_tax::{SalaryTaxTab, TCmd, in_quarter, payment_label, pending_in};
use crate::i18n::Tr;
use crate::screens::home::draw::title;
use crate::screens::masters::form_ui::{enter_moves_focus, form_id, input};
use crate::screens::wire::unsupported_text;
use crate::theme::{TEXT_BODY, TEXT_META};
use crate::ui::button::{ButtonKind, button};
use crate::ui::card::{card, card_flush};
use crate::ui::keycap::keycap;
use crate::ui::mock_table::{self, Width};
use crate::ui::note::{NoteKind, note};
use crate::ui::pick::{PickOption, pick};
use crate::ui::{para, para_text, tokens};

/// What a challan field not yet entered shows.
const DASH: &str = "\u{2014}";

/// A labelled one-line input; returns its response.
fn field(ui: &mut Ui, label: &str, value: &mut String, hint: &str) -> egui::Response {
    let mut out = None;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        let t = tokens(ui);
        ui.label(para_text(label, TEXT_META, t.text_2));
        out = Some(input(ui, label, value));
        if !hint.is_empty() {
            ui.add(egui::Label::new(para_text(hint, TEXT_META, t.text_3)).wrap());
        }
    });
    // The closure always runs.
    out.unwrap_or_else(|| ui.label(""))
}

/// A labelled pick field of the shared form model ([`crate::ui::pick`]): typing filters
/// `options`, Down opens the list, Enter chooses and moves on.
fn pick_field<T: Copy + PartialEq>(
    ui: &mut Ui,
    salt: &str,
    label: &str,
    current: &mut Option<T>,
    options: &[PickOption<T>],
) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        let t = tokens(ui);
        ui.label(para_text(label, TEXT_META, t.text_2));
        let width = ui.available_width();
        pick(
            ui,
            form_id(),
            egui::Id::unique(("payroll-salary-tax", salt)),
            label,
            width,
            current,
            options,
            "",
        );
    });
}

/// The shared form keys for the open form (Enter next field, Shift+Enter back, Tab wrapping),
/// and the first field's keyboard when the form has just opened.
fn form_keys(ui: &Ui, tab: &mut SalaryTaxTab) {
    let _ = enter_moves_focus(ui);
    if tab.take_focus_first() {
        crate::ui::form::focus_first(ui.ctx(), form_id());
    }
}

/// The primary and Cancel buttons under a form.
fn actions(ui: &mut Ui, primary: &str, tr: &Tr, clicked: &mut Vec<TCmd>) {
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        if button(ui, primary, Some("Ctrl+A"), ButtonKind::Primary).clicked() {
            clicked.push(TCmd::Save);
        }
        if button(
            ui,
            &tr.t("payroll.masters.key.cancel"),
            Some("Esc"),
            ButtonKind::Secondary,
        )
        .clicked()
        {
            clicked.push(TCmd::Close);
        }
    });
}

/// "Salary tax paid for the quarter": the payments whose deductions fall in the quarter, with
/// their challans, and what is still pending in it.
#[allow(
    clippy::too_many_lines,
    reason = "the payments table and the pending line, in the mock's order"
)]
pub(super) fn paid_card(ui: &mut Ui, data: &PayrollData, cursor: usize, tr: &Tr) {
    card_flush(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
        flush_title(ui, &tr.t("payroll.tax.paid_title"));
        let pending = match (&data.pending_salary_tax, data.quarter_dates) {
            (Outcome::Value(p), Some((from, to))) => Some(pending_in(p, from, to)),
            (Outcome::Value(_), None) => Some(Vec::new()),
            (Outcome::Unsupported(u), _) => {
                padded(ui, |ui| {
                    note(ui, NoteKind::Warn, &unsupported_text(u));
                });
                None
            }
        };
        match &data.salary_tax_payments {
            Outcome::Unsupported(u) => {
                padded(ui, |ui| {
                    note(ui, NoteKind::Warn, &unsupported_text(u));
                });
            }
            Outcome::Value(all) => {
                let listed = in_quarter(all, data.quarter_dates);
                if listed.is_empty() {
                    let words = match data.quarter_dates {
                        Some((from, to)) => tr.tf(
                            "payroll.tax.none_paid",
                            &[
                                ("from", &crate::ui::format::month_name_in(from.month(), tr)),
                                ("to", &crate::ui::format::month_name_in(to.month(), tr)),
                                ("year", &to.year().to_string()),
                            ],
                        ),
                        None => tr.t("payroll.tax.none_paid_bare"),
                    };
                    padded(ui, |ui| {
                        para(ui, &words, TEXT_BODY, tokens(ui).text_2);
                    });
                } else {
                    let head = [
                        tr.t("payroll.tax.col.payment"),
                        tr.t("payroll.col.date"),
                        tr.t("payroll.tax.col.paid"),
                        tr.t("payroll.tax.interest"),
                        tr.t("payroll.tax.fee"),
                        tr.t("payroll.tax.bsr"),
                        tr.t("payroll.tax.challan_no"),
                        tr.t("payroll.tax.challan_date"),
                    ];
                    let head: Vec<&str> = head.iter().map(String::as_str).collect();
                    let widths = [
                        Width::Fixed(70.0),
                        Width::Rest,
                        Width::Fixed(92.0),
                        Width::Fixed(68.0),
                        Width::Fixed(52.0),
                        Width::Fixed(82.0),
                        Width::Fixed(88.0),
                        Width::Fixed(96.0),
                    ];
                    let rows = listed
                        .iter()
                        .map(|p| {
                            let c = &p.challan;
                            let or_dash = |v: Option<String>| v.unwrap_or_else(|| DASH.to_owned());
                            let complete = c.is_complete();
                            vec![
                                mock_table::text_owned(payment_label(p.number.as_deref())),
                                mock_table::text_owned(day(p.date, tr)),
                                num_text(amount(p.amount)),
                                num_text(if complete {
                                    amount(c.interest)
                                } else {
                                    DASH.to_owned()
                                }),
                                num_text(if complete {
                                    amount(c.fee)
                                } else {
                                    DASH.to_owned()
                                }),
                                mock_table::text_owned(or_dash(c.bsr_code.clone())),
                                mock_table::text_owned(or_dash(c.challan_number.clone())),
                                mock_table::text_owned(or_dash(c.challan_date.map(|d| day(d, tr)))),
                            ]
                        })
                        .collect();
                    let row = cursor.min(listed.len().saturating_sub(1));
                    mock_table::table_rows(ui, &widths, Some(&head), rows, Some(row));
                }
            }
        }
        flush_meta(ui, |ui| {
            let t = tokens(ui);
            let words = match pending.as_deref() {
                Some([]) => tr.t("payroll.tax.nothing_pending"),
                Some(rows) => tr.tf(
                    "payroll.tax.pending",
                    &[(
                        "rows",
                        &rows
                            .iter()
                            .map(|p| {
                                format!("{}, {}, {}", p.name, day(p.date, tr), amount(p.pending))
                            })
                            .collect::<Vec<_>>()
                            .join("; "),
                    )],
                ),
                None => String::new(),
            };
            if !words.is_empty() {
                ui.label(para_text(&words, TEXT_META, t.text_2));
            }
            keycap(ui, "Alt+C");
            ui.label(para_text(&tr.t("payroll.tax.key_pay"), TEXT_META, t.text_2));
            keycap(ui, "Enter");
            ui.label(para_text(
                &tr.t("payroll.tax.key_challan"),
                TEXT_META,
                t.text_2,
            ));
        });
    });
}

/// Pads a note or a line inside a flush card.
fn padded(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(16, 8))
        .show(ui, add);
}

/// The open form of the tab in the right column; false when none is open.
pub(super) fn side(
    ui: &mut Ui,
    tab: &mut SalaryTaxTab,
    data: &PayrollData,
    tr: &Tr,
    clicked: &mut Vec<TCmd>,
) -> bool {
    // Under an id of its own, so the fields keep their ids (and the keyboard) when a notice
    // appears above the columns.
    ui.scope_builder(
        egui::UiBuilder::new().scope_id(egui::Id::unique("payroll-salary-tax-side")),
        |ui| side_body(ui, tab, data, tr, clicked),
    )
    .inner
}

#[allow(
    clippy::too_many_lines,
    reason = "the challan and statement forms, in the mock's order"
)]
fn side_body(
    ui: &mut Ui,
    tab: &mut SalaryTaxTab,
    data: &PayrollData,
    tr: &Tr,
    clicked: &mut Vec<TCmd>,
) -> bool {
    let open =
        tab.pay_form().is_some() || tab.challan_form().is_some() || tab.statement_form().is_some();
    if open {
        form_keys(ui, tab);
    }
    if tab.pay_form().is_some() {
        pay_form(ui, tab, data, tr, clicked);
        return true;
    }
    if let Some(f) = tab.challan_form_mut() {
        // A Government office that deposits by book entry quotes its transfer voucher, as the
        // TDS screen asks it (round s111).
        let book_entry = data.deductor.as_ref().is_some_and(|d| {
            d.office == ledgerly_api::tds::rules::DeductorOffice::Government
                && d.government_challan == Some(false)
        });
        let [bsr, bsr_hint, number, number_hint, paid_on] = if book_entry {
            [
                "tds.chl.receipt",
                "tds.chl.receipt_hint",
                "tds.chl.ddo_serial",
                "tds.chl.ddo_serial_hint",
                "tds.chl.voucher_date",
            ]
        } else {
            [
                "payroll.tax.bsr",
                "payroll.tax.bsr_hint",
                "payroll.tax.challan_no",
                "payroll.tax.number_hint",
                "payroll.tax.challan_date",
            ]
        };
        card(ui, |ui| {
            title(
                ui,
                &if book_entry {
                    tr.tf("tds.chl.book_title", &[("payment", &f.label)])
                } else {
                    tr.tf("payroll.tax.challan_title", &[("number", &f.label)])
                },
            );
            ui.add_space(8.0);
            pair(
                ui,
                |ui| {
                    field(ui, &tr.t(bsr), &mut f.bsr, &tr.t(bsr_hint));
                },
                |ui| {
                    field(ui, &tr.t(number), &mut f.number, &tr.t(number_hint));
                },
            );
            ui.add_space(8.0);
            pair(
                ui,
                |ui| {
                    field(ui, &tr.t(paid_on), &mut f.date, "dd-mm-yyyy");
                },
                |_| {},
            );
            ui.add_space(8.0);
            pair(
                ui,
                |ui| {
                    field(
                        ui,
                        &tr.t("payroll.tax.interest"),
                        &mut f.interest,
                        &tr.t("payroll.tax.as_challan"),
                    );
                },
                |ui| {
                    field(
                        ui,
                        &tr.t("payroll.tax.fee"),
                        &mut f.fee,
                        &tr.t("payroll.tax.as_challan"),
                    );
                },
            );
            actions(ui, &tr.t("payroll.masters.key.save"), tr, clicked);
        });
        return true;
    }
    let heading = match data.quarter_dates {
        Some((from, to)) => tr.tf(
            "payroll.f138.title",
            &[
                ("from", &crate::ui::format::month_name_in(from.month(), tr)),
                ("to", &crate::ui::format::month_name_in(to.month(), tr)),
                ("year", &to.year().to_string()),
            ],
        ),
        None => tr.t("payroll.f138.title_bare"),
    };
    if let Some(f) = tab.statement_form_mut() {
        card(ui, |ui| {
            title(ui, &heading);
            ui.add_space(8.0);
            field(ui, &tr.t("payroll.f138.sequence"), &mut f.sequence, "");
            ui.add_space(10.0);
            let options = [
                PickOption::new(false, tr.t("payroll.f138.no")),
                PickOption::new(true, tr.t("payroll.f138.yes")),
            ];
            pick_field(
                ui,
                "earlier",
                &tr.t("payroll.f138.earlier"),
                &mut f.earlier_regular,
                &options,
            );
            ui.add_space(10.0);
            field(
                ui,
                &tr.t("payroll.f138.token"),
                &mut f.previous_token,
                &tr.t("payroll.f138.token_hint"),
            );
            ui.add_space(10.0);
            pick_field(
                ui,
                "on-duty",
                &tr.t("payroll.f138.on_duty"),
                &mut f.on_duty_counted,
                &options,
            );
            ui.add_space(10.0);
            para(
                ui,
                &tr.t("payroll.f138.from_books"),
                TEXT_META,
                tokens(ui).text_2,
            );
            actions(ui, &tr.t("payroll.f138.write"), tr, clicked);
        });
        return true;
    }
    false
}

/// The payment form: the period, the bank, the date, the pending tax of the period and the
/// engine's total.
#[allow(
    clippy::too_many_lines,
    reason = "the payment form drawn in the order of the mock"
)]
fn pay_form(
    ui: &mut Ui,
    tab: &mut SalaryTaxTab,
    data: &PayrollData,
    tr: &Tr,
    clicked: &mut Vec<TCmd>,
) {
    let period = tab.typed_period(tr);
    let problem = tab.instrument_problem(tr);
    let preview = tab.preview().cloned();
    let previewing = tab.previewing();
    let Some(f) = tab.pay_form_mut() else {
        return;
    };
    card(ui, |ui| {
        title(ui, &tr.t("payroll.tax.pay_title"));
        ui.add_space(8.0);
        pair(
            ui,
            |ui| {
                field(ui, &tr.t("payroll.tax.from"), &mut f.from, "");
            },
            |ui| {
                field(ui, &tr.t("payroll.tax.to"), &mut f.to, "");
            },
        );
        ui.add_space(8.0);
        let at = f.bank;
        pair(
            ui,
            |ui| {
                field(ui, &tr.t("payroll.tax.date"), &mut f.date, "");
            },
            |_| {},
        );
        ui.add_space(8.0);
        // The bank takes the card's width, so a long ledger name is not cut.
        if data.banks.is_empty() {
            note(ui, NoteKind::Warn, &tr.t("payroll.tax.no_bank"));
        } else {
            let banks: Vec<PickOption<usize>> = data
                .banks
                .iter()
                .enumerate()
                .map(|(i, (_, name))| PickOption::new(i, name.clone()))
                .collect();
            let mut chosen = Some(at);
            pick_field(ui, "bank", &tr.t("payroll.tax.bank"), &mut chosen, &banks);
            if let Some(i) = chosen {
                f.bank = i;
            }
        }
        // The bank allocation, in a row of three (round s32, mock `payroll.salary-tax-pay`).
        ui.add_space(8.0);
        let third = (ui.available_width() - 24.0) / 3.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            for (label, value, hint) in [
                (
                    tr.t("paid_from.mode"),
                    &mut f.mode,
                    tr.t("paid_from.mode_hint"),
                ),
                (tr.t("paid_from.inst_no"), &mut f.inst_no, String::new()),
                (
                    tr.t("paid_from.inst_date"),
                    &mut f.inst_date,
                    "dd-mm-yyyy".to_owned(),
                ),
            ] {
                ui.allocate_ui_with_layout(
                    egui::vec2(third, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(third);
                        field(ui, &label, value, &hint);
                    },
                );
            }
        });
        ui.add_space(12.0);
        let head = [
            tr.t("payroll.col.date"),
            tr.t("payroll.col.employee"),
            tr.t("payroll.tax.col.pending"),
        ];
        let head: Vec<&str> = head.iter().map(String::as_str).collect();
        let widths = [Width::Fixed(130.0), Width::Rest, Width::Fixed(110.0)];
        let listed = match (&data.pending_salary_tax, period) {
            (Outcome::Value(p), Some((from, to))) => pending_in(p, from, to),
            (Outcome::Value(_) | Outcome::Unsupported(_), _) => Vec::new(),
        };
        let rows = listed
            .iter()
            .map(|p| {
                vec![
                    mock_table::text_owned(day(p.date, tr)),
                    mock_table::text_owned(p.name.clone()),
                    num_text(amount(p.pending)),
                ]
            })
            .collect();
        let selected = if listed.is_empty() { None } else { Some(0) };
        mock_table::table_rows(ui, &widths, Some(&head), rows, selected);
        // The ledgers the pending tax was credited to, which the payment debits.
        let mut debit: Vec<String> = Vec::new();
        for p in &listed {
            let name = data
                .names
                .get(&p.ledger)
                .cloned()
                .unwrap_or_else(|| p.ledger.0.to_string());
            if !debit.contains(&name) {
                debit.push(name);
            }
        }
        let bank = data
            .banks
            .get(at)
            .map_or_else(String::new, |(_, n)| n.clone());
        let label = tr.tf(
            "payroll.tax.dr_cr",
            &[("debit", &debit.join(", ")), ("bank", &bank)],
        );
        let (total, reason) = match &preview {
            Some(Ok(p)) => (amount(*p), None),
            Some(Err(why)) => (String::new(), Some(why.clone())),
            None => (String::new(), None),
        };
        let right = ui.available_width();
        if let Some(problem) = problem {
            // No transaction type, so no draft and no total (mock
            // `payroll.salary-tax-pay-no-mode`).
            ui.add_space(6.0);
            para(ui, &tr.t(problem.key()), TEXT_META, tokens(ui).text_2);
        } else if previewing && preview.is_none() {
            // The engine's total is on its way: a skeleton bar, never a figure.
            ui.add_space(8.0);
            crate::ui::skeleton::lines(
                ui,
                &crate::ui::skeleton::loading(&tr.t("payroll.total")),
                &[1.0],
            );
            ui.add_space(8.0);
        } else {
            crate::screens::tds::total_line(ui, &tr.t("payroll.total"), &total, right);
        }
        // The entry on its own line: the ledger names are too long to share the total's row.
        ui.add_space(6.0);
        para(ui, &label, TEXT_META, tokens(ui).text_2);
        if let Some(why) = reason {
            ui.add_space(8.0);
            note(ui, NoteKind::Warn, &why);
        }
        ui.add_space(10.0);
        para(
            ui,
            &tr.t("payroll.tax.portal"),
            TEXT_META,
            tokens(ui).text_2,
        );
        actions(ui, &tr.t("payroll.tax.post"), tr, clicked);
    });
}
