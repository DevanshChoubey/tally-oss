//! The one pick-from-a-list field (UX review F-03, F-04, F-06, F-14 and section 3, "Typeahead"):
//! a one-line field that lists its options under it as the user types, drawn with the voucher
//! type-ahead ([`crate::screens::voucher_sheet::type_ahead`]) and ranked by [`crate::ui::rank`].
//! Setup's Type and State, a master's Under and the other master lists use it.
//!
//! Keys, while the field has the keyboard:
//! - typing filters the list and opens it; the field's text is the query;
//! - Up and Down move the highlight, which always scrolls into view;
//! - Enter chooses the highlighted option and moves to the next field (the form's Enter rule,
//!   [`crate::ui::form`]);
//! - the first Esc closes the list and keeps the keyboard in the field (DESIGN.md section 4: the
//!   first Esc leaves the field, not the screen);
//! - with the list closed, Enter, Esc and Tab are the form's.
//!
//! A click on an option chooses it as Enter does.

use egui::{Context, Id, Key, Modifiers, Rect, Response, Ui};

use crate::ui::form::{self, Stop};
use crate::ui::rank::{length_key, match_rank_close};

/// One option of a pick field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickOption<T> {
    /// The value chosen.
    pub value: T,
    /// The text the field shows once chosen, and the first text matched.
    pub name: String,
    /// Quiet text on the right of the row, also matched (a state's code, a group's parent).
    pub quiet: String,
}

impl<T> PickOption<T> {
    /// An option named `name`, with nothing on the right.
    pub fn new(value: T, name: impl Into<String>) -> Self {
        Self {
            value,
            name: name.into(),
            quiet: String::new(),
        }
    }
}

/// Height of the field, as a one-line input (`.ro{height:32px}`).
const FIELD_HEIGHT: f32 = 32.0;

#[derive(Clone, Default)]
struct Memory {
    query: String,
    picked: usize,
    open: bool,
    list: Option<Rect>,
}

fn memory_key(id: Id) -> Id {
    id.with("pick-memory")
}

fn load(ctx: &Context, id: Id) -> Memory {
    ctx.data(|d| d.get_temp::<Memory>(memory_key(id)))
        .unwrap_or_default()
}

fn store(ctx: &Context, id: Id, m: Memory) {
    ctx.data_mut(|d| d.insert_temp(memory_key(id), m));
}

fn quiet_key(id: Id) -> Id {
    id.with("pick-quiet")
}

/// Gives the keyboard back to the pick field `id` with its list closed, as it is after a choice:
/// Esc and Enter stay the form's.
pub fn focus_closed(ctx: &Context, id: Id) {
    ctx.data_mut(|d| d.insert_temp(quiet_key(id), true));
    ctx.memory_mut(|m| m.request_focus(id));
}

/// Whether the pick field `id` has its list open, so Enter, Esc and the arrows are its own.
#[must_use]
pub fn list_open(ctx: &Context, id: Id) -> bool {
    ctx.data(|d| d.get_temp::<Memory>(memory_key(id)))
        .is_some_and(|m| m.open)
}

/// The text typed in the pick field `id` that no option was chosen for; `None` when its list is
/// closed or nothing is typed.
#[must_use]
pub fn typed(ctx: &Context, id: Id) -> Option<String> {
    ctx.data(|d| d.get_temp::<Memory>(memory_key(id)))
        .filter(|m| m.open)
        .map(|m| m.query.trim().to_owned())
        .filter(|text| !text.is_empty())
}

/// Whether the field that has the keyboard is a pick field with its list open. A screen that
/// reads Esc or Enter before its fields draw leaves the key to the list when this is true.
#[must_use]
pub fn focused_list_open(ctx: &Context) -> bool {
    ctx.memory(egui::Memory::focused)
        .is_some_and(|id| list_open(ctx, id))
}

/// The indices of `options` that match `query`, best first: the rank of the name or of the
/// quiet text, whichever is better, then the shorter name, then the given order. An empty query
/// lists every option in the given order.
#[must_use]
pub fn ranked<T>(options: &[PickOption<T>], query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return (0..options.len()).collect();
    }
    let mut hits: Vec<(u8, usize, usize)> = options
        .iter()
        .enumerate()
        .filter_map(|(i, o)| {
            let name = match_rank_close(&o.name.to_lowercase(), &q);
            let quiet = match_rank_close(&o.quiet.to_lowercase(), &q);
            let best = match (name, quiet) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            }?;
            Some((best.number(), length_key(&o.name), i))
        })
        .collect();
    hits.sort_unstable();
    hits.into_iter().map(|(_, _, i)| i).collect()
}

fn row(o: &PickOption<impl Sized>) -> String {
    if o.quiet.is_empty() {
        o.name.clone()
    } else {
        format!("{}   {}", o.name, o.quiet)
    }
}

