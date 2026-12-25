//! The print preview (card S14): the pages of a PDF as the print engine laid them out, and the
//! panel that saves them.
//!
//! The pages are the engine's own (`ledgerly_api::PrintedDocument`, from the same render that
//! wrote the PDF): this draws each text, rule and fill where the engine put it and lays out
//! nothing itself. The mock's state is `profit-and-loss.print-preview` (index.html:2255): the
//! paper at the left, a card at the right with the paper, the page count and the destination,
//! and the Save as PDF and Close buttons. Every report and invoice that prints uses it.

use egui::{
    Color32, CursorIcon, FontId, Id, Key, Layout, Modifiers, Rect, Role, ScrollArea, Sense, Stroke,
    StrokeKind, Ui, pos2, vec2,
};
use ledgerly_api::{
    AdvanceVoucherKind, CopyLabel, Logo, PageItem, PageLayout, PageSelection, Paper, PrintSetup,
    PrintedDocument,
};

use crate::theme::{RADIUS_XS, TEXT_BODY, TEXT_H2, TEXT_META};
use crate::ui::button::{ButtonKind, button, button_icon};
use crate::ui::card::card;
use crate::ui::icon::Icon;
use crate::ui::note::{NoteKind, note_with_icon};
use crate::ui::{a11y, bold_font, para, para_text, tokens};

/// Width of the card at the right (the mock's `grid-template-columns:1fr 280px`).
const SIDE_WIDTH: f32 = 280.0;
/// Gap between the paper and the card (the mock's `gap:16px`).
const GAP: f32 = 16.0;
/// Gap between two pages.
const PAGE_GAP: f32 = 12.0;
/// The widest a page is drawn, so a wide window does not blow the text up.
const MAX_PAGE_WIDTH: f32 = 760.0;
/// Room kept for the scroll bar beside the pages.
const SCROLL_BAR: f32 = 14.0;
/// Height of a row of the card's table, and the width of its caption column.
const ROW_HEIGHT: f32 = 34.0;
const ROW_LABEL: f32 = 96.0;
/// The ink on the paper, in every theme: paper is white (the mock's `#1c1b19` on `#fff`).
const INK: Color32 = Color32::from_rgb(0x1c, 0x1b, 0x19);
/// Points one arrow key press scrolls the pages; a Page key scrolls ten times that.
const SCROLL_STEP: f32 = 48.0;

/// What the user did in the preview this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewAction {
    /// Nothing.
    None,
    /// Save as PDF (Ctrl+P or the button).
    Save,
    /// Lay the pages out again with the settings in the card (Enter or the button).
    Update,
    /// Close the preview (Esc or the button).
    Close,
    /// Send the pages to the chosen printer (P or the button; round s49).
    Print,
}

/// What the print service said about its printers (round s49).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrinterState {
    /// The service is being asked.
    Asking,
    /// The printers it offers (none when no printer is set up).
    Found(crate::printer::Printers),
    /// It could not be asked, and why (put into words when drawn, in the screen's language).
    NoService(crate::printer::PrintServiceError),
}

/// The settings as typed in the card: text the user edits, read into a [`PrintSetup`] only when
/// the preview is updated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrintForm {
    /// The paper chosen with the A4 and A5 tabs.
    pub paper: Paper,
    /// Copies, as typed.
    pub copies: String,
    /// The number printed on the first page, as typed.
    pub first_page: String,
    /// Pages to print, as typed; blank means every page.
    pub pages: String,
    /// "Show base & foreign currency for total": `None` when the document has no amount in a
    /// foreign currency, so the switch is not shown; else whether it is on (off at first).
    pub base_and_foreign_total: Option<bool>,
    /// The copies the document can be marked as, each with whether it prints (round s110); empty
    /// for a document with no marked copies, so no switch is shown.
    pub copy_labels: Vec<(CopyLabel, bool)>,
    /// The switches as the document set them; while `copy_labels` is the same, nothing was chosen
    /// and the document marks its copies itself.
    pub unchosen_labels: Vec<(CopyLabel, bool)>,
    /// The GST voucher of an advance the document can print as, and whether it does (round s111):
    /// `None` for a voucher that takes or refunds no advance, so no switch is shown. Off at first.
    pub advance_voucher: Option<(AdvanceVoucherKind, bool)>,
    /// The printers the system offers (round s49).
    pub printers: PrinterState,
    /// The printer chosen in the card: the default at first.
    pub printer: Option<String>,
}

