//! The card of a read bill: its values, the questions, the lines, the figures and the checks.

use crate::screens::purchase_bill_photo::places_of;
use crate::ui::button::{ButtonKind, button};

use super::{
    BillLine, BillView, Color32, Confidence, Cuts, DrCr, DraftField, Frame, Icon, Margin, NoteKind,
    Paise, Photo, Pick, PrintedFigure, Prop, PropAction, PropState, ProvKind, ProviderPlace,
    RADIUS_M, RichText, SourceRef, Stroke, TEXT_BODY, TEXT_META, Texts, Ui, answers, border_width,
    conf, format, icon, kind, lit, note, para_text, prov, t, tokens,
};

/// The source chip's word for where the provider runs.
fn place_word(place: ProviderPlace) -> String {
    match place {
        ProviderPlace::ThisComputer => lit("Local model"),
        ProviderPlace::Cloud => lit("Your cloud provider"),
        ProviderPlace::Test => lit("Test provider"),
    }
}

/// The confidence band (the review queue's rule).
fn band(permille: u16) -> Confidence {
    if permille >= 850 {
        Confidence::High
    } else if permille >= ledgerly_api::AI_CONFIDENCE_THRESHOLD_PERMILLE {
        Confidence::Medium
    } else {
        Confidence::Low
    }
}

/// The proposal card (mock `purchase-bill.ledger-lines`). Returns the action and a ledger the
/// person chose for an open line.
pub(super) fn bill_card(
    ui: &mut Ui,
    photo: &Photo,
    view: &BillView,
    state: PropState,
    keys: bool,
    texts: &mut Texts,
    tr: &crate::i18n::Tr,
) -> (Option<PropAction>, Option<Pick>) {
    let blocked = view.checked.verdict.as_ref().err().map(String::as_str);
    let why = if blocked.is_some() {
        lit("Fix the red items first.")
    } else {
        t("s112.until_accept")
    };
    let (accept, edit, reject) = (lit("Accept"), t("s112.open_form"), lit("Reject"));
    let mut chose = None;
    let action = Prop::new(&why)
        .state(state)
        .accept(blocked.is_none(), blocked)
        .labels(&accept, &edit, &reject)
        .handles_keys(keys)
        .show(
            ui,
            |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    let head = match state {
                        PropState::Open => lit("Draft purchase voucher"),
                        PropState::Done => lit("Accepted"),
                        PropState::Rejected => lit("Rejected"),
                    };
                    ui.label(RichText::new(head).strong());
                    if state == PropState::Open {
                        ui.label(
                            RichText::new(lit("suggested by the bill reader")).size(TEXT_META),
                        );
                    }
                    // The sources on their own row: in one row with the kind they widen the
                    // card past its cell.
                    ui.end_row();
                    ui.label(RichText::new(photo.title()).size(TEXT_META));
                    let reader =
                        if photo.pictures().is_empty() && view.place != ProviderPlace::Cloud {
                            t("s112.no_model")
                        } else {
                            place_word(view.place)
                        };
                    ui.label(RichText::new(reader).size(TEXT_META));
                    if state == PropState::Open {
                        let _ = conf(ui, band(view.confidence), tr);
                    }
                });
            },
            |ui| chose = bill_body(ui, photo, view, state == PropState::Open, texts, tr),
            |ui| bill_checks(ui, view, tr),
        );
    (action, chose)
}

