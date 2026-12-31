//! The bill as the bill photo screen shows it (round s112): the photo, or the words of a PDF where
//! they stand on its pages, with a box over every value read.
//!
//! The file is opened by the reader's own `open_bill`, so what is shown is what was read: a photo
//! turned upright, a PDF page as its text layer has it. A picture the reader turned before it
//! read it is turned the same way here, so that the boxes lie on what they were read from
//! ([`Photo::with_draft`]). A page of words is drawn on plain paper
//! and the screen says that the PDF's lines and pictures are not shown.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use egui::{
    Align2, Color32, ColorImage, FontId, Rect, RichText, Stroke, StrokeKind, TextureHandle,
    TextureOptions, Ui, vec2,
};
use ledgerly_api::{
    BillFileError, BillPage, DraftField, MAX_FILE_BYTES, MAX_PDF_PAGES, NEEDS_REVIEW_PERMILLE,
    OcrLine, PageContent, PageTurn, SourceRef, Transcribed, VoucherDraft, needs_review, open_bill,
};
use ledgerly_core::CancelToken;

use crate::i18n::{lit, t, tf};
use crate::theme::{self, TEXT_META, ThemeKind};
use crate::ui::button::{ButtonKind, button};
use crate::ui::tokens;

/// The longest side of the picture kept for the screen, in pixels: every graphics card takes a
/// texture of this size, and a phone's photo is larger.
const SCREEN_SIDE: u32 = 2048;
/// How high a cut-out of a value is drawn where there is room, about twice the text beside it.
const CUT_HEIGHT: f32 = 30.0;
/// An A4 page in half points, the measure of a PDF's boxes: 595 by 842 points.
const A4: [u32; 2] = [1190, 1684];
/// The paper left past the last word of a page larger than A4.
const PAPER_MARGIN: u32 = 40;
/// The paper and the ink of a PDF's page, the same in the light and the dark theme as a photo is.
const PAPER: Color32 = Color32::from_rgb(250, 247, 240);
const INK: Color32 = Color32::from_rgb(28, 26, 24);

/// The bill opened on the worker, and the boxes of the values read from it.
#[derive(Debug, Clone)]
pub(crate) struct Photo {
    /// The file name, as the AI log keeps it.
    pub(crate) file: String,
    /// Its pages, in order: one for a photo.
    pages: Arc<Vec<Page>>,
    /// Each value read, with where it stands.
    boxes: Vec<PhotoBox>,
    /// The places of the values that wait for the person, cut out of the picture.
    pub(crate) cuts: Cuts,
}

/// Cut-outs of the bill's picture, each round one value.
#[derive(Debug, Clone, Default)]
pub(crate) struct Cuts(Arc<Vec<Cut>>);

/// One cut-out.
struct Cut {
    page: u32,
    bbox: [u32; 4],
    face: CutFace,
    /// Whether it was on the screen, in sight.
    seen: AtomicBool,
}

/// What a cut-out shows.
enum CutFace {
    /// A part of a picture, uploaded when it is first shown.
    Picture {
        image: ColorImage,
        texture: OnceLock<TextureHandle>,
    },
    /// The words of a PDF's page in and round the place, and the part of the page they stand in.
    Words { words: Vec<OcrLine>, part: [u32; 4] },
}

// egui's texture handle has no `Debug`.
impl std::fmt::Debug for Cut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cut")
            .field("page", &self.page)
            .field("bbox", &self.bbox)
            .finish_non_exhaustive()
    }
}

