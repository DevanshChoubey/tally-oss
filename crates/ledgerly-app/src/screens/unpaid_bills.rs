//! Unpaid purchase bills and the 180-day rule (CGST Act s.16(2) second proviso, Rule 37), opened
//! from the GSTR-3B tab with Alt+U, laid out as the mock's `gst.unpaid-bills` and
//! `gst.unpaid-bills-no-filing` states (`design/mock-v2/index.html`, `unpaidScreen`).
//!
//! Every figure and date is the engine's ([`ledgerly_api::Api::unpaid_bills`]). A bill the books
//! cannot place is a row with the engine's reason. With no filing frequency recorded the return
//! that carries a reversal is not named, and the screen asks for the frequency.
//!
//! Bills paid after their 180th day have a second part, the mock's `gst.unpaid-bills-reavailed`:
//! the credit Rule 37(2) gives back for each such payment (also the engine's), and what stays
//! reversed. The part is not drawn when the engine lists none. Its words say what the rule gives,
//! never that a return was filed: the books do not record that.

use egui::{Frame, Margin, Rect, Sense, Ui, vec2};
use ledgerly_api::{
    Api, BillStatus, ExtendedCredit, GstFiling, Gstr3bTaxAmounts, ReavailedBill, Reavailing,
    UnpaidBill, UnpaidBillsWorking,
};
use ledgerly_core::{Date, Gstin, LedgerId, Outcome, Paise, Period, StateCode};
use ledgerly_model::Books;

use crate::i18n::Tr;
use crate::screens::home::draw::title;
use crate::screens::wire::{Done, Latest, unsupported_text};
use crate::theme::{
    RADIUS_M, RADIUS_XS, SPACE_3, TEXT_BODY, TEXT_CAP, TEXT_META, border_width, shadow_1,
};
use crate::ui::badge::{BadgeKind, badge_width, paint_badge};
use crate::ui::button::{ButtonKind, button};
use crate::ui::note::{NoteKind, note};
use crate::ui::table::{self, CellPlace, RowState, T_HEAD_HEIGHT, T_ROW_HEIGHT};
use crate::ui::{bold_font, kind, para, tokens};
use crate::{AppCtx, Screen, ScreenAction};

/// Widths of the Bill, Dated, Bill value, Unpaid, Credit, 180th day and Reversal in columns; the
/// Supplier column takes the rest.
const WIDTHS: [f32; 7] = [110.0, 110.0, 120.0, 120.0, 100.0, 110.0, 180.0];
/// Space above and below a row's text (`td{padding:7px 10px}`).
const ROW_PAD_Y: f32 = 7.0;
/// A body line with no selection, hover or fill.
const PLAIN: RowState = RowState {
    selected: false,
    hovered: false,
    sub: false,
};
/// What a figure the engine did not give shows.
const DASH: &str = "\u{2014}";

/// What the screen has from the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnpaidFeed {
    /// The first answer has not come.
    Loading,
    /// The working, with the filing frequency it used.
    Working(Box<UnpaidBillsWorking>),
    /// The engine does not support the working; the words say why.
    Unsupported(String),
    /// The call failed.
    Failed(String),
}

fn fetch(api: &mut Api, gstin: &Gstin, today: Date) -> UnpaidFeed {
    match api.unpaid_bills(gstin, today) {
        Ok(Outcome::Value(w)) => UnpaidFeed::Working(Box::new(w)),
        Ok(Outcome::Unsupported(u)) => UnpaidFeed::Unsupported(unsupported_text(&u)),
        Err(e) => UnpaidFeed::Failed(e.to_string()),
    }
}

/// A key the screen acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cmd {
    /// M or Q: record the filing frequency.
    Record(GstFiling),
    /// Esc: go back.
    Back,
}

/// A call the screen is to make.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wanted {
    /// Fetch the working.
    Fetch,
    /// Record the filing frequency, then fetch the working.
    Record(GstFiling),
}

/// The unpaid bills screen.
pub struct UnpaidBillsScreen {
    gstin: Gstin,
    state: StateCode,
    today: Date,
    feed: UnpaidFeed,
    call: Latest<UnpaidFeed>,
    /// A call is wanted, and what it does.
    wanted: Option<Wanted>,
    tr: Tr,
}

impl UnpaidBillsScreen {
    /// The screen for `gstin` in `state` on `today`.
    #[must_use]
    pub fn new(gstin: Gstin, state: StateCode, today: Date) -> Self {
        Self {
            gstin,
            state,
            today,
            feed: UnpaidFeed::Loading,
            call: Latest::default(),
            wanted: Some(Wanted::Fetch),
            tr: crate::i18n::current(),
        }
    }