/// The values read from the bill head, each with where it came from.
fn bill_fields(ui: &mut Ui, photo: &Photo, view: &BillView, open: bool) -> Option<Pick> {
    let c = tokens(ui);
    let draft = &view.draft;
    let mut picked = None;
    let unread = lit("Not read");
    let date = draft
        .date
        .as_ref()
        .map_or_else(|| unread.clone(), |d| format::date(d.value));
    let text = |t: Option<&String>| t.cloned().unwrap_or_else(|| unread.clone());
    let doc = ProvKind::FromBill;
    let fields = [
        (
            "Supplier",
            Some((ProvKind::Ai, DraftField::PartyName)),
            text(draft.party_name.as_ref().map(|p| &p.value)),
        ),
        (
            "Supplier bill no.",
            Some((doc, DraftField::InvoiceNumber)),
            text(draft.invoice_number.as_ref().map(|p| &p.value)),
        ),
        ("Bill date", Some((doc, DraftField::Date)), date),
        ("File", None, photo.file.clone()),
        (
            "Supplier GSTIN",
            // A value not read has no source to show.
            draft
                .supplier_gstin
                .as_ref()
                .map(|_| (doc, DraftField::SupplierGstin)),
            text(draft.supplier_gstin.as_ref().map(|g| &g.value)),
        ),
    ];
    let (columns, width) = answers::columns(ui);
    egui::Grid::new(("bill-fields", view.id.0))
        .num_columns(columns)
        .spacing([24.0, 8.0])
        .show(ui, |ui| {
            for (n, (label, kind, value)) in fields.into_iter().enumerate() {
                if n > 0 && n.is_multiple_of(columns) {
                    ui.end_row();
                }
                ui.vertical(|ui| {
                    ui.set_width(width);
                    // A value that waits has a longer tag than its column may hold.
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(lit(label)).size(TEXT_META).color(c.text_3));
                        if let Some((kind, f)) = kind {
                            picked = review_tag(ui, view, f, kind, open).or(picked.take());
                        }
                    });
                    ui.label(RichText::new(value).size(TEXT_BODY).color(c.text));
                    if let Some((_, field)) = kind {
                        let source = match field {
                            DraftField::PartyName => draft.party_name.as_ref().map(|r| &r.source),
                            DraftField::InvoiceNumber => {
                                draft.invoice_number.as_ref().map(|r| &r.source)
                            }
                            DraftField::Date => draft.date.as_ref().map(|r| &r.source),
                            DraftField::SupplierGstin => {
                                draft.supplier_gstin.as_ref().map(|r| &r.source)
                            }
                            DraftField::PlaceOfSupply
                            | DraftField::RoundOff
                            | DraftField::Item(_)
                            | DraftField::LineLedger(_)
                            | DraftField::LineAmount(_)
                            | DraftField::DocumentTotal
                            | DraftField::DocumentTax => None,
                        };
                        cut(ui, (photo, view), field, source, open);
                    }
                });
            }
        });
    picked
}

/// The room the longest tag takes.
const TAG_ROOM: f32 = 90.0;

/// The tag beside a value read from the bill: its usual provenance, or, for a value that needs
/// review, "needs review" and a Confirm button until the person confirms it, then "you
/// confirmed". Returns the confirmation when the button was pressed.
fn review_tag(
    ui: &mut Ui,
    view: &BillView,
    field: DraftField,
    usual: ProvKind,
    open: bool,
) -> Option<Pick> {
    // A tag at the end of a row would break in two.
    if ui.available_size_before_wrap().x < TAG_ROOM {
        ui.end_row();
    }
    if !view.review.contains(&field) {
        let _ = prov(ui, usual);
        return None;
    }
    if view.edits.confirmed.contains(&field) {
        let _ = prov(ui, ProvKind::YouConfirmed);
        return None;
    }
    let _ = prov(ui, ProvKind::NeedsReview);
    if !open {
        return None;
    }
    answers::confirm_button(ui, field, &crate::i18n::current())
}

/// The bill's picture round a value that waits for the person's Confirm, under the value.
fn cut(
    ui: &mut Ui,
    (photo, view): (&Photo, &BillView),
    field: DraftField,
    source: Option<&SourceRef>,
    open: bool,
) {
    let waits = view.review.contains(&field) && !view.edits.confirmed.contains(&field);
    if let Some(source) = source.filter(|_| open && waits) {
        let width = ui.available_width();
        photo.cuts.show(ui, source, width);
    }
}