impl Cuts {
    /// Shows the place `source` names, enlarged to [`CUT_HEIGHT`] or as far as `width` allows.
    /// Nothing for a value that needs no look, or that has no place on the bill.
    #[expect(
        clippy::float_arithmetic,
        reason = "layout: a cut-out is scaled to the room beside its value"
    )]
    pub(crate) fn show(&self, ui: &mut Ui, source: &SourceRef, width: f32) {
        let Some((page, bbox)) = on_bill(source) else {
            return;
        };
        let Some(cut) = self.0.iter().find(|c| c.page == page && c.bbox == bbox) else {
            return;
        };
        let (w, h) = match &cut.face {
            CutFace::Picture { image, .. } => {
                let [w, h] = image.size.map(|n| points(u32::try_from(n).unwrap_or(1)));
                (w, h)
            }
            CutFace::Words { part, .. } => (points(part[2]), points(part[3])),
        };
        let scale = (CUT_HEIGHT / h.max(1.0)).min(width / w.max(1.0));
        let size = vec2(w * scale, h * scale);
        let rect = match &cut.face {
            CutFace::Picture { image, texture } => {
                let texture = texture.get_or_init(|| {
                    let name = format!("bill-cut-{page}-{bbox:?}");
                    let options = TextureOptions::LINEAR;
                    ui.ctx().load_texture(name, image.clone(), options)
                });
                let shown = egui::Image::new((texture.id(), size));
                ui.add(shown.alt_text(t("s112.photo.cut"))).rect
            }
            CutFace::Words { words, part } => {
                let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, 0.0, PAPER);
                // The page the part is of, laid so that the part falls in its rectangle.
                let corner = rect.min - vec2(points(part[0]), points(part[1])) * scale;
                draw_words(&painter, corner, words, scale);
                rect
            }
        };
        if ui.clip_rect().contains_rect(rect.shrink(1.0)) {
            cut.seen.store(true, Ordering::Relaxed);
        }
    }

    /// Whether every one of `sources` stands among a PDF's own words and was shown beside its
    /// value.
    pub(crate) fn all_words_seen(&self, sources: &[&SourceRef]) -> bool {
        sources.iter().all(|source| {
            self.words_at(source)
                .is_some_and(|cut| cut.seen.load(Ordering::Relaxed))
        })
    }

    /// Whether every one of `sources` stands among a PDF's own words.
    pub(crate) fn all_words(&self, sources: &[&SourceRef]) -> bool {
        !sources.is_empty() && sources.iter().all(|source| self.words_at(source).is_some())
    }

    fn words_at(&self, source: &SourceRef) -> Option<&Cut> {
        let (page, bbox) = on_bill(source)?;
        self.0
            .iter()
            .find(|c| c.page == page && c.bbox == bbox && matches!(c.face, CutFace::Words { .. }))
    }
}

/// Where a value stands on the bill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PhotoBox {
    /// The values read from it.
    fields: Vec<DraftField>,
    /// Their names.
    label: String,
    /// The page (1-based).
    page: u32,
    /// `[x, y, w, h]` in the page's own measure.
    bbox: [u32; 4],
}

/// One page of the bill.
#[derive(Debug, Clone)]
struct Page {
    /// Its width and height in the measure of its boxes.
    size: [u32; 2],
    /// What it shows.
    face: Face,
}

/// What a page shows.
#[derive(Debug, Clone)]
enum Face {
    /// A photo or a scanned page: a copy no larger than [`SCREEN_SIDE`], and the picture as the
    /// file holds it, as a PNG. The copy and the cut-outs are that picture turned by `turn`.
    Picture {
        copy: ColorImage,
        png: Vec<u8>,
        turn: PageTurn,
    },
    /// The words of a PDF.
    Words(Vec<OcrLine>),
}

impl Photo {
    /// Opens the bill `bytes` of the file named `file`. `Err(None)` when the person cancelled,
    /// else why it does not open.
    pub(crate) fn open(
        file: String,
        bytes: &[u8],
        cancel: &CancelToken,
    ) -> Result<Self, Option<String>> {
        let pages = open_bill(bytes, cancel).map_err(|e| refusal(&e))?;
        let pages: Result<Vec<Page>, String> = pages.into_iter().map(page).collect();
        Ok(Self {
            file,
            pages: Arc::new(pages?),
            boxes: Vec::new(),
            cuts: Cuts::default(),
        })
    }

    /// The bill with the places of what `draft` read from it, its pictures turned by `turns` as
    /// the reader turned them. Each value that waits for the person is cut out of the picture at
    /// its full size.
    pub(crate) fn with_draft(
        mut self,
        draft: &VoucherDraft,
        turns: &BTreeMap<u32, PageTurn>,
    ) -> Self {
        // A picture that can not be turned gets no boxes: they would lie on other things.
        let lost = turn_pages(Arc::make_mut(&mut self.pages).as_mut_slice(), turns);
        let mut cuts: Vec<Cut> = Vec::new();
        for (page, number) in self.pages.iter().zip(1_u32..) {
            let mut places: Vec<[u32; 4]> = Vec::new();
            for (on, bbox) in waiting(draft).into_iter().filter_map(on_bill) {
                if on == number && !lost.contains(&on) && !places.contains(&bbox) {
                    places.push(bbox);
                }
            }
            if places.is_empty() {
                continue;
            }
            let faces: Vec<([u32; 4], CutFace)> = match &page.face {
                Face::Words(words) => places
                    .into_iter()
                    .map(|bbox| (bbox, words_round(words, bbox)))
                    .collect(),
                // It opened a moment ago; without it the boxes on the page still show the places.
                Face::Picture { png, turn, .. } => turned(png, *turn).map_or_default(|picture| {
                    let cut = |bbox| CutFace::Picture {
                        image: cut_out(&picture, bbox),
                        texture: OnceLock::new(),
                    };
                    places.into_iter().map(|bbox| (bbox, cut(bbox))).collect()
                }),
            };
            cuts.extend(faces.into_iter().map(|(bbox, face)| Cut {
                page: number,
                bbox,
                face,
                seen: AtomicBool::new(false),
            }));
        }
        let mut boxes = boxes_of(draft);
        boxes.retain(|b| !lost.contains(&b.page));
        Self {
            boxes,
            cuts: Cuts(Arc::new(cuts)),
            ..self
        }
    }