impl Default for PrintForm {
    fn default() -> Self {
        Self {
            paper: Paper::A4,
            copies: "1".to_owned(),
            first_page: "1".to_owned(),
            pages: String::new(),
            base_and_foreign_total: None,
            copy_labels: Vec::new(),
            unchosen_labels: Vec::new(),
            advance_voucher: None,
            printers: PrinterState::Asking,
            printer: None,
        }
    }
}

impl PrintForm {
    /// Offers the copies a document can be marked as, none chosen yet.
    pub fn offer_copies(&mut self, labels: Vec<(CopyLabel, bool)>) {
        self.copy_labels.clone_from(&labels);
        self.unchosen_labels = labels;
    }

    /// Sets the switches to the `marks` that printed, unless the user chose copies.
    pub fn show_marks(&mut self, marks: &[CopyLabel]) {
        if self.copy_labels != self.unchosen_labels {
            return;
        }
        for (label, on) in &mut self.copy_labels {
            *on = marks.contains(label);
        }
        self.unchosen_labels.clone_from(&self.copy_labels);
    }

    /// The settings the card holds.
    ///
    /// # Errors
    /// The words for the field that is not a number or a page range, or whose number the engine
    /// refuses; the page range is checked against the document by the engine, later.
    pub fn to_setup(&self) -> Result<PrintSetup, String> {
        let copies = self
            .copies
            .trim()
            .parse::<u8>()
            .map_err(|_e| format!("Copies must be a whole number, not \"{}\".", self.copies))?;
        let first_page_number = self.first_page.trim().parse::<u32>().map_err(|_e| {
            format!(
                "First page number must be a whole number, not \"{}\".",
                self.first_page
            )
        })?;
        let pages = PageSelection::parse(&self.pages).map_err(|e| e.to_string())?;
        let setup = PrintSetup {
            paper: Some(self.paper),
            copies,
            pages,
            first_page_number,
            base_and_foreign_total: self.base_and_foreign_total.unwrap_or(false),
            copy_labels: (self.copy_labels != self.unchosen_labels).then(|| {
                let on = self.copy_labels.iter().filter(|(_, on)| *on);
                on.map(|(label, _)| *label).collect()
            }),
            advance_voucher: self.advance_voucher.is_some_and(|(_, on)| on),
        };
        setup.check().map_err(|e| e.to_string())?;
        Ok(setup)
    }
}

/// The paper the pages are laid on, named by size and orientation: A4 is 210 x 297 mm, which the
/// print engine lays out as 595 x 842 points, and A5 is 148 x 210 mm, 420 x 595 points. Any
/// other size is given in points.
#[must_use]
pub fn paper_label(width: i32, height: i32) -> String {
    let (short, long) = (width.min(height), width.max(height));
    let name = match (short, long) {
        (595, 842) => Some("A4"),
        (420, 595) => Some("A5"),
        _ => None,
    };
    let orientation = if width <= height {
        "portrait"
    } else {
        "landscape"
    };
    match name {
        Some(name) => format!("{name}, {orientation}"),
        None => format!("{width} x {height} points, {orientation}"),
    }
}

/// The note while the PDF is being prepared (the mock's `profit-and-loss.print-busy`).
pub fn draw_busy(ui: &mut Ui) {
    note_with_icon(ui, NoteKind::Info, Icon::Clock, |ui, ink| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(
                egui::RichText::new(crate::i18n::lit("Preparing the PDF."))
                    .font(bold_font(ui, TEXT_META))
                    .color(ink),
            );
            ui.label(para_text(
                &crate::i18n::lit("The preview opens when it is ready."),
                TEXT_META,
                ink,
            ));
        });
    });
    ui.add_space(12.0);
}