/// The widths the ledger and the amount of a line may take, so that the card stays in its cell.
#[expect(
    clippy::float_arithmetic,
    reason = "layout: the card's width less the Dr / Cr column and the gaps"
)]
fn line_widths(ui: &Ui) -> (f32, f32) {
    let room = (ui.available_width() - 80.0).max(200.0);
    let ledger = (room / 2.0).min(280.0);
    (ledger, room - ledger)
}

/// The draft lines; an open line has a ledger list the person chooses from.
fn bill_lines(ui: &mut Ui, photo: &Photo, view: &BillView, open: bool) -> Option<Pick> {
    let c = tokens(ui);
    let by_items = view.bill(&photo.cuts, open).by_items();
    let mut chose = None;
    let (ledger_width, amount_width) = line_widths(ui);
    egui::Grid::new(("bill-lines", view.id.0))
        .num_columns(3)
        .spacing([16.0, 6.0])
        .min_col_width(40.0)
        .show(ui, |ui| {
            for head in ["Dr / Cr", "Ledger", "Amount"] {
                ui.label(RichText::new(lit(head)).size(TEXT_META).color(c.text_3));
            }
            ui.end_row();
            for (n, line) in view.checked.lines.iter().enumerate() {
                ui.label(match line.side {
                    DrCr::Dr => "Dr",
                    DrCr::Cr => "Cr",
                });
                ui.vertical(|ui| {
                    ui.set_max_width(ledger_width);
                    if line.open && open && !by_items {
                        chose = ledger_chooser(ui, view, (n, line), ledger_width).or(chose.take());
                    } else {
                        ui.horizontal_wrapped(|ui| {
                            match &line.ledger {
                                Some(name) => ui.label(name),
                                None if line.head => ui.label(&line.read),
                                None if line.side == DrCr::Cr => ui
                                    .label(RichText::new(t("s112.supplier_above")).color(c.text_2)),
                                None if by_items && !view.draft.items.is_empty() => {
                                    ui.label(RichText::new(t("s112.rows_above")).color(c.text_2))
                                }
                                // The rows it would come from were not read: the note says so.
                                None if by_items => ui.label(&line.read),
                                None => ui.label(
                                    RichText::new(format!(
                                        "{} {}",
                                        lit("No ledger named"),
                                        line.read
                                    ))
                                    .color(c.bad),
                                ),
                            };
                            // The supplier's own field, or a choice of ledger, settles the rest.
                            if !line.open
                                && view.review.contains(&DraftField::LineLedger(n))
                                && !chosen_covers(view, DraftField::LineLedger(n))
                            {
                                chose = review_tag(
                                    ui,
                                    view,
                                    DraftField::LineLedger(n),
                                    ProvKind::FromBill,
                                    open,
                                )
                                .or(chose.take());
                            }
                        });
                    }
                    // The name of a tax head can stand apart from its amount.
                    let draft = view.draft.lines.get(n);
                    let apart = draft.filter(|l| l.ledger_name.source != l.amount.source);
                    let covered = chosen_covers(view, DraftField::LineLedger(n));
                    let name = apart.filter(|_| !covered).map(|l| &l.ledger_name.source);
                    cut(ui, (photo, view), DraftField::LineLedger(n), name, open);
                });
                ui.vertical(|ui| {
                    ui.set_max_width(amount_width);
                    let field = DraftField::LineAmount(n);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(format::amount(line.amount));
                        chose =
                            review_tag(ui, view, field, ProvKind::FromBill, open).or(chose.take());
                    });
                    let read = view.draft.lines.get(n).map(|l| &l.amount.source);
                    cut(ui, (photo, view), field, read, open);
                });
                ui.end_row();
            }
            unread_rows(ui, view);
        });
    chose
}

/// A row for each amount the bill should print and that was not read. Once the engine has its
/// figures the table under this one names them.
fn unread_rows(ui: &mut Ui, view: &BillView) {
    let c = tokens(ui);
    let unread = view.checked.unread.iter();
    for name in unread.filter(|_| view.checked.bill.figures.is_empty()) {
        ui.label("Dr");
        ui.label(RichText::new(name).color(c.text_2));
        let words = RichText::new(lit("Not read")).size(TEXT_META);
        ui.label(words.color(c.text_3));
        ui.end_row();
    }
}

