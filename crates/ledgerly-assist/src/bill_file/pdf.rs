//! Walking a PDF's pages: where each character is drawn, whether it can be seen, and the
//! pictures.
//!
//! Only what the drawing instructions say is followed (ISO 32000-1, chapters 8 and 9). Text cut
//! off by a clipping path is not told from text that shows, and form fields and notes laid over
//! the page are not read.

use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Instant;

use ledgerly_core::CancelToken;
use lopdf::content::{Content, Operation};
use lopdf::xref::XrefRecovery;
use lopdf::{Dictionary, Document, Error, LoadOptions, Object, ObjectId, Stream};

use super::font::{Font, entry};
use super::matrix::{Matrix, ONE, number, times};
use super::picture::upright;
use super::text::{Run, Shown, into_runs};
use super::{BillFileError, BillPage, MAX_PDF_PAGES, PageContent};

/// The most one object or index stream may unpack to while the file is opened.
const MAX_OBJECT_STREAM: usize = 8 * 1024 * 1024;
/// The most object streams: a bill has a handful.
const MAX_OBJECT_STREAMS: usize = 256;
const MAX_OBJECTS: usize = 200_000;
/// The most drawing instructions unpacked for one page, and for the file.
const MAX_PAGE_CONTENT: usize = 8 * 1024 * 1024;
const MAX_CONTENT: usize = 32 * 1024 * 1024;
const MAX_OPERATIONS: usize = 2_000_000;
const MAX_CHARACTERS: usize = 200_000;
const MAX_FONTS: usize = 400;
const MAX_PICTURES: usize = 1_000;
/// The deepest nesting of saved states and of forms within forms.
const MAX_SAVED: usize = 256;
const MAX_FORMS: usize = 12;
/// Units to a point: boxes are in half points.
const SCALE: i64 = 2 * ONE;
/// A page with a picture over half of it and fewer words than this is a scan with a stamp.
const FEW_WORDS: usize = 20;

fn too_complex(what: &str) -> BillFileError {
    BillFileError::TooComplex {
        what: what.to_owned(),
    }
}

fn damaged(reason: impl Into<String>) -> BillFileError {
    BillFileError::DamagedPdf {
        reason: reason.into(),
    }
}

/// What the crate says of a file, with `too_much` for one that unpacks past its limit.
fn refused(e: &Error, too_much: &str) -> BillFileError {
    let over = matches!(
        e,
        Error::Decompress(lopdf::DecompressError::MemoryLimitExceeded { .. })
    );
    if over {
        too_complex(too_much)
    } else {
        damaged(e.to_string())
    }
}

/// How often the name `ObjStm` stands in the file, written plainly or with `#` codes.
fn object_streams(bytes: &[u8]) -> usize {
    let mut count = 0;
    for (at, _) in bytes.iter().enumerate().filter(|(_, b)| **b == b'/') {
        let rest = bytes.get(at + 1..).unwrap_or_default();
        let mut rest = rest.iter().copied();
        let matches = b"ObjStm".iter().all(|wanted| {
            let Some(got) = rest.next() else {
                return false;
            };
            if got != b'#' {
                return got == *wanted;
            }
            let mut digit = || rest.next().and_then(|d| char::from(d).to_digit(16));
            match (digit(), digit()) {
                (Some(h), Some(l)) => h * 16 + l == u32::from(*wanted),
                _ => false,
            }
        });
        count += usize::from(matches);
    }
    count
}

fn load(bytes: &[u8]) -> Result<Document, BillFileError> {
    if object_streams(bytes) > MAX_OBJECT_STREAMS {
        return Err(too_complex("it has too many packed objects"));
    }
    let options = LoadOptions::with_max_decompressed_size(MAX_OBJECT_STREAM);
    let doc = Document::load_mem_with_options(bytes, options).map_err(|e| {
        if matches!(e, Error::InvalidPassword | Error::Decryption(_)) {
            BillFileError::PdfPassword
        } else {
            refused(&e, "a part of it unpacks to too much")
        }
    })?;
    if doc.trailer.has(b"Encrypt") && !doc.was_encrypted() {
        return Err(BillFileError::PdfPassword);
    }
    if doc.xref_recovery == Some(XrefRecovery::Reconstructed) {
        // A rebuilt index can bring back an earlier version of the bill.
        return Err(damaged("the list of its parts does not read"));
    }
    if doc.objects.len() > MAX_OBJECTS {
        return Err(too_complex("it has too many parts"));
    }
    Ok(doc)
}