/// The keys of the preview this frame: Ctrl+P saves, P prints when no field of the card is being
/// typed in, Enter updates, Esc closes.
fn read_keys(ui: &Ui) -> PreviewAction {
    let typing = ui.ctx().egui_wants_keyboard_input();
    ui.ctx().input_mut(|i| {
        if i.consume_key(Modifiers::COMMAND, Key::P) {
            PreviewAction::Save
        } else if !typing && i.consume_key(Modifiers::NONE, Key::P) {
            PreviewAction::Print
        } else if i.consume_key(Modifiers::NONE, Key::Enter) {
            PreviewAction::Update
        } else if i.consume_key(Modifiers::NONE, Key::Escape) {
            PreviewAction::Close
        } else {
            PreviewAction::None
        }
    })
}

/// Draws the preview in the space left under the page head and returns what was asked.
pub fn show(
    ui: &mut Ui,
    doc: &PrintedDocument,
    form: &mut PrintForm,
    error: Option<&str>,
) -> PreviewAction {
    let mut action = read_keys(ui);
    let room = ui.available_size();
    let paper_width = (room.x - SIDE_WIDTH - GAP).max(240.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.allocate_ui_with_layout(
            vec2(paper_width, room.y),
            Layout::top_down(egui::Align::Min),
            |ui| draw_pages(ui, doc, paper_width),
        );
        ui.add_space(GAP);
        ui.allocate_ui_with_layout(
            vec2(SIDE_WIDTH, room.y),
            Layout::top_down(egui::Align::Min),
            |ui| {
                let side = ScrollArea::vertical()
                    .id_salt("print-preview-card")
                    .show(ui, |ui| draw_side(ui, doc, form, error))
                    .inner;
                if side != PreviewAction::None {
                    action = side;
                }
            },
        );
    });
    action
}

/// The pages, one under the other, in a scroll area that the arrow and Page keys also move.
fn draw_pages(ui: &mut Ui, doc: &PrintedDocument, width: f32) {
    let page_width = (width - SCROLL_BAR).clamp(200.0, MAX_PAGE_WIDTH);
    let total = doc.pages.len();
    let keys = ui.ctx().input_mut(|i| {
        let mut moved = 0.0_f32;
        for (key, by) in [
            (Key::ArrowDown, -SCROLL_STEP),
            (Key::ArrowUp, SCROLL_STEP),
            (Key::PageDown, -SCROLL_STEP * 10.0),
            (Key::PageUp, SCROLL_STEP * 10.0),
        ] {
            if i.consume_key(Modifiers::NONE, key) {
                moved += by;
            }
        }
        moved
    });
    ScrollArea::vertical()
        .id_salt("print-preview-pages")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if keys != 0.0 {
                ui.scroll_with_delta(vec2(0.0, keys));
            }
            ui.spacing_mut().item_spacing.y = PAGE_GAP;
            for (n, page) in doc.pages.iter().enumerate() {
                draw_page(ui, page, page_width, n + 1, total);
            }
        });
}

/// `v` points as an `f32` (layout values are small whole numbers).
fn pt(v: i32) -> f32 {
    f32::from(i16::try_from(v).unwrap_or(i16::MAX))
}