/// The ledger list of an open line, with the words it was read from. Returns the ledger chosen.
fn ledger_chooser(
    ui: &mut Ui,
    view: &BillView,
    (n, line): (usize, &BillLine),
    width: f32,
) -> Option<Pick> {
    let c = tokens(ui);
    let shown = line
        .ledger
        .clone()
        .unwrap_or_else(|| lit("Choose a ledger"));
    let id = egui::Id::unique(("bill-line", view.id.0, n));
    let accounts = &view.checked.lists.accounts;
    let chose = answers::choose(ui, (id, &line.read), &shown, width.min(220.0), accounts)
        .map(|ledger| Pick::Ledger(n, ledger));
    ui.add(
        egui::Label::new(
            RichText::new(format!(
                "{} \"{}\": {}",
                lit("Read"),
                line.read,
                lit("the bill names no ledger for it")
            ))
            .size(TEXT_META)
            .color(c.text_3),
        )
        .wrap(),
    );
    chose
}

/// The card's fields, lines and totals. Returns a ledger chosen for an open line.
fn bill_body(
    ui: &mut Ui,
    photo: &Photo,
    view: &BillView,
    open: bool,
    texts: &mut Texts,
    tr: &crate::i18n::Tr,
) -> Option<Pick> {
    let c = tokens(ui);
    let bill = view.bill(&photo.cuts, open);
    let mut chose = bill_fields(ui, photo, view, open);
    ui.add_space(10.0);
    chose = answers::questions(ui, &bill, texts, tr).or(chose.take());
    chose = answers::item_rows(ui, &bill, &view.review, tr).or(chose.take());
    ui.add_space(10.0);
    chose = bill_lines(ui, photo, view, open).or(chose.take());
    answers::figures(ui, &bill, tr);
    if view.checked.bill.figures.iter().any(PrintedFigure::differs) {
        ui.add_space(6.0);
        ui.add(egui::Label::new(para_text(&t("s112.differs"), TEXT_META, c.text)).wrap());
    }
    ui.add_space(10.0);
    ui.add(
        egui::Label::new(para_text(
            &if view.review.is_empty() {
                t("s112.masters_note")
            } else if view.some_sure() {
                t("s112.some_wait")
            } else {
                lit("The OCR reader gives no confidence, so nothing it read is kept until you confirm it against the photo. Tab to a Confirm button; Space confirms.")
            },
            TEXT_META,
            c.text_2,
        ))
        .wrap(),
    );
    // The table above has the same totals once the engine made its own.
    if view.checked.bill.figures.is_empty() {
        ui.add_space(6.0);
        chose = totals_box(ui, photo, view, open).or(chose.take());
    }
    if open {
        chose = together(ui, photo, view).or(chose.take());
    }
    // In a company with GST the supplier and the tax ledgers are asked for above.
    let missing = view.draft.create_ledgers.iter();
    for name in missing.filter(|_| !view.checked.lists.gst && bill.party().is_none()) {
        ui.add_space(6.0);
        note(
            ui,
            NoteKind::Warn,
            &format!(
                "{} \"{name}\". {}",
                lit("No ledger named"),
                lit("The assistant does not invent ledgers. Pick one, or create it in Masters.")
            ),
        );
    }
    chose
}