/// Reads every page. `ends` is when to give up.
pub(super) fn read(
    bytes: &[u8],
    cancel: &CancelToken,
    ends: Option<Instant>,
) -> Result<Vec<BillPage>, BillFileError> {
    let doc = load(bytes)?;
    let mut ids: Vec<ObjectId> = doc.page_iter().take(MAX_PDF_PAGES + 1).collect();
    if ids.is_empty() {
        return Err(damaged("it has no page"));
    }
    if ids.len() > MAX_PDF_PAGES {
        ids = doc.page_iter().take(MAX_OBJECTS).collect();
        return Err(BillFileError::TooManyPages { pages: ids.len() });
    }
    let mut spent = Spent {
        cancel,
        ends,
        content: 0,
        operations: 0,
        characters: 0,
        fonts: 0,
    };
    let mut pages = Vec::new();
    for (n, id) in ids.into_iter().enumerate() {
        let number = u32::try_from(n + 1).unwrap_or(u32::MAX);
        let page = doc
            .get_dictionary(id)
            .map_err(|e| damaged(format!("page {number}: {e}")))?;
        let content = read_page(&doc, page, number, &mut spent)?;
        pages.push(BillPage { number, content });
    }
    Ok(pages)
}

/// What reading the file has cost so far.
struct Spent<'a> {
    cancel: &'a CancelToken,
    ends: Option<Instant>,
    content: usize,
    operations: usize,
    characters: usize,
    fonts: usize,
}

impl Spent<'_> {
    fn operation(&mut self) -> Result<(), BillFileError> {
        self.operations += 1;
        if self.operations > MAX_OPERATIONS {
            return Err(too_complex("it draws too much"));
        }
        if self.operations.is_multiple_of(512) {
            if self.cancel.is_cancelled() {
                return Err(BillFileError::Cancelled);
            }
            if self.ends.is_some_and(|e| Instant::now() > e) {
                return Err(too_complex("it takes too long to read"));
            }
        }
        Ok(())
    }

    /// The instructions of a stream, unpacked within what is left.
    fn unpack(&mut self, stream: &Stream) -> Result<Vec<u8>, BillFileError> {
        let left = MAX_CONTENT
            .saturating_sub(self.content)
            .min(MAX_PAGE_CONTENT);
        let bytes = if stream.dict.has(b"Filter") {
            stream
                .decompressed_content_with_limit(left)
                .map_err(|e| refused(&e, "a page unpacks to too much"))?
        } else {
            stream.content.clone()
        };
        self.content = self.content.saturating_add(bytes.len());
        if bytes.len() > left {
            return Err(too_complex("a page unpacks to too much"));
        }
        Ok(bytes)
    }
}

/// A page entry, looked for up the page tree when the page has none (ISO 32000-1, 7.7.3.4).
fn inherited<'a>(doc: &'a Document, page: &'a Dictionary, key: &[u8]) -> Option<&'a Object> {
    let mut at = page;
    for _ in 0..32 {
        if let Some(found) = entry(doc, at, key) {
            return Some(found);
        }
        at = entry(doc, at, b"Parent")?.as_dict().ok()?;
    }
    None
}

/// The page's size in points and the transformation from its space to boxes: turned as shown,
/// from the top left corner, y down.
fn page_space(doc: &Document, page: &Dictionary) -> Option<(i64, i64, Matrix)> {
    let area = inherited(doc, page, b"CropBox").or_else(|| inherited(doc, page, b"MediaBox"))?;
    let sides: Vec<i64> = area
        .as_array()
        .ok()?
        .iter()
        .filter_map(|o| doc.dereference(o).ok().and_then(|(_, o)| number(o)))
        .collect();
    let [ax, ay, bx, by] = sides.as_slice() else {
        return None;
    };
    let (x0, y0) = (*ax.min(bx), *ay.min(by));
    let (w, h) = ((ax - bx).abs(), (ay - by).abs());
    if w == 0 || h == 0 {
        return None;
    }
    let turn = inherited(doc, page, b"Rotate")
        .and_then(|o| o.as_i64().ok())
        .unwrap_or(0)
        .rem_euclid(360);
    let of = |a: i64, b: i64, c: i64, d: i64, e: i64, f: i64| Matrix { a, b, c, d, e, f };
    let (turned, w, h) = match turn {
        0 => (Matrix::IDENTITY, w, h),
        90 => (of(0, -ONE, ONE, 0, 0, w), h, w),
        180 => (of(-ONE, 0, 0, -ONE, w, h), w, h),
        270 => (of(0, ONE, -ONE, 0, h, 0), h, w),
        _ => return None,
    };
    let down = of(SCALE, 0, 0, -SCALE, 0, times(h, SCALE));
    let matrix = Matrix::moved(-x0, -y0).then(turned).then(down);
    Some((times(w, SCALE), times(h, SCALE), matrix))
}