/// One page, white, scaled to `width`, with every item where the engine put it.
fn draw_page(ui: &mut Ui, page: &PageLayout, width: f32, number: usize, total: usize) {
    let t = tokens(ui);
    let scale = width / pt(page.width).max(1.0);
    let (rect, response) =
        ui.allocate_exact_size(vec2(width, pt(page.height) * scale), Sense::hover());
    a11y::name(
        ui,
        &response,
        Role::Image,
        &crate::i18n::tf(
            "print.page_n_of",
            &[
                ("number", &number.to_string()),
                ("total", &total.to_string()),
            ],
        ),
    );
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, RADIUS_XS, Color32::WHITE);
    painter.rect_stroke(
        rect,
        RADIUS_XS,
        Stroke::new(1.0, t.border_strong),
        StrokeKind::Inside,
    );
    let at = |x: i32, y: i32| pos2(rect.min.x + pt(x) * scale, rect.min.y + pt(y) * scale);
    for image in &page.images {
        let area = Rect::from_min_max(
            at(image.x, image.y),
            at(
                image.x.saturating_add(image.w),
                image.y.saturating_add(image.h),
            ),
        );
        draw_logo(&painter, &image.logo, area);
    }
    for item in &page.items {
        match item {
            PageItem::Text {
                x,
                baseline,
                size,
                bold,
                text,
                width: box_width,
            } => {
                let font = if *bold {
                    bold_font(ui, pt(*size) * scale)
                } else {
                    FontId::proportional(pt(*size) * scale)
                };
                let galley = painter.layout_no_wrap(text.clone(), font, INK);
                // The engine's width is Helvetica's; the face here differs a little. The text is
                // centred in the engine's box so a right-aligned figure still ends where the
                // engine ended it, and is never wider than the box.
                let wanted = pt(*box_width) * scale;
                let have = galley.size().x;
                let (galley, have) = if have > wanted && wanted > 0.0 {
                    let font = if *bold {
                        bold_font(ui, pt(*size) * scale * wanted / have)
                    } else {
                        FontId::proportional(pt(*size) * scale * wanted / have)
                    };
                    let fitted = painter.layout_no_wrap(text.clone(), font, INK);
                    let w = fitted.size().x;
                    (fitted, w)
                } else {
                    (galley, have)
                };
                let left = at(*x, 0).x + (wanted - have) / 2.0;
                let top = at(0, *baseline).y - galley.size().y * 0.8;
                painter.galley(pos2(left, top), galley, INK);
            }
            PageItem::Rule { x1, x2, y } => {
                painter.line_segment(
                    [at(*x1, *y), at(*x2, *y)],
                    Stroke::new((0.5 * scale).max(0.75), INK),
                );
            }
            PageItem::Fill { x, y, w, h } => {
                painter.rect_filled(Rect::from_min_max(at(*x, *y), at(x + w, y + h)), 0.0, INK);
            }
        }
    }
}

/// Draws `logo` over `area`. Its texture is made once and kept while the same logo is drawn.
pub(crate) fn draw_logo(painter: &egui::Painter, logo: &Logo, area: Rect) {
    let ctx = painter.ctx();
    let key = Id::unique("company-logo-texture");
    let kept = ctx.data(|d| d.get_temp::<(Logo, egui::TextureHandle)>(key));
    let texture = match kept {
        Some((of, texture)) if of == *logo => texture,
        Some(_) | None => {
            let pixels = |v: u32| usize::try_from(v).unwrap_or(0);
            let size = [pixels(logo.width()), pixels(logo.height())];
            let image = egui::ColorImage::from_rgb(size, logo.rgb());
            let made = ctx.load_texture("company-logo", image, egui::TextureOptions::LINEAR);
            ctx.data_mut(|d| d.insert_temp(key, (logo.clone(), made.clone())));
            made
        }
    };
    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    painter.image(texture.id(), area, whole, Color32::WHITE);
}

/// A switch row of the card: the switch, then its words.
pub(crate) fn switch_row(ui: &mut Ui, on: &mut bool, label: &str) {
    let ink = tokens(ui).text;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        if crate::ui::switch::switch(ui, *on, Sense::click(), label).clicked() {
            *on = !*on;
        }
        ui.add(egui::Label::new(para_text(label, TEXT_BODY, ink)).wrap());
    });
}

/// The name of a copy in the card, "Original for recipient".
fn copy_name(label: CopyLabel) -> String {
    crate::i18n::t(match label {
        CopyLabel::OriginalForRecipient => "print.copy.recipient",
        CopyLabel::DuplicateForTransporter => "print.copy.transporter",
        CopyLabel::TriplicateForSupplier => "print.copy.supplier_third",
        CopyLabel::DuplicateForSupplier => "print.copy.supplier_second",
        CopyLabel::OriginalForConsignee => "print.copy.consignee",
        CopyLabel::TriplicateForConsigner => "print.copy.consigner",
    })
}

/// A captioned single-line field of the card; `bad` marks it and says why underneath.
fn field(ui: &mut Ui, label: &str, text: &mut String, width: f32, hint: &str, bad: Option<&str>) {
    let t = tokens(ui);
    ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(egui::Align::Min), |ui| {
        ui.set_width(width);
        ui.label(para_text(label, TEXT_META, t.text_2));
        let edit = crate::ui::form::line(text)
            .desired_width(width)
            .hint_text(hint);
        let response = a11y::text_edit(ui, label, edit);
        if bad.is_some() {
            ui.painter().rect_stroke(
                response.rect,
                RADIUS_XS,
                Stroke::new(1.5, t.bad),
                StrokeKind::Outside,
            );
        }
        if let Some(why) = bad {
            ui.add_space(2.0);
            para(ui, why, TEXT_META, t.bad);
        }
    });
}