    /// What the engine said last.
    #[must_use]
    pub fn feed(&self) -> &UnpaidFeed {
        &self.feed
    }

    fn tick(&mut self, worker: Option<&crate::worker::ApiWorker>) {
        if self.wanted.is_none() && self.call.is_stale() {
            self.wanted = Some(Wanted::Fetch);
        }
        if let Some(worker) = worker
            && let Some(record) = self.wanted.take()
        {
            let (gstin, today) = (self.gstin.clone(), self.today);
            self.call.start(worker, move |api| {
                if let Wanted::Record(filing) = record {
                    match api.set_gst_filing_of(&gstin, filing) {
                        Ok(Outcome::Value(())) => crate::shell::submit::note_changed(),
                        Ok(Outcome::Unsupported(u)) => {
                            return UnpaidFeed::Unsupported(unsupported_text(&u));
                        }
                        Err(e) => return UnpaidFeed::Failed(e.to_string()),
                    }
                }
                fetch(api, &gstin, today)
            });
        }
        match self.call.poll() {
            Some(Done::Ready(feed)) => self.feed = feed,
            Some(Done::Lost) => self.feed = UnpaidFeed::Failed(self.tr.t("unpaid.lost")),
            None => {}
        }
    }

    /// The filing frequency is not recorded: the screen asks for it.
    fn asks(&self) -> bool {
        matches!(&self.feed, UnpaidFeed::Working(w) if w.cycle.is_none())
    }

    fn apply(&mut self, cmd: Cmd) -> ScreenAction {
        match cmd {
            Cmd::Back => return ScreenAction::Pop,
            Cmd::Record(filing) if self.asks() => {
                self.wanted = Some(Wanted::Record(filing));
                self.feed = UnpaidFeed::Loading;
            }
            Cmd::Record(_) => {}
        }
        ScreenAction::Stay
    }

    fn subtitle_text(&self, tr: &Tr) -> String {
        let filing = match &self.feed {
            UnpaidFeed::Working(w) => match w.cycle {
                Some(ledgerly_api::ReturnCycle::Monthly) => tr.t("unpaid.filing.monthly"),
                Some(ledgerly_api::ReturnCycle::Quarterly) => tr.t("unpaid.filing.quarterly"),
                None => tr.t("unpaid.filing.none"),
            },
            UnpaidFeed::Loading | UnpaidFeed::Unsupported(_) | UnpaidFeed::Failed(_) => {
                String::new()
            }
        };
        let mut s = tr.tf(
            "unpaid.subtitle",
            &[
                ("gstin", self.gstin.as_str()),
                ("state", self.state.name()),
                ("date", &crate::ui::format::date_in(self.today, tr)),
            ],
        );
        if !filing.is_empty() {
            s.push_str(" \u{00b7} ");
            s.push_str(&filing);
        }
        s
    }

    fn draw(&mut self, ui: &mut Ui, books: Option<&Books>) -> ScreenAction {
        let mut action = ScreenAction::Stay;
        let mut cmds = read_keys(ui);
        let subtitle = self.subtitle_text(&self.tr);
        crate::ui::page_head::page_head(ui, &self.tr.t("unpaid.title"), Some(&subtitle), |_| {});
        egui::ScrollArea::vertical()
            .id_salt("unpaid-body")
            .auto_shrink([false, false])
            .show(ui, |ui| match &self.feed {
                UnpaidFeed::Loading => {
                    // The rows are on their way: a table skeleton, never a figure (s28).
                    crate::ui::card::card_flush(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        crate::ui::skeleton::table(
                            ui,
                            &crate::ui::skeleton::loading(&self.tr.t("unpaid.title")),
                            &[
                                crate::ui::skeleton::Col::text(1.0, 0.7),
                                crate::ui::skeleton::Col::text(1.0, 0.6),
                                crate::ui::skeleton::Col::text(3.0, 0.55),
                                crate::ui::skeleton::Col::figure(1.0, 0.7),
                                crate::ui::skeleton::Col::text(1.0, 0.6),
                                crate::ui::skeleton::Col::figure(1.0, 0.4),
                            ],
                            8,
                        );
                    });
                }
                UnpaidFeed::Working(w) => {
                    if w.cycle.is_none() {
                        draw_ask(ui, &self.tr, &mut cmds);
                        ui.add_space(14.0);
                    }
                    draw_table(ui, w, books, &self.tr);
                    ui.add_space(14.0);
                    if !w.reavailed.is_empty() {
                        draw_reavailed(ui, w, books, &self.tr);
                        ui.add_space(14.0);
                    }
                    draw_rules(ui, w, &self.tr);
                }
                UnpaidFeed::Unsupported(text) | UnpaidFeed::Failed(text) => {
                    note(ui, NoteKind::Bad, text);
                }
            });
        for cmd in cmds {
            if matches!(self.apply(cmd), ScreenAction::Pop) {
                action = ScreenAction::Pop;
            }
        }
        action
    }
}