fn read_page(
    doc: &Document,
    page: &Dictionary,
    number: u32,
    spent: &mut Spent<'_>,
) -> Result<PageContent, BillFileError> {
    let unreadable = |reason: &str| BillFileError::UnreadablePage {
        page: number,
        reason: reason.to_owned(),
    };
    let (width, height, space) =
        page_space(doc, page).ok_or_else(|| unreadable("it has no usable size"))?;
    let mut content = Vec::new();
    for stream in content_streams(doc, page) {
        content.extend(spent.unpack(stream)?);
        // The streams of a page are one, parted by white space (7.8.2).
        content.push(b'\n');
        if content.len() > MAX_PAGE_CONTENT {
            return Err(too_complex("a page unpacks to too much"));
        }
    }
    let resources = inherited(doc, page, b"Resources").and_then(|o| o.as_dict().ok());
    let mut walker = Walker {
        doc,
        spent,
        state: State::new(space),
        saved: Vec::new(),
        shown: Vec::new(),
        pictures: Vec::new(),
        order: 0,
        painted: 0,
        hidden_marks: Vec::new(),
    };
    walker.walk(&content, resources, 0)?;
    let Walker {
        shown,
        pictures,
        painted,
        ..
    } = walker;

    let mut runs = into_runs(&shown);
    runs.retain(|r| r.x1 > 0 && r.x0 < width && r.baseline > 0 && r.baseline < height);
    for run in &mut runs {
        let (x, y) = (i64::midpoint(run.x0, run.x1), run.baseline - run.size / 3);
        let covered = pictures
            .iter()
            .any(|p| p.order > run.order && p.x0 < x && x < p.x1 && p.y0 < y && y < p.y1);
        run.seen &= !covered;
    }
    page_content(doc, number, &runs, &pictures, (width, height), painted)
}

/// Decides what a page is: text, or a picture to read.
fn page_content(
    doc: &Document,
    number: u32,
    runs: &[Run],
    pictures: &[Picture<'_>],
    (width, height): (i64, i64),
    painted: usize,
) -> Result<PageContent, BillFileError> {
    let unreadable = |reason: &str| BillFileError::UnreadablePage {
        page: number,
        reason: reason.to_owned(),
    };
    let words =
        |seen: bool| -> usize { runs.iter().filter(|r| r.seen == seen).map(Run::words).sum() };
    let half = times(width, height) / 2;
    let area = |p: &Picture<'_>| {
        let across = p.x1.min(width) - p.x0.max(0);
        let down = p.y1.min(height) - p.y0.max(0);
        times(across.max(0), down.max(0))
    };
    let scan = pictures.iter().find(|p| area(p) >= half);
    if words(true) < FEW_WORDS && words(false) < FEW_WORDS {
        if let Some(scan) = scan {
            let stream = scan
                .stream
                .ok_or_else(|| unreadable("its picture is not one the reader opens"))?;
            let png = upright(doc, stream, scan.place, number)?;
            return Ok(PageContent::Picture { png });
        }
        let covered: i64 = pictures.iter().map(area).fold(0, i64::saturating_add);
        if covered >= half {
            return Err(unreadable(
                "its picture is in several pieces; save the page as a PNG or JPEG",
            ));
        }
    }
    if runs.is_empty() {
        // A page of shapes may be text drawn as lines. An empty page has nothing to lose.
        return if painted > 40 || !pictures.is_empty() {
            Err(unreadable(
                "it has no text, only drawing; save the page as a PNG or JPEG",
            ))
        } else {
            Ok(PageContent::Text(Vec::new()))
        };
    }
    let (unknown, all) = runs
        .iter()
        .map(Run::count_unknown)
        .fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
    if unknown * 4 > all {
        return Err(unreadable(
            "its fonts do not say which characters they show; save the page as a PNG or JPEG",
        ));
    }
    Ok(PageContent::Text(
        runs.iter().map(|r| r.line(number)).collect(),
    ))
}