/// The settings of the card: paper, copies, first page number and pages to print (the mock's
/// `profit-and-loss.print-config`).
fn draw_settings(ui: &mut Ui, form: &mut PrintForm, error: Option<&str>) {
    let inner = SIDE_WIDTH - 34.0;
    let t = tokens(ui);
    let paper = usize::from(form.paper == Paper::A5);
    ui.label(para_text(&crate::i18n::lit("Paper"), TEXT_META, t.text_2));
    let picked = crate::ui::tabs::tab_strip(ui, &["A4", "A5"], Some(paper));
    match picked.clicked {
        Some(0) => form.paper = Paper::A4,
        Some(1) => form.paper = Paper::A5,
        Some(_) | None => {}
    }
    ui.add_space(6.0);
    let half = (inner - 8.0) / 2.0;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        field(
            ui,
            &crate::i18n::lit("Copies"),
            &mut form.copies,
            half,
            "",
            None,
        );
        field(
            ui,
            &crate::i18n::lit("First page number"),
            &mut form.first_page,
            half,
            "",
            None,
        );
    });
    ui.add_space(6.0);
    field(
        ui,
        &crate::i18n::lit("Pages to print"),
        &mut form.pages,
        inner,
        &crate::i18n::lit("All"),
        error,
    );
    if let Some(on) = form.base_and_foreign_total.as_mut() {
        // The mock's `sales-invoice.print-forex`: a switch, then its words.
        ui.add_space(6.0);
        let label = crate::i18n::lit("Show base & foreign currency for total");
        switch_row(ui, on, &label);
    }
    if let Some((kind, on)) = form.advance_voucher.as_mut() {
        ui.add_space(6.0);
        let label = crate::i18n::t(match kind {
            AdvanceVoucherKind::Receipt => "print.advance.receipt",
            AdvanceVoucherKind::Refund => "print.advance.refund",
        });
        switch_row(ui, on, &label);
    }
    if !form.copy_labels.is_empty() {
        // The mock's `sales-invoice.print-copies`: a switch for each copy the rule marks.
        ui.add_space(6.0);
        ui.label(para_text(
            &crate::i18n::t("print.copy.title"),
            TEXT_META,
            t.text_2,
        ));
        for (label, on) in &mut form.copy_labels {
            ui.add_space(4.0);
            switch_row(ui, on, &copy_name(*label));
        }
    }
    ui.add_space(8.0);
}