    /// The pages that are pictures (1-based): what only an OCR reader reads.
    pub(crate) fn pictures(&self) -> Vec<u32> {
        let picture = |p: &Page| matches!(p.face, Face::Picture { .. });
        let pages = self.pages.iter().zip(1_u32..);
        pages.filter(|(p, _)| picture(p)).map(|(_, n)| n).collect()
    }

    /// How many pages the bill has.
    pub(crate) fn page_count(&self) -> usize {
        self.pages.len()
    }

    /// The file's name and the pages it has.
    pub(crate) fn title(&self) -> String {
        match self.pages.len() {
            0 | 1 => format!("{}, {}", self.file, lit("page 1")),
            n => tf(
                "s112.photo.title",
                &[("file", &self.file), ("pages", &n.to_string())],
            ),
        }
    }
}

/// A page of the file made ready for the screen.
fn page(page: BillPage) -> Result<Page, String> {
    match page.content {
        PageContent::Text(words) => {
            let far = |at: usize, len: usize, least: u32| {
                let ends = words
                    .iter()
                    .filter_map(|w| w.bbox.get(at)?.checked_add(*w.bbox.get(len)?))
                    .filter(|end| *end > least)
                    .map(|end| end.saturating_add(PAPER_MARGIN));
                ends.max().unwrap_or(least)
            };
            Ok(Page {
                size: [far(0, 2, A4[0]), far(1, 3, A4[1])],
                face: Face::Words(words),
            })
        }
        PageContent::Picture { png } => {
            let decoded = turned(&png, PageTurn::Unturned)
                .map_err(|e| tf("s112.file.damaged", &[("reason", &e.to_string())]))?;
            Ok(Page {
                size: [decoded.width(), decoded.height()],
                face: Face::Picture {
                    copy: screen_copy(&decoded),
                    png,
                    turn: PageTurn::Unturned,
                },
            })
        }
    }
}

/// The page's picture, `png` turned by `turn`.
fn turned(png: &[u8], turn: PageTurn) -> Result<image::DynamicImage, image::ImageError> {
    image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .map(|picture| turn.apply(picture))
}

/// Turns the pictures of the pages named by `turns`, and names those that could not be.
fn turn_pages(pages: &mut [Page], turns: &BTreeMap<u32, PageTurn>) -> Vec<u32> {
    let mut lost = Vec::new();
    for (page, number) in pages.iter_mut().zip(1_u32..) {
        let Some(&to) = turns.get(&number) else {
            continue;
        };
        match &mut page.face {
            Face::Picture { copy, png, turn } => match turned(png, to) {
                Ok(picture) => {
                    page.size = [picture.width(), picture.height()];
                    *copy = screen_copy(&picture);
                    *turn = to;
                }
                Err(_) => lost.push(number),
            },
            // A PDF's own words are never turned by the reader.
            Face::Words(_) => lost.push(number),
        }
    }
    lost
}

/// The picture as the screen keeps it, no larger than [`SCREEN_SIDE`].
fn screen_copy(picture: &image::DynamicImage) -> ColorImage {
    if picture.width() > SCREEN_SIDE || picture.height() > SCREEN_SIDE {
        color_image(&picture.thumbnail(SCREEN_SIDE, SCREEN_SIDE))
    } else {
        color_image(picture)
    }
}

fn color_image(picture: &image::DynamicImage) -> ColorImage {
    let rgba = picture.to_rgba8();
    let count = |n: u32| usize::try_from(n).unwrap_or(0);
    let sides = [count(rgba.width()), count(rgba.height())];
    ColorImage::from_rgba_unmultiplied(sides, rgba.as_raw())
}