/// The question card of `gst.unpaid-bills-no-filing`.
fn draw_ask(ui: &mut Ui, tr: &Tr, cmds: &mut Vec<Cmd>) {
    crate::ui::card::card(ui, |ui| {
        ui.set_min_width(ui.available_width());
        title(ui, &tr.t("unpaid.ask.title"));
        para(ui, &tr.t("unpaid.ask.lead"), TEXT_BODY, tokens(ui).text_2);
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if button(
                ui,
                &tr.t("unpaid.filing.monthly_word"),
                Some("M"),
                ButtonKind::Primary,
            )
            .clicked()
            {
                cmds.push(Cmd::Record(GstFiling::Monthly));
            }
            if button(
                ui,
                &tr.t("unpaid.filing.quarterly_word"),
                Some("Q"),
                ButtonKind::Secondary,
            )
            .clicked()
            {
                cmds.push(Cmd::Record(GstFiling::Quarterly));
            }
        });
    });
}

/// The columns of a line: Supplier, then the seven fixed columns.
#[allow(clippy::float_arithmetic, reason = "laying out the columns")]
fn columns(line: Rect) -> [Rect; 8] {
    let fixed: f32 = WIDTHS.iter().sum();
    let mut out = [line; 8];
    let mut x = line.right() - fixed;
    out[0] = Rect::from_min_max(line.min, egui::pos2(x, line.bottom()));
    for (slot, w) in out.iter_mut().skip(1).zip(WIDTHS) {
        *slot = Rect::from_min_max(egui::pos2(x, line.top()), egui::pos2(x + w, line.bottom()));
        x += w;
    }
    out
}

/// The credit of a bill as one figure: the sum of its heads.
fn credit_total(b: &UnpaidBill) -> Option<Paise> {
    heads_total(&b.credit)
}

/// The four heads of `c` as one figure; `None` on overflow, shown as a dash.
fn heads_total(c: &ledgerly_api::Gstr3bTaxAmounts) -> Option<Paise> {
    c.integrated
        .checked_add(c.central)
        .and_then(|p| p.checked_add(c.state_ut))
        .and_then(|p| p.checked_add(c.cess))
        .ok()
}

/// A tax period as the Reversal in column reads: `June 2027`, or `Apr to Jun 2027`.
fn period_text(p: Period, tr: &Tr) -> String {
    let (from, to) = (p.from(), p.to());
    if from.month() == to.month() {
        format!(
            "{} {}",
            crate::ui::format::month_name_in(from.month(), tr),
            from.year()
        )
    } else {
        tr.tf(
            "cmp08.quarter",
            &[
                (
                    "from",
                    &crate::ui::format::month_abbrev_in(from.month(), tr),
                ),
                ("to", &crate::ui::format::month_abbrev_in(to.month(), tr)),
                ("year", &to.year().to_string()),
            ],
        )
    }
}

/// The texts of a placed bill's seven fixed columns, and any reason to list under the table.
fn bill_cells(
    b: &UnpaidBill,
    s: &BillStatus,
    b_cycle_known: bool,
    tr: &Tr,
) -> ([String; 7], Option<String>) {
    let amount = |p: Option<Paise>| p.map_or_else(|| DASH.to_owned(), crate::ui::format::amount);
    let date =
        |d: Option<Date>| d.map_or_else(|| DASH.to_owned(), |d| crate::ui::format::date_in(d, tr));
    let invoice = b.invoice.clone().unwrap_or_else(|| DASH.to_owned());
    let mut reason = None;
    let (unpaid, day, period) = match s {
        BillStatus::Running {
            unpaid,
            day_180,
            reversal_in,
        } => {
            let period = match reversal_in {
                Outcome::Value(p) => period_text(*p, tr),
                Outcome::Unsupported(u) => {
                    // With no frequency recorded the ask card says why; any other reason is
                    // listed under the table.
                    if b_cycle_known {
                        reason = Some(format!("{invoice}: {}", unsupported_text(u)));
                    }
                    tr.t("unpaid.not_named")
                }
            };
            (Some(*unpaid), Some(*day_180), period)
        }
        BillStatus::Due(r) => (
            Some(r.unpaid),
            None,
            tr.tf(
                "unpaid.reverse",
                &[
                    ("period", &period_text(r.tax_period, tr)),
                    ("amount", &amount(heads_total(&r.reversal))),
                ],
            ),
        ),
    };
    (
        [
            invoice,
            date(b.invoice_date),
            amount(b.payable),
            amount(unpaid),
            amount(credit_total(b)),
            date(day),
            period,
        ],
        reason,
    )
}