fn content_streams<'a>(doc: &'a Document, page: &'a Dictionary) -> Vec<&'a Stream> {
    let Some(contents) = entry(doc, page, b"Contents") else {
        return Vec::new();
    };
    if let Object::Stream(one) = contents {
        return vec![one];
    }
    contents
        .as_array()
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .filter_map(|o| doc.dereference(o).ok()?.1.as_stream().ok())
        .collect()
}

/// A picture on the page.
struct Picture<'a> {
    /// `None` for one written inside the page's instructions.
    stream: Option<&'a Stream>,
    place: Matrix,
    x0: i64,
    x1: i64,
    y0: i64,
    y1: i64,
    order: usize,
}

impl<'a> Picture<'a> {
    fn new(stream: Option<&'a Stream>, place: Matrix, order: usize) -> Picture<'a> {
        let corners = [(0, 0), (ONE, 0), (0, ONE), (ONE, ONE)].map(|(x, y)| place.apply(x, y));
        let xs = corners.map(|c| c.0);
        let ys = corners.map(|c| c.1);
        let least = |v: [i64; 4]| v.into_iter().min().unwrap_or(0);
        let most = |v: [i64; 4]| v.into_iter().max().unwrap_or(0);
        Picture {
            stream,
            place,
            x0: least(xs),
            x1: most(xs),
            y0: least(ys),
            y1: most(ys),
            order,
        }
    }
}

/// The part of the graphics state that places text and says whether it shows.
#[derive(Clone)]
struct State {
    to_page: Matrix,
    font: Option<Rc<Font>>,
    size: i64,
    letter_gap: i64,
    word_gap: i64,
    stretch: i64,
    leading: i64,
    rise: i64,
    /// Text rendering mode 3 or 7: nothing is painted.
    unpainted: bool,
    white: bool,
    clear: bool,
    line: Matrix,
    text: Matrix,
}

impl State {
    fn new(to_page: Matrix) -> Self {
        State {
            to_page,
            font: None,
            size: 0,
            letter_gap: 0,
            word_gap: 0,
            stretch: ONE,
            leading: 0,
            rise: 0,
            unpainted: false,
            white: false,
            clear: false,
            line: Matrix::IDENTITY,
            text: Matrix::IDENTITY,
        }
    }

    fn next_line(&mut self, x: i64, y: i64) {
        self.line = Matrix::moved(x, y).then(self.line);
        self.text = self.line;
    }
}

struct Walker<'a, 's, 'c> {
    doc: &'a Document,
    spent: &'s mut Spent<'c>,
    state: State,
    saved: Vec<State>,
    shown: Vec<Shown>,
    pictures: Vec<Picture<'a>>,
    order: usize,
    /// Shapes painted.
    painted: usize,
    /// The open marked parts; `true` for one that belongs to an optional layer.
    hidden_marks: Vec<bool>,
}

type Fonts = BTreeMap<Vec<u8>, Option<Rc<Font>>>;

impl<'a> Walker<'a, '_, '_> {
    fn walk(
        &mut self,
        content: &[u8],
        resources: Option<&'a Dictionary>,
        depth: usize,
    ) -> Result<(), BillFileError> {
        let mut fonts: Fonts = BTreeMap::new();
        for operation in Content::decode_iter(content) {
            let operation =
                operation.map_err(|e| damaged(format!("a page's instructions: {e}")))?;
            self.spent.operation()?;
            self.order += 1;
            match operation.operator.as_str() {
                "Do" => self.draw(&operation, resources, depth)?,
                "Tf" => self.set_font(&operation, resources, &mut fonts)?,
                "gs" => self.set_from_dictionary(&operation, resources),
                "Tj" | "TJ" | "'" | "\"" => self.show_text(&operation)?,
                "q" => {
                    if self.saved.len() >= MAX_SAVED {
                        return Err(too_complex("its states are nested too deep"));
                    }
                    self.saved.push(self.state.clone());
                }
                "Q" => {
                    if let Some(state) = self.saved.pop() {
                        self.state = state;
                    }
                }
                "BI" => {
                    let place = self.state.to_page;
                    self.add_picture(Picture::new(None, place, self.order))?;
                }
                "BDC" | "BMC" => {
                    let layer = operation.operands.first().and_then(|o| o.as_name().ok());
                    self.hidden_marks.push(layer == Some(b"OC"));
                    if self.hidden_marks.len() > MAX_SAVED {
                        return Err(too_complex("its marks are nested too deep"));
                    }
                }
                "EMC" => {
                    self.hidden_marks.pop();
                }
                "f" | "F" | "f*" | "B" | "B*" | "b" | "b*" | "S" | "s" | "sh" => self.painted += 1,
                _ => self.set(&operation),
            }
        }
        Ok(())
    }