/// The button that confirms the values of a PDF's own words together. It stands under all of them
/// and works once each was in sight beside its place on the page. The supplier, the bill's number,
/// its date and its place of supply are never among them: nothing works those out again. Nor is a
/// value read from a picture.
fn together(ui: &mut Ui, photo: &Photo, view: &BillView) -> Option<Pick> {
    let supplier = |n: usize| view.draft.lines.get(n).is_some_and(|l| l.side == DrCr::Cr);
    let fields: Vec<DraftField> = view
        .review
        .iter()
        .copied()
        .filter(|field| !view.edits.confirmed.contains(field))
        .filter(|field| match *field {
            DraftField::PartyName
            | DraftField::SupplierGstin
            | DraftField::InvoiceNumber
            | DraftField::Date
            | DraftField::PlaceOfSupply => false,
            DraftField::LineLedger(n) => !supplier(n),
            DraftField::LineAmount(_)
            | DraftField::Item(_)
            | DraftField::DocumentTotal
            | DraftField::DocumentTax
            | DraftField::RoundOff => true,
        })
        .filter(|field| photo.cuts.all_words(&places_of(&view.draft, *field)))
        .collect();
    if fields.len() < 2 {
        return None;
    }
    let seen = |field: &DraftField| photo.cuts.all_words_seen(&places_of(&view.draft, *field));
    let ready = fields.iter().all(seen);
    let count = fields.len().to_string();
    let label = crate::i18n::tf("s112.together", &[("count", &count)]);
    ui.add_space(8.0);
    let clicked = ui
        .add_enabled_ui(ready, |ui| {
            button(ui, &label, None, ButtonKind::Secondary).clicked()
        })
        .inner;
    let line = if ready {
        "s112.together_not"
    } else {
        "s112.together_look"
    };
    let c = tokens(ui);
    ui.add(egui::Label::new(para_text(&t(line), TEXT_META, c.text_2)).wrap());
    clicked.then_some(Pick::ConfirmAll(fields))
}

/// An amount as read from the bill, or "Not read".
fn read_amount(ui: &Ui, read: Option<&ledgerly_api::Transcribed<Paise>>) -> RichText {
    let t = tokens(ui);
    read.map_or_else(
        || {
            RichText::new(lit("Not read"))
                .size(TEXT_META)
                .color(t.text_3)
        },
        |p| {
            RichText::new(format::amount(p.value))
                .size(TEXT_BODY)
                .color(t.text)
        },
    )
}

/// The printed total and tax as read, and the engine's total only when the engine made one, side by
/// side.
fn totals_box(ui: &mut Ui, photo: &Photo, view: &BillView, open: bool) -> Option<Pick> {
    let mut picked = None;
    let c = tokens(ui);
    let draft = &view.draft;
    let printed = [
        (
            lit("Printed total"),
            DraftField::DocumentTotal,
            draft.document_total.as_ref(),
            true,
        ),
        (
            lit("Printed tax"),
            DraftField::DocumentTax,
            draft.document_tax.as_ref(),
            true,
        ),
        (
            t("s112.fig.round_off"),
            DraftField::RoundOff,
            draft.round_off.as_ref(),
            false,
        ),
    ];
    Frame::new()
        .fill(c.surface_2)
        .stroke(Stroke::new(border_width(kind(ui)), c.border))
        .corner_radius(RADIUS_M)
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let (label_width, value_width) = line_widths(ui);
            egui::Grid::new(("bill-totals", view.id.0))
                .num_columns(2)
                .spacing([16.0, 4.0])
                .show(ui, |ui| {
                    for (label, field, read, always) in printed {
                        if read.is_none() && !always {
                            continue;
                        }
                        // In a cell of its own: a second row of tags makes the line higher.
                        ui.vertical(|ui| {
                            ui.set_max_width(label_width);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(label).size(TEXT_META).color(c.text_2));
                                if read.is_some() {
                                    picked = review_tag(ui, view, field, ProvKind::FromBill, open)
                                        .or(picked.take());
                                }
                            });
                        });
                        let value = read_amount(ui, read);
                        ui.vertical(|ui| {
                            ui.set_max_width(value_width);
                            ui.label(value);
                            let source = read.map(|r| &r.source);
                            cut(ui, (photo, view), field, source, open);
                        });
                        ui.end_row();
                    }
                    ui.horizontal(|ui| {
                        let label = lit("Engine total");
                        ui.label(RichText::new(label).size(TEXT_META).color(c.text_2));
                        let _ = prov(ui, ProvKind::Engine);
                    });
                    ui.label(view.checked.engine_total.map_or_else(
                        || {
                            RichText::new(lit("Shown when the engine makes the voucher"))
                                .size(TEXT_META)
                                .color(c.text_3)
                        },
                        |total| {
                            RichText::new(format::amount(total))
                                .size(TEXT_BODY)
                                .color(c.text)
                                .strong()
                        },
                    ));
                    ui.end_row();
                });
        });
    picked
}