/// Which columns hold figures, set to the right.
const NUMERIC: [bool; 8] = [false, false, false, true, true, true, false, false];

/// Where a cell's text sits.
fn place(right: bool) -> CellPlace {
    if right {
        CellPlace::Right
    } else {
        CellPlace::Left(table::CELL_PAD_X)
    }
}

/// The table card: headings, one line per bill, and the count of bills paid in time.
fn draw_table(ui: &mut Ui, w: &UnpaidBillsWorking, books: Option<&Books>, tr: &Tr) {
    let t = tokens(ui);
    let k = kind(ui);
    Frame::new()
        .fill(t.surface)
        .stroke(egui::Stroke::new(border_width(k), t.border))
        .corner_radius(RADIUS_M)
        .shadow(shadow_1(k))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let width = ui.available_width();
            draw_head(ui, width, tr);
            let mut reasons = Vec::new();
            // Bills the engine placed first, then those it could not, each in voucher order.
            let placed = w
                .bills
                .iter()
                .filter(|bill| matches!(bill.status, Outcome::Value(_)));
            let unplaced = w
                .bills
                .iter()
                .filter(|bill| matches!(bill.status, Outcome::Unsupported(_)));
            for bill in placed.chain(unplaced) {
                if let Some(reason) = draw_row(ui, width, bill, w.cycle.is_some(), books, tr) {
                    reasons.push(reason);
                }
            }
            draw_footer(ui, w, &reasons, tr);
        });
}

/// The heading line.
fn draw_head(ui: &mut Ui, width: f32, tr: &Tr) {
    let t = tokens(ui);
    let (head, _) = ui.allocate_exact_size(vec2(width, T_HEAD_HEIGHT), Sense::hover());
    table::paint_head_rule(ui, head);
    let font = bold_font(ui, TEXT_META);
    for ((cell, key), right) in columns(head)
        .into_iter()
        .zip([
            "unpaid.col.supplier",
            "unpaid.col.bill",
            "unpaid.col.dated",
            "unpaid.col.value",
            "unpaid.col.unpaid",
            "unpaid.col.credit",
            "unpaid.col.day",
            "unpaid.col.reversal",
        ])
        .zip(NUMERIC)
    {
        table::paint_cell_text(
            ui,
            cell,
            1.0,
            &tr.t(key),
            font.clone(),
            t.text_3,
            place(right),
        );
    }
}

/// One bill's line. Returns a reason to list under the table, if the line has one.
#[allow(clippy::float_arithmetic, reason = "laying out the row")]
fn draw_row(
    ui: &mut Ui,
    width: f32,
    bill: &UnpaidBill,
    cycle_known: bool,
    books: Option<&Books>,
    tr: &Tr,
) -> Option<String> {
    let t = tokens(ui);
    let body = egui::FontId::proportional(TEXT_BODY);
    let not_worked_out = tr.t("unpaid.not_worked_out");
    let supplier = bill
        .supplier
        .and_then(|id| books.and_then(|bk| bk.masters.ledgers.get(&id)))
        .map_or_else(|| DASH.to_owned(), |l| l.name.clone());
    let probe = Rect::from_min_size(ui.cursor().min, vec2(width, T_ROW_HEIGHT));
    let cols = columns(probe);
    let wrap = |text: String, room: f32, color| {
        ui.painter().layout(
            text,
            body.clone(),
            color,
            (room - 2.0 * table::CELL_PAD_X).max(1.0),
        )
    };
    let name = wrap(supplier, cols[0].width(), t.text);
    let mut height = name.size().y;
    let mut reason = None;
    let (cells, span) = match &bill.status {
        Outcome::Value(status) => {
            let (cells, why) = bill_cells(bill, status, cycle_known, tr);
            reason = why;
            (Some(cells), None)
        }
        Outcome::Unsupported(u) => {
            let badge_w = badge_width(ui, &not_worked_out) + 6.0;
            let span_w = cols[7].right() - cols[3].left() - badge_w;
            let galley = wrap(u.reason.clone(), span_w, t.text_2);
            height = height.max(galley.size().y);
            (None, Some(galley))
        }
    };
    let row_h = (height + 2.0 * ROW_PAD_Y).max(T_ROW_HEIGHT);
    let (rect, _) = ui.allocate_exact_size(vec2(width, row_h), Sense::hover());
    table::paint_row(ui, rect, PLAIN);
    let cols = columns(rect);
    ui.painter().galley(
        egui::pos2(cols[0].left() + table::CELL_PAD_X, rect.top() + ROW_PAD_Y),
        name,
        t.text,
    );
    if let Some(cells) = cells {
        for ((cell, text), right) in cols.iter().skip(1).zip(cells).zip(NUMERIC.iter().skip(1)) {
            table::paint_cell_text(ui, *cell, 1.0, &text, body.clone(), t.text, place(*right));
        }
    }
    if let Some(galley) = span {
        let invoice = bill.invoice.clone().unwrap_or_else(|| DASH.to_owned());
        let date = bill
            .invoice_date
            .map_or_else(|| DASH.to_owned(), |d| crate::ui::format::date_in(d, tr));
        for (cell, text) in [(cols[1], invoice), (cols[2], date)] {
            table::paint_cell_text(ui, cell, 1.0, &text, body.clone(), t.text, place(false));
        }
        let left = cols[3].left() + table::CELL_PAD_X;
        let line_h = ui.fonts_mut(|f| f.row_height(&body));
        let badge_w = paint_badge(
            ui,
            left,
            rect.top() + ROW_PAD_Y + line_h / 2.0,
            BadgeKind::Warn,
            &not_worked_out,
        );
        ui.painter().galley(
            egui::pos2(left + badge_w + 6.0, rect.top() + ROW_PAD_Y),
            galley,
            t.text_2,
        );
    }
    reason
}