/// The place with a little of what is round it, so that a digit the reader missed at either end is
/// seen.
fn round_about([x, y, w, h]: [u32; 4]) -> [u32; 4] {
    let (side, above) = (h.max(4), (h / 3).max(2));
    let (left, top) = (x.saturating_sub(side), y.saturating_sub(above));
    let right = x.saturating_add(w).saturating_add(side);
    let foot = y.saturating_add(h).saturating_add(above);
    [
        left,
        top,
        right.saturating_sub(left),
        foot.saturating_sub(top),
    ]
}

/// The words of a PDF's page that stand in the place `bbox`. Its characters are the ones the bill
/// has, so a word beside them, such as the next column's rate, would only mislead.
fn words_round(words: &[OcrLine], bbox: [u32; 4]) -> CutFace {
    let meets = |at: u32, long: u32, from: u32, len: u32| {
        at < from.saturating_add(len) && from < at.saturating_add(long)
    };
    let inside = |w: &&OcrLine| {
        meets(w.bbox[0], w.bbox[2], bbox[0], bbox[2])
            && meets(w.bbox[1], w.bbox[3], bbox[1], bbox[3])
    };
    CutFace::Words {
        words: words.iter().filter(inside).cloned().collect(),
        part: round_about(bbox),
    }
}

/// The place `bbox` of the picture and what is round it.
fn cut_out(picture: &image::DynamicImage, bbox: [u32; 4]) -> ColorImage {
    let [left, top, wide, high] = round_about(bbox);
    screen_copy(&picture.crop_imm(left, top, wide, high))
}

/// Where each value stands that the person is asked to confirm.
fn waiting(draft: &VoucherDraft) -> Vec<&SourceRef> {
    let fields = needs_review(draft);
    let mut out: Vec<&SourceRef> = fields
        .into_iter()
        .flat_map(|field| places_of(draft, field))
        .collect();
    // A printed place is confirmed however surely it was read.
    out.extend(draft.place_of_supply.as_ref().map(|p| &p.source));
    out
}

/// Where the parts of `field` that wait for the person stand: one place, or one for each cell of an
/// item row.
pub(crate) fn places_of(draft: &VoucherDraft, field: DraftField) -> Vec<&SourceRef> {
    fn add<'a, T>(out: &mut Vec<&'a SourceRef>, read: Option<&'a Transcribed<T>>) {
        out.extend(
            read.filter(|r| r.confidence_permille == NEEDS_REVIEW_PERMILLE)
                .map(|r| &r.source),
        );
    }
    let mut out = Vec::new();
    let line = |n: usize| draft.lines.get(n);
    match field {
        DraftField::PartyName => add(&mut out, draft.party_name.as_ref()),
        DraftField::SupplierGstin => add(&mut out, draft.supplier_gstin.as_ref()),
        DraftField::InvoiceNumber => add(&mut out, draft.invoice_number.as_ref()),
        DraftField::Date => add(&mut out, draft.date.as_ref()),
        DraftField::PlaceOfSupply => add(&mut out, draft.place_of_supply.as_ref()),
        DraftField::LineLedger(n) => add(&mut out, line(n).map(|l| &l.ledger_name)),
        DraftField::LineAmount(n) => add(&mut out, line(n).map(|l| &l.amount)),
        DraftField::DocumentTotal => add(&mut out, draft.document_total.as_ref()),
        DraftField::DocumentTax => add(&mut out, draft.document_tax.as_ref()),
        DraftField::RoundOff => add(&mut out, draft.round_off.as_ref()),
        DraftField::Item(n) => {
            if let Some(row) = draft.items.get(n) {
                add(&mut out, Some(&row.name));
                add(&mut out, row.hsn.as_ref());
                add(&mut out, row.qty.as_ref());
                add(&mut out, row.unit.as_ref());
                add(&mut out, row.rate.as_ref());
                add(&mut out, row.discount.as_ref());
                add(&mut out, row.gst_rate.as_ref());
                add(&mut out, row.amount.as_ref());
            }
        }
    }
    out
}