/// The engine's checks under the card.
fn bill_checks(ui: &mut Ui, view: &BillView, tr: &crate::i18n::Tr) {
    let t = tokens(ui);
    let waiting = view
        .review
        .iter()
        .filter(|f| !view.edits.confirmed.contains(f) && !chosen_covers(view, **f))
        .count();
    let mut lines: Vec<(Icon, Color32, String)> = Vec::new();
    if waiting > 0 {
        let words = if waiting == 1 {
            lit("value read from the bill needs review: confirm it against the photo.")
        } else {
            lit("values read from the bill need review: confirm each against the photo.")
        };
        lines.push((Icon::X, t.bad, format!("{waiting} {words}")));
    }
    for (sure, line) in answers::outcome_lines(&view.bill(&Cuts::default(), true), tr) {
        lines.push(if sure {
            (Icon::Check, t.ok, line)
        } else {
            (Icon::Info, t.text_2, line)
        });
    }
    for found in &view.rejected {
        let words = [("text", found.text.as_str()), ("reason", &found.reason)];
        let key = if view.keeps(&found.field) {
            "s112.doubtful"
        } else {
            "s112.not_used"
        };
        lines.push((Icon::Info, t.text_2, tr.tf(key, &words)));
    }
    lines.push(match &view.checked.verdict {
        Ok(()) => (Icon::Check, t.ok, lit("Dr equals Cr (engine).")),
        Err(_) if waiting > 0 => (
            Icon::X,
            t.bad,
            lit("Confirm each value read from the bill."),
        ),
        Err(reason) => (Icon::X, t.bad, sentence_case(reason)),
    });
    if let (Some(date), Some(lock)) = view.checked.dates {
        lines.push(if date > lock {
            (
                Icon::Check,
                t.ok,
                format!("{} {}", format::date(date), lit("is after the lock date.")),
            )
        } else {
            (
                Icon::X,
                t.bad,
                format!(
                    "{} {} {}{}",
                    format::date(date),
                    lit("is on or before the lock date,"),
                    format::date(lock),
                    lit("; the engine refuses it.")
                ),
            )
        });
    }
    for (glyph, color, line) in lines {
        ui.horizontal_wrapped(|ui| {
            icon(ui, glyph, color);
            ui.label(RichText::new(line).size(TEXT_META).color(color));
        });
    }
}

/// Whether `field` is settled by a ledger choice rather than a confirmation: the ledger of a line
/// the person chose one for, or of a line that names none and waits for their choice.
fn chosen_covers(view: &BillView, field: DraftField) -> bool {
    match field {
        // A line that names no ledger is the person's choice, made in its select and checked
        // as "Choose a ledger": it is not a value to confirm (the mock's count leaves it out).
        DraftField::LineLedger(n) => {
            view.edits.line_ledgers.iter().any(|(i, _)| *i == n)
                || (view.edits.bill.party.is_some()
                    && view.draft.lines.get(n).is_some_and(|l| l.side == DrCr::Cr))
                || view.draft.lines.get(n).is_some_and(|l| l.ledger.is_none())
        }
        // A ledger the person chose stands instead of the name read, and a place they gave instead
        // of the one printed.
        DraftField::PartyName => view.edits.bill.party.is_some(),
        DraftField::PlaceOfSupply => view.edits.place_of_supply.is_some(),
        DraftField::Date
        | DraftField::InvoiceNumber
        | DraftField::SupplierGstin
        | DraftField::LineAmount(_)
        | DraftField::DocumentTotal
        | DraftField::DocumentTax
        | DraftField::RoundOff
        | DraftField::Item(_) => false,
    }
}

/// `text` with its first letter upper case, for an engine reason that starts a sentence.
fn sentence_case(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}