/// The reasons under the table and the count of bills paid in time.
fn draw_footer(ui: &mut Ui, w: &UnpaidBillsWorking, reasons: &[String], tr: &Tr) {
    let t = tokens(ui);
    Frame::new()
        .inner_margin(Margin::symmetric(16, 10))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
            for line in reasons {
                para(ui, line, TEXT_META, t.bad);
            }
            let due = w
                .bills
                .iter()
                .filter(|bill| matches!(bill.status, Outcome::Value(BillStatus::Due(_))))
                .count();
            let mut line = tr.tf(
                "unpaid.note.paid",
                &[("count", &w.paid_in_time.to_string())],
            );
            line.push(' ');
            line.push_str(&if due == 0 {
                tr.t("unpaid.note.none_due")
            } else {
                tr.tf("unpaid.note.due", &[("count", &due.to_string())])
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 2.0);
                ui.add(
                    egui::Label::new(egui::RichText::new(line).size(TEXT_META).color(t.text_3))
                        .wrap(),
                );
                chip(ui, &tr.t("unpaid.chip.bills"));
            });
        });
}

/// A small tag in the books colours, reading `text` (the mock's `prov('books', ..)`).
fn chip(ui: &mut Ui, text: &str) {
    let t = tokens(ui);
    let (bg, fg) = crate::ui::prov::colors(crate::ui::prov::ProvKind::Books, &t);
    Frame::new()
        .fill(bg)
        .corner_radius(RADIUS_XS)
        .inner_margin(Margin::symmetric(5, 0))
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(text)
                        .font(bold_font(ui, TEXT_CAP))
                        .color(fg),
                )
                .wrap_mode(egui::TextWrapMode::Extend),
            );
        });
}

/// The s.16(6) lines of the rules card: the bills whose credit can be taken later because a
/// cancelled registration was restored, one line per day and return period, and the bills where
/// that is not known. Empty when no cancellation bears on a bill.
fn revocation_lines(w: &UnpaidBillsWorking, tr: &Tr) -> Vec<String> {
    let mut lines: Vec<(Result<ExtendedCredit, &str>, Vec<String>)> = Vec::new();
    for b in &w.bills {
        let found = match &b.credit_after_revocation {
            Outcome::Value(None) => continue,
            Outcome::Value(Some(more)) => Ok(*more),
            Outcome::Unsupported(u) => Err(u.reason.as_str()),
        };
        let name = b
            .invoice
            .clone()
            .or_else(|| b.invoice_date.map(|d| crate::ui::format::date_in(d, tr)))
            .unwrap_or_default();
        match lines.iter_mut().find(|(f, _)| *f == found) {
            Some((_, names)) => names.push(name),
            None => lines.push((found, vec![name])),
        }
    }
    lines
        .into_iter()
        .map(|(found, names)| {
            let bills = names.join(", ");
            match found {
                Ok(more) => tr.tf(
                    "unpaid.rule.revoked",
                    &[
                        ("bills", &bills),
                        ("date", &crate::ui::format::date_in(more.until, tr)),
                        ("from", &crate::ui::format::date_in(more.period_from, tr)),
                        ("to", &crate::ui::format::date_in(more.period_to, tr)),
                    ],
                ),
                Err(reason) => tr.tf(
                    "unpaid.rule.revoked_unknown",
                    &[("bills", &bills), ("reason", reason)],
                ),
            }
        })
        .collect()
}