/// Why the file does not open, in words; `None` when the person cancelled.
fn refusal(e: &BillFileError) -> Option<String> {
    Some(match e {
        BillFileError::Cancelled => return None,
        BillFileError::NotABill => t("s112.file.not_a_bill"),
        BillFileError::TooLarge => {
            let mb = (MAX_FILE_BYTES / 1024 / 1024).to_string();
            tf("s112.file.too_large", &[("mb", &mb)])
        }
        BillFileError::PictureTooLarge { width, height } => tf(
            "s112.file.many_pixels",
            &[
                ("width", &width.to_string()),
                ("height", &height.to_string()),
            ],
        ),
        BillFileError::DamagedPicture { reason } => tf("s112.file.damaged", &[("reason", reason)]),
        BillFileError::PdfPassword => t("s112.file.password"),
        BillFileError::DamagedPdf { reason } => tf("s112.file.damaged_pdf", &[("reason", reason)]),
        BillFileError::TooManyPages { pages } => tf(
            "s112.file.many_pages",
            &[
                ("pages", &pages.to_string()),
                ("most", &MAX_PDF_PAGES.to_string()),
            ],
        ),
        BillFileError::TooComplex { what } => tf("s112.file.complex", &[("what", what)]),
        BillFileError::UnreadablePage { page, reason } => tf(
            "s112.file.page",
            &[("page", &page.to_string()), ("reason", reason)],
        ),
    })
}

/// The bill on the screen: the page it is turned to and that page's picture.
#[derive(Default)]
pub(crate) struct PhotoView {
    /// The page shown, from 0.
    page: usize,
    /// The value whose box the page was last turned to.
    turned_to: Option<DraftField>,
    /// The picture of a page, once uploaded.
    texture: Option<(usize, TextureHandle)>,
}

// egui's texture handle has no `Debug`.
impl std::fmt::Debug for PhotoView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PhotoView")
            .field("page", &self.page)
            .field("turned_to", &self.turned_to)
            .finish_non_exhaustive()
    }
}

impl PhotoView {
    /// Draws `photo`, `width` points wide, with its boxes; `hot` is the value being confirmed, and
    /// its page is turned to. The boxes' names are drawn when `named`.
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        photo: &Photo,
        width: f32,
        hot: Option<DraftField>,
        named: bool,
    ) {
        if hot != self.turned_to {
            self.turned_to = hot;
            let place = photo
                .boxes
                .iter()
                .find(|b| hot.is_some_and(|f| b.fields.contains(&f)));
            if let Some(at) = place.and_then(|b| usize::try_from(b.page).ok()) {
                self.page = at.saturating_sub(1);
            }
        }
        let count = photo.pages.len();
        self.page = self.page.min(count.saturating_sub(1));
        if count > 1 {
            self.turn(ui, count);
        }
        let Some(page) = photo.pages.get(self.page) else {
            return;
        };
        let [w, h] = page.size;
        if w == 0 || h == 0 {
            return;
        }
        let scale = width / points(w);
        let size = vec2(width, points(h) * scale);
        let rect = match &page.face {
            Face::Picture { copy, .. } => {
                let texture = self.texture(ui, &photo.file, copy);
                ui.add(egui::Image::new((texture.id(), size))).rect
            }
            Face::Words(words) => {
                let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, 0.0, PAPER);
                draw_words(&painter, rect.min, words, scale);
                rect
            }
        };
        let number = u32::try_from(self.page.saturating_add(1)).unwrap_or(u32::MAX);
        for place in photo.boxes.iter().filter(|b| b.page == number) {
            let hot = hot.is_some_and(|f| place.fields.contains(&f));
            // The words of a PDF stand close: there only the value being confirmed is named.
            let named = named && (hot || matches!(page.face, Face::Picture { .. }));
            draw_box(ui, rect, place, scale, (hot, named));
        }
        if matches!(page.face, Face::Words(_)) {
            ui.add_space(6.0);
            let faint = tokens(ui).text_3;
            let line = RichText::new(t("s112.photo.words")).size(TEXT_META);
            ui.add(egui::Label::new(line.color(faint)).wrap());
        }
    }

    /// The buttons that turn the page.
    fn turn(&mut self, ui: &mut Ui, count: usize) {
        ui.horizontal_wrapped(|ui| {
            let number = self.page.saturating_add(1).to_string();
            let of = count.to_string();
            ui.label(tf("s112.photo.page", &[("page", &number), ("pages", &of)]));
            let last = count.saturating_sub(1);
            for (key, open, to) in [
                (
                    "s112.photo.back",
                    self.page > 0,
                    self.page.saturating_sub(1),
                ),
                (
                    "s112.photo.next",
                    self.page < last,
                    self.page.saturating_add(1),
                ),
            ] {
                ui.add_enabled_ui(open, |ui| {
                    if button(ui, &t(key), None, ButtonKind::Secondary).clicked() {
                        self.page = to;
                    }
                });
            }
        });
        ui.add_space(6.0);
    }

    /// The picture of the page shown, uploaded once.
    fn texture(&mut self, ui: &Ui, file: &str, image: &ColorImage) -> TextureHandle {
        if let Some((page, texture)) = &self.texture
            && *page == self.page
        {
            return texture.clone();
        }
        let name = format!("bill-{file}-{}", self.page);
        let texture = ui
            .ctx()
            .load_texture(name, image.clone(), TextureOptions::LINEAR);
        self.texture = Some((self.page, texture.clone()));
        texture
    }
}