    /// The operators that only change the state.
    fn set(&mut self, operation: &Operation) {
        let numbers: Vec<i64> = operation.operands.iter().filter_map(number).collect();
        let state = &mut self.state;
        match (operation.operator.as_str(), numbers.as_slice()) {
            ("cm", _) => {
                if let Some(m) = Matrix::read(&operation.operands) {
                    state.to_page = m.then(state.to_page);
                }
            }
            ("BT", _) => {
                state.line = Matrix::IDENTITY;
                state.text = Matrix::IDENTITY;
            }
            ("Tm", _) => {
                if let Some(m) = Matrix::read(&operation.operands) {
                    state.line = m;
                    state.text = m;
                }
            }
            ("Td", [x, y]) => state.next_line(*x, *y),
            ("TD", [x, y]) => {
                state.leading = -*y;
                state.next_line(*x, *y);
            }
            ("T*", _) => state.next_line(0, -state.leading),
            ("Tc", [v]) => state.letter_gap = *v,
            ("Tw", [v]) => state.word_gap = *v,
            ("Tz", [v]) => state.stretch = *v / 100,
            ("TL", [v]) => state.leading = *v,
            ("Ts", [v]) => state.rise = *v,
            ("Tr", [v]) => state.unpainted = *v == 3 * ONE || *v == 7 * ONE,
            ("cs", _) => state.white = false,
            ("g" | "rg" | "sc" | "scn", [_] | [_, _, _]) => {
                state.white = numbers.iter().all(|v| *v >= ONE / 20 * 19);
            }
            ("k" | "sc" | "scn", [_, _, _, _]) => {
                state.white = numbers.iter().all(|v| *v <= ONE / 20);
            }
            _ => {}
        }
    }