/// The rules card under the table.
fn draw_rules(ui: &mut Ui, w: &UnpaidBillsWorking, tr: &Tr) {
    let limits: Vec<Date> = w
        .bills
        .iter()
        .filter_map(|b| match b.credit_latest_by {
            Outcome::Value(d) => Some(d),
            Outcome::Unsupported(_) => None,
        })
        .collect();
    let limit_line = match limits.as_slice() {
        [first, rest @ ..] if rest.iter().all(|d| d == first) => tr.tf(
            // 30 November, or the earlier day the annual return was furnished.
            if (first.month(), first.day()) == (time::Month::November, 30) {
                "unpaid.rule.limit_one"
            } else {
                "unpaid.rule.limit_furnished"
            },
            &[
                ("date", &crate::ui::format::date_in(*first, tr)),
                (
                    "year",
                    &format!("{}-{:02}", first.year() - 1, first.year().rem_euclid(100)),
                ),
            ],
        ),
        _ => tr.t("unpaid.rule.limit_many"),
    };
    crate::ui::card::card(ui, |ui| {
        ui.set_min_width(ui.available_width());
        title(ui, &tr.t("unpaid.rule.title"));
        let t = tokens(ui);
        let mut lines = vec![
            tr.t("unpaid.rule.reverse"),
            tr.t("unpaid.rule.count"),
            tr.t("unpaid.rule.reverse_charge"),
            limit_line,
        ];
        lines.extend(revocation_lines(w, tr));
        lines.push(tr.t("unpaid.rule.reclaim"));
        for (i, line) in lines.iter().enumerate() {
            if i > 0 {
                ui.add_space(6.0);
            }
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("\u{2022}")
                        .size(TEXT_BODY)
                        .color(t.text_2),
                );
                ui.add_space(8.0);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(line.as_str())
                            .size(TEXT_BODY)
                            .color(t.text_2),
                    )
                    .wrap(),
                );
            });
        }
    });
    ui.add_space(SPACE_3);
}

/// Widths of the Bill, Paid on, Payment counted, Credit re-availed and Earliest return columns of
/// the re-availed part; the Supplier column takes the rest.
const RE_WIDTHS: [f32; 5] = [110.0, 110.0, 130.0, 220.0, 150.0];
/// Which columns of the re-availed part hold figures, set to the right.
const RE_NUMERIC: [bool; 6] = [false, false, false, true, false, false];

/// The columns of a line of the re-availed part: Supplier, then the five fixed columns.
#[allow(clippy::float_arithmetic, reason = "laying out the columns")]
fn re_columns(line: Rect) -> [Rect; 6] {
    let fixed: f32 = RE_WIDTHS.iter().sum();
    let mut out = [line; 6];
    let mut x = line.right() - fixed;
    out[0] = Rect::from_min_max(line.min, egui::pos2(x, line.bottom()));
    for (slot, w) in out.iter_mut().skip(1).zip(RE_WIDTHS) {
        *slot = Rect::from_min_max(egui::pos2(x, line.top()), egui::pos2(x + w, line.bottom()));
        x += w;
    }
    out
}

/// The supplier's name, or a dash when the purchase names none the books know.
fn supplier_name(id: Option<LedgerId>, books: Option<&Books>) -> String {
    id.and_then(|id| books.and_then(|bk| bk.masters.ledgers.get(&id)))
        .map_or_else(|| DASH.to_owned(), |l| l.name.clone())
}

/// The tax heads of `c` that are not nil, as `IGST 4,608.00` or `CGST 2,304.00 + SGST 2,304.00`.
fn heads_text(c: &Gstr3bTaxAmounts, tr: &Tr) -> String {
    let parts: Vec<String> = [
        ("unpaid.re.igst", c.integrated),
        ("unpaid.re.cgst", c.central),
        ("unpaid.re.sgst", c.state_ut),
        ("unpaid.re.cess", c.cess),
    ]
    .into_iter()
    .filter(|(_, p)| !p.is_zero())
    .map(|(key, p)| tr.tf(key, &[("amount", &crate::ui::format::amount(p))]))
    .collect();
    if parts.is_empty() {
        crate::ui::format::amount(Paise::ZERO)
    } else {
        parts.join(" + ")
    }
}