/// The words of a PDF's page where they stand, each no wider than its own box.
#[expect(
    clippy::float_arithmetic,
    reason = "layout: a word is drawn at the size its box has on the screen"
)]
fn draw_words(painter: &egui::Painter, corner: egui::Pos2, words: &[OcrLine], scale: f32) {
    for word in words {
        let rect = on_page(corner, word.bbox, scale);
        let font = |size: f32| FontId::proportional(size.max(1.0));
        let galley = painter.layout_no_wrap(word.text.clone(), font(rect.height()), INK);
        let wide = galley.size().x;
        let galley = if wide > rect.width() && wide > 0.0 {
            let fits = rect.height() * rect.width() / wide;
            painter.layout_no_wrap(word.text.clone(), font(fits), INK)
        } else {
            galley
        };
        let at = Align2::LEFT_CENTER.anchor_size(rect.left_center(), galley.size());
        painter.galley(at.min, galley, INK);
    }
}

/// The box round a value, and its name beside it when there is room for names. The box of the
/// value being confirmed stands out.
fn draw_box(ui: &Ui, page: Rect, place: &PhotoBox, scale: f32, (hot, named): (bool, bool)) {
    // The bill is light paper in every theme, so what is drawn on it has the light theme's ink.
    let t = theme::tokens(ThemeKind::Light);
    let painter = ui.painter_at(page.expand(4.0));
    let rect = on_page(page.min, place.bbox, scale).expand(3.0);
    painter.rect(
        rect,
        2.0,
        t.ai_soft.gamma_multiply(if hot { 0.3 } else { 0.12 }),
        Stroke::new(if hot { 3.0 } else { 1.5 }, t.ai),
        StrokeKind::Outside,
    );
    if named {
        let name =
            painter.layout_no_wrap(place.label.clone(), FontId::proportional(10.0), t.ai_ink);
        // Beside the box where the page has room, else before it.
        let after = rect.right_center() + vec2(4.0, 0.0);
        let at = if after.x + name.size().x <= page.right() {
            Align2::LEFT_CENTER.anchor_size(after, name.size())
        } else {
            Align2::RIGHT_CENTER.anchor_size(rect.left_center() - vec2(4.0, 0.0), name.size())
        };
        painter.galley(at.min, name, t.ai_ink);
    }
}

/// A box of the page as it stands on the screen.
fn on_page(corner: egui::Pos2, [x, y, w, h]: [u32; 4], scale: f32) -> Rect {
    Rect::from_min_size(
        corner + vec2(points(x), points(y)) * scale,
        vec2(points(w), points(h)) * scale,
    )
}

/// A box's measure as points, for scaling the page.
#[expect(
    clippy::cast_precision_loss,
    reason = "a page's sides are far below 2^24, where f32 is exact"
)]
fn points(n: u32) -> f32 {
    n as f32
}