/// What a pick field did this frame.
pub struct Picked {
    /// The field's response.
    pub response: Response,
    /// An option was chosen this frame (by Enter or a click).
    pub chosen: bool,
}

/// The space at each side of a pick field's text.
const FIELD_PAD_X: i8 = 10;

/// Draws a pick field of `form` named `label`, `width` wide, holding `current`. `empty` is shown
/// when nothing is chosen. `id` must be stable across frames.
#[allow(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "one field: its form, id, label, width, value, options and the empty text; its keys, list and choice read in one place"
)]
pub fn pick<T: Copy + PartialEq>(
    ui: &mut Ui,
    form_id: Id,
    id: Id,
    label: &str,
    width: f32,
    current: &mut Option<T>,
    options: &[PickOption<T>],
    empty: &str,
) -> Picked {
    let ctx = ui.ctx().clone();
    let mut m = load(&ctx, id);
    let focused_before = ctx.memory(|mem| mem.has_focus(id));
    let chosen_name = current
        .and_then(|c| options.iter().find(|o| o.value == c))
        .map(|o| o.name.clone());
    let hits = ranked(options, &m.query);
    let mut chosen = None;
    if focused_before && m.open {
        let (down, up, enter, esc) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::ArrowUp),
                i.consume_key(Modifiers::NONE, Key::Enter),
                i.consume_key(Modifiers::NONE, Key::Escape),
            )
        });
        if down {
            m.picked = (m.picked + 1).min(hits.len().saturating_sub(1));
        }
        if up {
            m.picked = m.picked.saturating_sub(1);
        }
        if enter {
            // Enter with nothing listed chooses nothing and keeps the keyboard here.
            chosen = hits.get(m.picked).copied();
        }
        if esc {
            m.open = false;
            m.query = chosen_name.clone().unwrap_or_default();
        }
    } else if focused_before && ctx.input(|i| i.key_pressed(Key::ArrowDown)) {
        // Down on a closed list opens it.
        ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowDown));
        m.open = true;
        m.query.clear();
        m.picked = 0;
    }
    // A choice made with the keyboard is taken before the field is drawn, so this frame already
    // shows the chosen name, and the next field is the only one outlined (the s31 walk saw the
    // typed text and two outlines until the next repaint).
    let keyed = chosen.take().and_then(|i| options.get(i));
    if let Some(o) = keyed {
        choose(&ctx, form_id, id, &mut m, current, o);
    }
    if !focused_before && !m.open {
        m.query = chosen_name.clone().unwrap_or_default();
    }
    let hint = if focused_before {
        chosen_name.clone().unwrap_or_else(|| empty.to_owned())
    } else {
        empty.to_owned()
    };
    // A choice longer than the field ends in "…" and is read whole in a tooltip; only the field
    // being typed in shows the text as it is.
    let font = egui::FontId::proportional(crate::theme::TEXT_INPUT);
    let room = width.min(ui.available_width()) - 2.0 * f32::from(FIELD_PAD_X);
    let short = |text: &str| crate::ui::table::short_words(ui, text, &font, room);
    let short_hint = short(&hint);
    let mut cut = if focused_before {
        None
    } else {
        short(&m.query)
    };
    let whole = if m.query.is_empty() {
        short_hint.is_some().then(|| hint.clone())
    } else {
        cut.is_some().then(|| m.query.clone())
    };
    let edit = egui::TextEdit::singleline(cut.as_mut().unwrap_or(&mut m.query))
        .id(id)
        .hint_text(short_hint.unwrap_or(hint))
        .font(font.clone())
        .margin(egui::Margin::symmetric(FIELD_PAD_X, 7))
        .min_size(egui::vec2(0.0, FIELD_HEIGHT))
        .desired_width(width);
    let mut response = ui.add(edit);
    if let Some(whole) = whole {
        response = response.on_hover_text(whole);
    }
    crate::ui::a11y::name(ui, &response, egui::accesskit::Role::ComboBox, label);
    crate::ui::a11y::show_focused(&response);
    form::register(&ctx, form_id, id, Stop::Pick);
    if response.gained_focus()
        && ctx
            .data_mut(|d| d.remove_temp::<bool>(quiet_key(id)))
            .is_none()
    {
        // The list opens on the whole list, with the current choice highlighted.
        m.query.clear();
        m.open = true;
        m.picked = current
            .and_then(|c| options.iter().position(|o| o.value == c))
            .unwrap_or(0);
    }
    if response.changed() {
        m.open = true;
        m.picked = 0;
    }
    let has_focus = response.has_focus();
    if has_focus {
        // egui drops the keyboard on Esc at the start of a frame unless the field claims Esc;
        // an open list claims it, so the first Esc closes the list and keeps the field.
        let open = m.open;
        ctx.memory_mut(|mem| {
            mem.set_focus_lock_filter(
                id,
                egui::EventFilter {
                    tab: false,
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: open,
                },
            );
        });
    }
    // A press on the list takes the keyboard from the field before the click lands, so the list
    // stays drawn while the pointer is over it.
    let over_list = m
        .list
        .zip(ctx.pointer_latest_pos())
        .is_some_and(|(r, p)| r.contains(p));
    if m.open && chosen.is_none() && (has_focus || over_list) {
        let hits = ranked(options, &m.query);
        let entries: Vec<String> = hits
            .iter()
            .filter_map(|i| options.get(*i))
            .map(row)
            .collect();
        m.picked = m.picked.min(entries.len().saturating_sub(1));
        let (rect, clicked) = crate::screens::voucher_sheet::type_ahead(
            ui,
            id.with("pick-list"),
            response.rect,
            label,
            &entries,
            m.picked,
        );
        m.list = Some(rect);
        if let Some(j) = clicked {
            chosen = hits.get(j).copied();
        }
    } else if !has_focus {
        m.open = false;
        m.list = None;
    }
    let was_chosen = chosen.is_some() || keyed.is_some();
    if let Some(o) = chosen.and_then(|i| options.get(i)) {
        choose(&ctx, form_id, id, &mut m, current, o);
        // A click is seen after the field is drawn: draw the next frame at once, so the typed
        // text does not stay on screen until something else repaints.
        ctx.request_repaint();
    }
    store(&ctx, id, m);
    Picked {
        response,
        chosen: was_chosen,
    }
}