/// The part for credit re-availed: one line per payment after the 180th day, then what each bill
/// was reversed for and what stays reversed.
fn draw_reavailed(ui: &mut Ui, w: &UnpaidBillsWorking, books: Option<&Books>, tr: &Tr) {
    crate::ui::card::card_flush(ui, |ui| {
        ui.set_min_width(ui.available_width());
        Frame::new()
            .inner_margin(Margin::symmetric(16, 12))
            .show(ui, |ui| {
                title(ui, &tr.t("unpaid.re.title"));
                para(ui, &tr.t("unpaid.re.lead"), TEXT_BODY, tokens(ui).text_2);
            });
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let width = ui.available_width();
        draw_re_head(ui, width, tr);
        for bill in &w.reavailed {
            draw_re_bill(ui, width, bill, books, tr);
        }
        let t = tokens(ui);
        Frame::new()
            .inner_margin(Margin::symmetric(16, 10))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
                for bill in &w.reavailed {
                    if let Outcome::Value(r) = &bill.reavailing {
                        para(ui, &re_summary(bill, r, tr), TEXT_META, t.text_3);
                    }
                }
            });
    });
}

/// What one bill was reversed for under Rule 37(1) and how much Rule 37(2) has given back.
fn re_summary(bill: &ReavailedBill, r: &Reavailing, tr: &Tr) -> String {
    let amount = |c: &Gstr3bTaxAmounts| {
        heads_total(c).map_or_else(|| DASH.to_owned(), crate::ui::format::amount)
    };
    let bill_name = bill.invoice.clone().unwrap_or_else(|| DASH.to_owned());
    let reversed = amount(&r.reversal.reversal);
    let period = period_text(r.reversal.tax_period, tr);
    if r.claims.still_reversed == Gstr3bTaxAmounts::default() {
        tr.tf(
            "unpaid.re.summary_all",
            &[
                ("bill", &bill_name),
                ("reversed", &reversed),
                ("period", &period),
            ],
        )
    } else {
        tr.tf(
            "unpaid.re.summary",
            &[
                ("bill", &bill_name),
                ("reversed", &reversed),
                ("period", &period),
                ("back", &amount(&r.claims.total)),
                ("left", &amount(&r.claims.still_reversed)),
            ],
        )
    }
}

/// The heading line of the re-availed part.
fn draw_re_head(ui: &mut Ui, width: f32, tr: &Tr) {
    let t = tokens(ui);
    let (head, _) = ui.allocate_exact_size(vec2(width, T_HEAD_HEIGHT), Sense::hover());
    table::paint_head_rule(ui, head);
    let font = bold_font(ui, TEXT_META);
    for ((cell, key), right) in re_columns(head)
        .into_iter()
        .zip([
            "unpaid.col.supplier",
            "unpaid.col.bill",
            "unpaid.re.col.paid",
            "unpaid.re.col.counted",
            "unpaid.re.col.credit",
            "unpaid.re.col.earliest",
        ])
        .zip(RE_NUMERIC)
    {
        table::paint_cell_text(
            ui,
            cell,
            1.0,
            &tr.t(key),
            font.clone(),
            t.text_3,
            place(right),
        );
    }
}

/// The lines of one bill of the re-availed part: one per payment, or one with the reason.
fn draw_re_bill(ui: &mut Ui, width: f32, bill: &ReavailedBill, books: Option<&Books>, tr: &Tr) {
    let supplier = supplier_name(bill.supplier, books);
    let invoice = bill.invoice.clone().unwrap_or_else(|| DASH.to_owned());
    match &bill.reavailing {
        Outcome::Value(r) => {
            for claim in &r.claims.claims {
                let cells = [
                    invoice.clone(),
                    crate::ui::format::date_in(claim.payment_date, tr),
                    crate::ui::format::amount(claim.payment_counted),
                    heads_text(&claim.credit, tr),
                    period_text(claim.earliest_period, tr),
                ];
                draw_re_line(ui, width, &supplier, Some(&cells), None, tr);
            }
        }
        Outcome::Unsupported(u) => {
            let refused = Some((invoice.as_str(), u.reason.as_str()));
            draw_re_line(ui, width, &supplier, None, refused, tr);
        }
    }
}