/// The box of every value the draft read from the bill. Values read from one place share a box,
/// which has both names. A bill read by a cloud provider comes with no boxes.
fn boxes_of(draft: &VoucherDraft) -> Vec<PhotoBox> {
    let mut boxes = Boxes(Vec::new());
    if let Some(p) = &draft.party_name {
        boxes.add(DraftField::PartyName, lit("Supplier"), &p.source);
    }
    if let Some(p) = &draft.supplier_gstin {
        boxes.add(DraftField::SupplierGstin, "GSTIN".to_owned(), &p.source);
    }
    if let Some(p) = &draft.invoice_number {
        boxes.add(DraftField::InvoiceNumber, lit("Bill no."), &p.source);
    }
    if let Some(p) = &draft.date {
        boxes.add(DraftField::Date, lit("Date"), &p.source);
    }
    if let Some(p) = &draft.place_of_supply {
        boxes.add(DraftField::PlaceOfSupply, t("s112.place"), &p.source);
    }
    for (n, row) in draft.items.iter().enumerate() {
        let number = n.saturating_add(1).to_string();
        let label = tf("s112.row_box", &[("row", &number)]);
        let amount = row.amount.as_ref().map(|a| &a.source);
        boxes.put(
            DraftField::Item(n),
            label,
            whole_row(&row.name.source, amount),
        );
    }
    if let Some(p) = &draft.document_total {
        boxes.add(DraftField::DocumentTotal, lit("Total"), &p.source);
    }
    if let Some(p) = &draft.document_tax {
        boxes.add(DraftField::DocumentTax, t("s112.fig.tax"), &p.source);
    }
    if let Some(p) = &draft.round_off {
        boxes.add(DraftField::RoundOff, t("s112.fig.round_off"), &p.source);
    }
    for (n, line) in draft.lines.iter().enumerate() {
        let label = line.ledger_name.value.clone();
        boxes.add(DraftField::LineAmount(n), label, &line.amount.source);
    }
    boxes.0
}

/// The boxes found so far.
struct Boxes(Vec<PhotoBox>);

impl Boxes {
    fn add(&mut self, field: DraftField, label: String, source: &SourceRef) {
        self.put(field, label, on_bill(source));
    }

    fn put(&mut self, field: DraftField, label: String, place: Option<(u32, [u32; 4])>) {
        let Some((page, bbox)) = place else { return };
        let same = |b: &&mut PhotoBox| b.page == page && b.bbox == bbox;
        if let Some(held) = self.0.iter_mut().find(same) {
            held.fields.push(field);
            // The supplier's own line repeats the total.
            if !held.label.contains(&label) && !matches!(field, DraftField::LineAmount(_)) {
                held.label = format!("{}, {label}", held.label);
            }
        } else {
            self.0.push(PhotoBox {
                fields: vec![field],
                label,
                page,
                bbox,
            });
        }
    }
}

/// The page and the box a value was read from, when it was read from a place on the bill.
fn on_bill(source: &SourceRef) -> Option<(u32, [u32; 4])> {
    match source {
        SourceRef::Document { page, bbox, .. } => {
            Some((*page, *bbox)).filter(|(_, [_, _, w, h])| *w > 0 && *h > 0)
        }
        SourceRef::Typed { .. } | SourceRef::StatementLine { .. } | SourceRef::Edited => None,
    }
}