/// Takes `o` as the field's value and moves on, as Enter does in every field.
fn choose<T: Copy>(
    ctx: &Context,
    form_id: Id,
    id: Id,
    m: &mut Memory,
    current: &mut Option<T>,
    o: &PickOption<T>,
) {
    *current = Some(o.value);
    m.query.clone_from(&o.name);
    m.open = false;
    m.list = None;
    if form::focus_after(ctx, form_id, id) {
        ctx.memory_mut(|mem| mem.request_focus(id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn states() -> Vec<PickOption<u8>> {
        // provenance: derived; the setup State list shows "27 Maharashtra" (the GST state code,
        // then the name), as the review's F-04 recommendation writes it.
        vec![
            PickOption::new(24, "24 Gujarat"),
            PickOption::new(27, "27 Maharashtra"),
            PickOption::new(29, "29 Karnataka"),
            PickOption::new(9, "09 Uttar Pradesh"),
        ]
    }

    // provenance: derived from the rule in the module header of `ui::rank` (word start).
    #[test]
    fn mah_finds_maharashtra() {
        let o = states();
        assert_eq!(ranked(&o, "Mah").first().copied(), Some(1));
    }

    // provenance: derived: "27" is the start of "27 Maharashtra" (prefix) and of nothing else.
    #[test]
    fn the_two_digit_code_finds_its_state() {
        let o = states();
        assert_eq!(ranked(&o, "27"), vec![1]);
    }

    // provenance: derived: an empty query lists every option in the given order.
    #[test]
    fn an_empty_query_lists_all_in_order() {
        let o = states();
        assert_eq!(ranked(&o, ""), vec![0, 1, 2, 3]);
    }

    fn texts(shape: &egui::Shape, out: &mut Vec<String>) {
        if let egui::Shape::Text(t) = shape {
            out.push(t.galley.text().to_owned());
        } else if let egui::Shape::Vec(inner) = shape {
            for s in inner {
                texts(s, out);
            }
        }
    }

    #[test]
    fn the_frame_that_picks_with_enter_draws_the_choice_not_the_typed_text() {
        // Seen in the s31 release walk: after Enter picked "27 Maharashtra", the field still
        // showed the typed "Mahara" until the next repaint. derived: the frame that takes the
        // Enter draws the field with the chosen name.
        let ctx = egui::Context::default();
        let form = Id::unique("form");
        let id = Id::unique("state");
        let options = states();
        let mut current: Option<u8> = None;
        let frame = |events: Vec<egui::Event>, current: &mut Option<u8>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let out = ctx.run_ui(input, |ui| {
                pick(
                    ui,
                    form,
                    id,
                    "State",
                    200.0,
                    current,
                    &options,
                    "Choose a state",
                );
            });
            let mut drawn = Vec::new();
            for clipped in &out.shapes {
                texts(&clipped.shape, &mut drawn);
            }
            out.drop_without_applying_deltas();
            drawn
        };
        ctx.memory_mut(|m| m.request_focus(id));
        frame(Vec::new(), &mut current);
        frame(vec![egui::Event::Text("Mahara".to_owned())], &mut current);
        let drawn = frame(
            vec![egui::Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            &mut current,
        );
        assert_eq!(current, Some(27));
        assert!(
            !drawn.iter().any(|t| t == "Mahara"),
            "the typed text is still drawn: {drawn:?}"
        );
        assert!(
            drawn.iter().any(|t| t == "27 Maharashtra"),
            "the choice is not drawn: {drawn:?}"
        );
    }
}
