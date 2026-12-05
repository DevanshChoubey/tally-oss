//! Inline note for information, success, warning, error or an AI remark (`.note` in the mock).
//! Used for lock bars, offline cues and errors. The words in the text say what happened; the
//! colour only repeats it.

use egui::{Color32, Frame, Margin, Response, Stroke, Ui};

use super::icon::{Icon, icon_sized};
use super::{kind, para, tokens};
use crate::theme::{RADIUS_S, TEXT_META, ThemeKind, Tokens, border_width};

/// The kind of a note, which picks its colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteKind {
    /// Plain information on a surface.
    Info,
    /// Something went right.
    Ok,
    /// Something needs attention.
    Warn,
    /// Something is wrong.
    Bad,
    /// A remark from the AI, which is a suggestion and never a figure.
    Ai,
}

/// Background, text and outline colours of a note of `kind`. The outline is transparent except
/// for information notes, and in high contrast, where every note is outlined.
#[must_use]
pub fn colors(kind_of: NoteKind, t: &Tokens) -> (Color32, Color32, Color32) {
    match kind_of {
        NoteKind::Info => (t.surface_2, t.text_2, t.border),
        NoteKind::Ok => (t.ok_soft, t.ok, Color32::TRANSPARENT),
        NoteKind::Warn => (t.warn_soft, t.warn, Color32::TRANSPARENT),
        NoteKind::Bad => (t.bad_soft, t.bad, Color32::TRANSPARENT),
        NoteKind::Ai => (t.ai_soft, t.ai_ink, Color32::TRANSPARENT),
    }
}

/// Horizontal padding inside a note.
const PAD_X: i8 = 12;
/// Vertical padding inside a note.
const PAD_Y: i8 = 10;

/// Draws a note of `kind_of` saying `text`, over the whole width and with the kind's icon, as the
/// mock's notes are.
pub fn note(ui: &mut Ui, kind_of: NoteKind, text: &str) -> Response {
    let icon = match kind_of {
        NoteKind::Info => Icon::Info,
        NoteKind::Ok => Icon::Check,
        NoteKind::Warn | NoteKind::Bad => Icon::Alert,
        NoteKind::Ai => Icon::Spark,
    };
    note_with_icon(ui, kind_of, icon, |ui, ink| {
        para(ui, text, TEXT_META, ink);
    })
}

/// Size of the icon at the left of an alert note, in points.
const ALERT_ICON_SIZE: f32 = 16.0;

/// Gap between the icon and the text of an alert note (`.note{gap:10px}`).
const ALERT_GAP: f32 = 10.0;

/// A note of `kind_of` with `icon` at its left and `add` drawing the content beside it, over the
/// whole width (the mock's `.note` holding an icon and a `div`). `add` receives the note's text
/// colour. The content is the caller's: this draws the frame, the icon and the layout only.
pub fn note_with_icon(
    ui: &mut Ui,
    kind_of: NoteKind,
    icon: Icon,
    add: impl FnOnce(&mut Ui, Color32),
) -> Response {
    let t = tokens(ui);
    let k = kind(ui);
    let (bg, fg, edge) = colors(kind_of, &t);
    let outline = if k == ThemeKind::HighContrast {
        Stroke::new(border_width(k), fg)
    } else {
        Stroke::new(border_width(k), edge)
    };
    Frame::new()
        .fill(bg)
        .stroke(outline)
        .corner_radius(RADIUS_S)
        .inner_margin(Margin::symmetric(PAD_X, PAD_Y))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = ALERT_GAP;
                icon_sized(ui, icon, fg, ALERT_ICON_SIZE);
                ui.vertical(|ui| add(ui, fg));
            });
        })
        .response
}

/// Splits `text` after its first sentence (a full stop or a danda followed by a space, or the
/// end), the part the mock's notes set in bold.
#[must_use]
pub fn first_sentence(text: &str) -> (&str, &str) {
    let end = text
        .char_indices()
        .find(|&(at, c)| matches!(c, '.' | '\u{964}') && text[at + c.len_utf8()..].starts_with(' '))
        .map_or(text.len(), |(at, c)| at + c.len_utf8());
    text.split_at(end)
}

/// As [`note`], with the first sentence of `text` in bold (the mock's `<b>` lead), in one label so
/// a screen reader reads one run.
pub fn note_lead(ui: &mut Ui, kind_of: NoteKind, text: &str) -> Response {
    let icon = match kind_of {
        NoteKind::Info => Icon::Info,
        NoteKind::Ok => Icon::Check,
        NoteKind::Warn | NoteKind::Bad => Icon::Alert,
        NoteKind::Ai => Icon::Spark,
    };
    note_with_icon(ui, kind_of, icon, |ui, ink| {
        let (lead, rest) = first_sentence(text);
        let mut job = egui::text::LayoutJob::default();
        job.wrap.max_width = ui.available_width();
        let format = |font| egui::TextFormat {
            line_height: Some(super::line_height(TEXT_META)),
            ..egui::TextFormat::simple(font, ink)
        };
        job.append(lead, 0.0, format(super::bold_font(ui, TEXT_META)));
        job.append(rest, 0.0, format(egui::FontId::proportional(TEXT_META)));
        ui.add(egui::Label::new(job).wrap());
    })
}

#[cfg(test)]
mod tests {
    use super::first_sentence;

    #[test]
    fn the_first_sentence_is_the_lead() {
        // provenance: design/mock-v2/index.html:3720-3721 bolds "Restored to <path>." and "Not
        // restored." and leaves the rest of the note plain; a full stop inside the path (the
        // file's extension) does not end the sentence.
        assert_eq!(
            first_sentence("Restored to ~/a/b.ledgerly. Audit chain verified: 4 records."),
            (
                "Restored to ~/a/b.ledgerly.",
                " Audit chain verified: 4 records."
            )
        );
        assert_eq!(
            first_sentence("Not restored. Pick another backup."),
            ("Not restored.", " Pick another backup.")
        );
        assert_eq!(
            first_sentence("{path} में रिस्टोर हुआ। ऑडिट"),
            ("{path} में रिस्टोर हुआ।", " ऑडिट")
        );
        assert_eq!(first_sentence("No end"), ("No end", ""));
    }
}