/// One line of the re-availed part: the supplier, then the five `cells`, or the bill and the
/// engine's `reason` where the figures would be.
#[allow(clippy::float_arithmetic, reason = "laying out the row")]
fn draw_re_line(
    ui: &mut Ui,
    width: f32,
    supplier: &str,
    cells: Option<&[String; 5]>,
    refused: Option<(&str, &str)>,
    tr: &Tr,
) {
    let t = tokens(ui);
    let body = egui::FontId::proportional(TEXT_BODY);
    let not_worked_out = tr.t("unpaid.not_worked_out");
    let probe = Rect::from_min_size(ui.cursor().min, vec2(width, T_ROW_HEIGHT));
    let cols = re_columns(probe);
    let name = ui.painter().layout(
        supplier.to_owned(),
        body.clone(),
        t.text,
        (cols[0].width() - 2.0 * table::CELL_PAD_X).max(1.0),
    );
    let mut height = name.size().y;
    let reason_galley = refused.map(|(_, reason)| {
        let badge_w = badge_width(ui, &not_worked_out) + 6.0;
        let room = cols[5].right() - cols[2].left() - badge_w;
        let galley = ui.painter().layout(
            reason.to_owned(),
            body.clone(),
            t.text_2,
            (room - 2.0 * table::CELL_PAD_X).max(1.0),
        );
        height = height.max(galley.size().y);
        galley
    });
    let row_h = (height + 2.0 * ROW_PAD_Y).max(T_ROW_HEIGHT);
    let (rect, _) = ui.allocate_exact_size(vec2(width, row_h), Sense::hover());
    table::paint_row(ui, rect, PLAIN);
    let cols = re_columns(rect);
    ui.painter().galley(
        egui::pos2(cols[0].left() + table::CELL_PAD_X, rect.top() + ROW_PAD_Y),
        name,
        t.text,
    );
    if let Some(cells) = cells {
        for ((cell, text), right) in cols
            .iter()
            .skip(1)
            .zip(cells)
            .zip(RE_NUMERIC.iter().skip(1))
        {
            table::paint_cell_text(ui, *cell, 1.0, text, body.clone(), t.text, place(*right));
        }
    }
    if let (Some((invoice, _)), Some(galley)) = (refused, reason_galley) {
        table::paint_cell_text(
            ui,
            cols[1],
            1.0,
            invoice,
            body.clone(),
            t.text,
            place(false),
        );
        let left = cols[2].left() + table::CELL_PAD_X;
        let line_h = ui.fonts_mut(|f| f.row_height(&body));
        let badge_w = paint_badge(
            ui,
            left,
            rect.top() + ROW_PAD_Y + line_h / 2.0,
            BadgeKind::Warn,
            &not_worked_out,
        );
        ui.painter().galley(
            egui::pos2(left + badge_w + 6.0, rect.top() + ROW_PAD_Y),
            galley,
            t.text_2,
        );
    }
}

/// Reads the screen's keys. Nothing is read while a text field has the keyboard.
fn read_keys(ui: &Ui) -> Vec<Cmd> {
    use egui::{Key, Modifiers};
    let ctx = ui.ctx();
    if ctx.egui_wants_keyboard_input() {
        return Vec::new();
    }
    let mut out = Vec::new();
    ctx.input_mut(|i| {
        if i.consume_key(Modifiers::NONE, Key::M) {
            out.push(Cmd::Record(GstFiling::Monthly));
        }
        if i.consume_key(Modifiers::NONE, Key::Q) {
            out.push(Cmd::Record(GstFiling::Quarterly));
        }
        if i.consume_key(Modifiers::NONE, Key::Escape) {
            out.push(Cmd::Back);
        }
    });
    out
}

impl Screen for UnpaidBillsScreen {
    fn title(&self, tr: &Tr) -> String {
        tr.t("unpaid.crumb")
    }

    fn page_title(&self, tr: &Tr) -> String {
        tr.t("unpaid.title")
    }

    fn subtitle(&self, tr: &Tr) -> Option<String> {
        Some(self.subtitle_text(tr))
    }

    fn sidebar_title(&self, tr: &Tr) -> String {
        tr.lit("GST returns")
    }

    fn key_bar_name(&self, tr: &Tr) -> String {
        tr.t("unpaid.crumb")
    }

    fn keys(&self, tr: &Tr) -> Vec<crate::screen::KeyHint> {
        use crate::screen::KeyHint;
        if self.asks() {
            return vec![
                KeyHint::new("M", tr.t("unpaid.filing.monthly_word")),
                KeyHint::new("Q", tr.t("unpaid.filing.quarterly_word")),
                KeyHint::new("Esc", tr.t("chrome.back")),
            ];
        }
        vec![KeyHint::new("Esc", tr.t("chrome.back"))]
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        self.tr = ctx.tr.clone();
        self.tick(ctx.api.as_ref());
        if self.call.is_pending() || self.wanted.is_some() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        self.draw(ui, ctx.books.as_ref())
    }
}