/// One box round an item row, from its name to its amount.
fn whole_row(name: &SourceRef, amount: Option<&SourceRef>) -> Option<(u32, [u32; 4])> {
    let (page, [x, y, w, h]) = on_bill(name)?;
    let Some((_, [ax, ay, aw, ah])) = amount.and_then(on_bill).filter(|(on, _)| *on == page) else {
        return Some((page, [x, y, w, h]));
    };
    let (left, top) = (x.min(ax), y.min(ay));
    let right = x.saturating_add(w).max(ax.saturating_add(aw));
    let foot = y.saturating_add(h).max(ay.saturating_add(ah));
    let size = [right.saturating_sub(left), foot.saturating_sub(top)];
    Some((page, [left, top, size[0], size[1]]))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::panic, reason = "test code: rule B2")]

    use super::*;

    /// A picture wider than the copy the screen keeps: the cut-out is taken from the picture. By
    /// hand: the box is 60 by 24 at 5000, 100; with 24 more on each side and 8 above and below the
    /// cut-out is 108 by 40, and its middle is the ink.
    #[test]
    fn a_value_is_cut_out_of_the_full_picture_with_its_surroundings() {
        let mut picture = image::RgbImage::from_pixel(6000, 200, image::Rgb([250, 247, 240]));
        for (x, y) in (5000..5060).flat_map(|x| (100..124).map(move |y| (x, y))) {
            picture.put_pixel(x, y, image::Rgb([10, 20, 30]));
        }
        let cut = cut_out(&picture.into(), [5000, 100, 60, 24]);
        assert_eq!(cut.size, [108, 40]);
        assert_eq!(
            cut.pixels.get(20 * 108 + 54),
            Some(&Color32::from_rgb(10, 20, 30))
        );
        assert_eq!(cut.pixels.first(), Some(&Color32::from_rgb(250, 247, 240)));
    }

    /// The rate stands 5 before the unit, inside the margin of its cut-out, and is not shown.
    #[test]
    fn a_word_beside_a_pdfs_value_is_not_shown_with_it() {
        let word = |text: &str, bbox| OcrLine {
            tilt_permille: None,
            page: 1,
            text: text.to_owned(),
            bbox,
            confidence_permille: 0,
        };
        let page = [
            word("40.00", [20, 200, 35, 20]),
            word("Nos", [60, 200, 30, 20]),
        ];
        let CutFace::Words { words, .. } = words_round(&page, [60, 200, 30, 20]) else {
            panic!("a cut-out of words")
        };
        let words: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(words, ["Nos"]);
    }

    /// A PDF's value counts as seen only once its cut-out was wholly in sight: scrolled out of the
    /// window, it does not.
    #[test]
    fn a_value_of_a_pdf_is_seen_only_in_sight() {
        let bbox = [100, 200, 80, 20];
        let word = OcrLine {
            tilt_permille: None,
            page: 1,
            text: "4,100.00".to_owned(),
            bbox,
            confidence_permille: 0,
        };
        let far = OcrLine {
            bbox: [600, 900, 80, 20],
            ..word.clone()
        };
        let face = words_round(&[word, far], bbox);
        assert!(matches!(&face, CutFace::Words { words, .. } if words.len() == 1));
        let cuts = Cuts(Arc::new(vec![Cut {
            page: 1,
            bbox,
            face,
            seen: AtomicBool::new(false),
        }]));
        let source = SourceRef::Document {
            doc_hash: "ab".to_owned(),
            page: 1,
            bbox,
        };
        assert!(cuts.all_words(&[&source]));
        let ctx = egui::Context::default();
        for in_sight in [false, true] {
            let window = Rect::from_min_size(egui::Pos2::ZERO, vec2(400.0, 400.0));
            let input = egui::RawInput {
                screen_rect: Some(window),
                ..egui::RawInput::default()
            };
            let out = ctx.run_ui(input, |ui| {
                if !in_sight {
                    let above = ui.max_rect().translate(vec2(0.0, -5000.0));
                    ui.set_clip_rect(above);
                }
                cuts.show(ui, &source, 200.0);
            });
            out.drop_without_applying_deltas();
            assert_eq!(cuts.all_words_seen(&[&source]), in_sight);
        }
    }

    #[test]
    fn a_box_at_the_edge_of_the_picture_is_cut_where_the_picture_ends() {
        let picture = image::RgbImage::new(100, 50);
        assert_eq!(cut_out(&picture.into(), [90, 40, 30, 12]).size, [22, 14]);
    }

    #[test]
    fn a_turned_picture_is_shown_and_cut_as_the_reader_read_it() {
        // 40 wide and 80 high, its left upper corner black: a quarter clockwise makes it 80 wide
        // and 40 high with the black corner at the right upper.
        let picture = image::GrayImage::from_fn(40, 80, |x, y| {
            image::Luma([if x < 10 && y < 10 { 0 } else { 255 }])
        });
        let mut png = std::io::Cursor::new(Vec::new());
        picture
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap_or_else(|e| panic!("{e}"));
        let photo = Photo::open("side.png".to_owned(), png.get_ref(), &CancelToken::new())
            .unwrap_or_else(|e| panic!("{e:?}"));
        let mut pages = photo.pages.to_vec();
        let turns = BTreeMap::from([(1, PageTurn::Right)]);
        assert_eq!(turn_pages(&mut pages, &turns), Vec::<u32>::new());
        // Turned from the file's picture each time, so twice is as once.
        assert_eq!(turn_pages(&mut pages, &turns), Vec::<u32>::new());
        let Some(Page {
            size,
            face: Face::Picture { copy, png, turn },
        }) = pages.first()
        else {
            panic!("a picture");
        };
        assert_eq!(*size, [80, 40]);
        assert_eq!(copy.size, [80, 40]);
        assert_eq!(copy[(79, 0)], Color32::BLACK);
        assert_eq!(copy[(0, 0)], Color32::WHITE);
        let shown = turned(png, *turn).unwrap_or_else(|e| panic!("{e}"));
        // A value's box in the turned picture, over the black corner: its cut-out holds it. With
        // a margin of 8 to the side and 2 above, the cut starts at (62, 0).
        let cut = cut_out(&shown, [70, 0, 10, 8]);
        assert_eq!(cut[(cut.size[0] - 1, 0)], Color32::BLACK);
        assert_eq!(cut[(0, 0)], Color32::WHITE);
    }
}