/// The card at the right: the settings, the pages, the destination and the buttons.
#[allow(
    clippy::too_many_lines,
    reason = "one drawing pass of the screen, a line for each part of it"
)]
fn draw_side(
    ui: &mut Ui,
    doc: &PrintedDocument,
    form: &mut PrintForm,
    error: Option<&str>,
) -> PreviewAction {
    let t = tokens(ui);
    let mut action = PreviewAction::None;
    card(ui, |ui| {
        ui.set_width(SIDE_WIDTH - 34.0);
        ui.label(
            egui::RichText::new(crate::i18n::lit("Print preview"))
                .font(bold_font(ui, TEXT_H2))
                .color(t.text),
        );
        ui.add_space(10.0);
        draw_settings(ui, form, error);
        let inner = SIDE_WIDTH - 34.0;
        let shown = if doc.copies > 1 {
            crate::i18n::tf(
                "print.n_copies",
                &[
                    ("pages", &doc.pages.len().to_string()),
                    ("copies", &doc.copies.to_string()),
                ],
            )
        } else {
            doc.pages.len().to_string()
        };
        let printer_words = match &form.printers {
            PrinterState::Asking => crate::i18n::t("print.device.asking"),
            PrinterState::Found(p) if p.names.is_empty() => crate::i18n::t("print.device.none"),
            PrinterState::Found(_) => String::new(),
            PrinterState::NoService(_) => crate::i18n::t("print.device.none"),
        };
        for (label, value) in [
            (crate::i18n::lit("Pages"), shown),
            (crate::i18n::t("print.device.printer"), printer_words),
        ] {
            // One row of the mock's `table.t`: the caption, the value and a hairline under it.
            ui.allocate_ui_with_layout(
                vec2(inner, ROW_HEIGHT),
                Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(10.0);
                    ui.allocate_ui_with_layout(
                        vec2(ROW_LABEL, ROW_HEIGHT),
                        Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_min_width(ROW_LABEL);
                            ui.label(para_text(&label, TEXT_BODY, t.text_2));
                        },
                    );
                    if value.is_empty()
                        && let PrinterState::Found(found) = &form.printers
                    {
                        draw_printer_choice(ui, found, &mut form.printer);
                    } else {
                        ui.label(para_text(&value, TEXT_BODY, t.text));
                    }
                },
            );
            let y = ui.cursor().min.y;
            let x0 = ui.min_rect().min.x;
            ui.painter()
                .hline(x0..=x0 + inner, y, Stroke::new(1.0, t.border));
        }
        ui.add_space(8.0);
        let note = match &form.printers {
            PrinterState::Found(p) if !p.names.is_empty() => crate::i18n::t("print.device.note"),
            PrinterState::NoService(why) => {
                crate::i18n::tf("print.device.note_no_service", &[("why", &why.words())])
            }
            PrinterState::Asking | PrinterState::Found(_) => {
                crate::i18n::t("print.device.note_none")
            }
        };
        para(ui, &note, TEXT_META, t.text_3);
        ui.add_space(10.0);
        // The mock's `.actions`: the buttons wrap when the card is too narrow for all three.
        ui.horizontal_wrapped(|ui| {
            if button(
                ui,
                &crate::i18n::lit("Update preview"),
                Some("Enter"),
                ButtonKind::Secondary,
            )
            .clicked()
            {
                action = PreviewAction::Update;
            }
            let can_print = form.printer.is_some();
            if ui
                .add_enabled_ui(can_print, |ui| {
                    button_icon(
                        ui,
                        Some(Icon::File),
                        &crate::i18n::t("print.device.print"),
                        Some("P"),
                        ButtonKind::Primary,
                    )
                })
                .inner
                .clicked()
            {
                action = PreviewAction::Print;
            }
            if button_icon(
                ui,
                Some(Icon::Upload),
                &crate::i18n::lit("Save as PDF"),
                Some("Ctrl+P"),
                ButtonKind::Secondary,
            )
            .on_hover_cursor(CursorIcon::PointingHand)
            .clicked()
            {
                action = PreviewAction::Save;
            }
            if button(
                ui,
                &crate::i18n::lit("Close"),
                Some("Esc"),
                ButtonKind::Secondary,
            )
            .clicked()
            {
                action = PreviewAction::Close;
            }
        });
    });
    action
}

/// The printer chooser: the queue names, the default marked (mock `printerCell`).
fn draw_printer_choice(ui: &mut Ui, found: &crate::printer::Printers, chosen: &mut Option<String>) {
    let label = |name: &str| {
        if found.default.as_deref() == Some(name) {
            crate::i18n::tf("print.device.default", &[("name", name)])
        } else {
            name.to_owned()
        }
    };
    let shown = chosen.as_deref().map_or_else(String::new, label);
    egui::ComboBox::from_id_salt("print-printer")
        .selected_text(shown)
        .width(150.0)
        .show_ui(ui, |ui| {
            for name in &found.names {
                if ui
                    .selectable_label(chosen.as_deref() == Some(name), label(name))
                    .clicked()
                {
                    *chosen = Some(name.clone());
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paper_is_named_by_the_size_the_engine_laid_out() {
        // provenance: derived. The print crate lays A4 (210 x 297 mm) out as 595 x 842 points
        // and A5 (148 x 210 mm) as 420 x 595: millimetres x 72 / 25.4, rounded to the nearest
        // point (210 -> 595.28, 297 -> 841.89, 148 -> 419.53, and 210 -> 595.28).
        assert_eq!(paper_label(595, 842), "A4, portrait");
        assert_eq!(paper_label(842, 595), "A4, landscape");
        assert_eq!(paper_label(420, 595), "A5, portrait");
        assert_eq!(paper_label(300, 400), "300 x 400 points, portrait");
    }
}