    fn named(
        &self,
        resources: Option<&'a Dictionary>,
        group: &[u8],
        operation: &Operation,
    ) -> Option<&'a Object> {
        let name = operation.operands.first()?.as_name().ok()?;
        let group = entry(self.doc, resources?, group)?.as_dict().ok()?;
        entry(self.doc, group, name)
    }

    fn set_font(
        &mut self,
        operation: &Operation,
        resources: Option<&'a Dictionary>,
        fonts: &mut Fonts,
    ) -> Result<(), BillFileError> {
        let Some(name) = operation.operands.first().and_then(|o| o.as_name().ok()) else {
            return Ok(());
        };
        if !fonts.contains_key(name) {
            self.spent.fonts += 1;
            if self.spent.fonts > MAX_FONTS {
                return Err(too_complex("it uses too many fonts"));
            }
            let font = self
                .named(resources, b"Font", operation)
                .and_then(|o| o.as_dict().ok())
                .map(|d| Rc::new(Font::read(self.doc, d)));
            fonts.insert(name.to_vec(), font);
        }
        self.state.font = fonts.get(name).cloned().flatten();
        self.state.size = operation.operands.get(1).and_then(number).unwrap_or(0);
        Ok(())
    }

    /// The fill's opacity, from a graphics state dictionary.
    fn set_from_dictionary(&mut self, operation: &Operation, resources: Option<&'a Dictionary>) {
        let opacity = self
            .named(resources, b"ExtGState", operation)
            .and_then(|o| o.as_dict().ok())
            .and_then(|d| entry(self.doc, d, b"ca"))
            .and_then(number);
        if let Some(opacity) = opacity {
            self.state.clear = opacity <= ONE / 10;
        }
    }

    fn add_picture(&mut self, picture: Picture<'a>) -> Result<(), BillFileError> {
        if self.pictures.len() >= MAX_PICTURES {
            return Err(too_complex("it has too many pictures"));
        }
        self.pictures.push(picture);
        Ok(())
    }

    fn draw(
        &mut self,
        operation: &Operation,
        resources: Option<&'a Dictionary>,
        depth: usize,
    ) -> Result<(), BillFileError> {
        let Some(Object::Stream(stream)) = self.named(resources, b"XObject", operation) else {
            return Ok(());
        };
        let kind = stream.dict.get(b"Subtype").and_then(Object::as_name).ok();
        if kind == Some(b"Image") {
            let place = self.state.to_page;
            return self.add_picture(Picture::new(Some(stream), place, self.order));
        }
        if kind != Some(b"Form") {
            return Ok(());
        }
        if depth >= MAX_FORMS {
            return Err(too_complex("its forms are nested too deep"));
        }
        let content = self.spent.unpack(stream)?;
        let before = self.state.clone();
        let saved = std::mem::take(&mut self.saved);
        if let Some(m) = entry(self.doc, &stream.dict, b"Matrix")
            .and_then(|o| o.as_array().ok())
            .and_then(|a| Matrix::read(a))
        {
            self.state.to_page = m.then(self.state.to_page);
        }
        let own = entry(self.doc, &stream.dict, b"Resources").and_then(|o| o.as_dict().ok());
        let layer = stream.dict.has(b"OC");
        self.hidden_marks.push(layer);
        let marks = self.hidden_marks.len();
        self.walk(&content, own.or(resources), depth + 1)?;
        self.hidden_marks.truncate(marks.saturating_sub(1));
        self.saved = saved;
        self.state = before;
        Ok(())
    }

    fn show_text(&mut self, operation: &Operation) -> Result<(), BillFileError> {
        let operands = operation.operands.as_slice();
        match operation.operator.as_str() {
            "'" => self.state.next_line(0, -self.state.leading),
            "\"" => {
                if let [word, letter, _] = operands {
                    self.state.word_gap = number(word).unwrap_or(0);
                    self.state.letter_gap = number(letter).unwrap_or(0);
                }
                self.state.next_line(0, -self.state.leading);
            }
            _ => {}
        }
        match operands.last() {
            Some(Object::String(bytes, _)) => self.show(bytes),
            Some(Object::Array(parts)) => {
                for part in parts {
                    if let Object::String(bytes, _) = part {
                        self.show(bytes)?;
                    } else if let Some(back) = number(part) {
                        // Thousandths of the size, taken off the way forward (9.4.3).
                        let step = -times(times(back / 1000, self.state.size), self.state.stretch);
                        self.state.text = Matrix::moved(step, 0).then(self.state.text);
                    }
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn show(&mut self, bytes: &[u8]) -> Result<(), BillFileError> {
        let Some(font) = self.state.font.clone() else {
            return Ok(());
        };
        let hidden = self.hidden_marks.iter().any(|h| *h);
        for glyph in font.glyphs(bytes) {
            self.spent.characters += 1;
            if self.spent.characters > MAX_CHARACTERS {
                return Err(too_complex("it has too much text"));
            }
            let state = &mut self.state;
            let wide = times(times(glyph.width, state.size), state.stretch);
            let to_page = state.text.then(state.to_page);
            let from = to_page.apply(0, state.rise);
            let to = to_page.apply(wide, state.rise);
            let up = to_page.apply(0, state.rise.saturating_add(state.size));
            let mut step = times(glyph.width, state.size).saturating_add(state.letter_gap);
            if glyph.is_space_code {
                step = step.saturating_add(state.word_gap);
            }
            state.text = Matrix::moved(times(step, state.stretch), 0).then(state.text);
            // Level text, read left to right, is all a bill has. A watermark across the page or a
            // note up its side is not the bill's text.
            let height = from.1 - up.1;
            let level = (to.1 - from.1).abs() * 20 <= height.max(0)
                && to.0 >= from.0
                && (up.0 - from.0).abs() * 2 <= height.max(0);
            if height <= 0 || !level {
                continue;
            }
            self.shown.push(Shown {
                text: glyph.text,
                x0: from.0,
                x1: to.0,
                baseline: from.1,
                size: height,
                seen: !(state.unpainted || state.white || state.clear || hidden),
                order: self.order,
            });
        }
        Ok(())
    }
}
