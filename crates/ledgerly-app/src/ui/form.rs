//! The one keyboard model every form shares (UX review F-02, F-03, F-04 and section 3, "Keyboard
//! model"): the masters, setup and payroll forms all walk their fields with it.
//!
//! - Enter in a one-line field or a pick field moves to the next field, Shift+Enter to the
//!   previous one (`design/mock-v2/index.html:1831` "Enter Next field", 1344 "Shift+Enter
//!   Previous").
//! - Enter on the last field is reported to the form as [`FormKey::PastLast`]; the form decides
//!   what that means (setup continues, as the review asks; a master form offers to accept, as the
//!   product's masters do).
//! - Tab and Shift+Tab stay inside the form: Tab on the last field goes to the first, Shift+Tab on
//!   the first to the last, so Tab never falls out of a form into the top bar (F-02).
//! - A pick field with its list open keeps Enter, Esc and the arrows for the list
//!   ([`crate::ui::pick`]).
//! - The first field can be given the keyboard when the form opens ([`focus_first`], F-03).
//!
//! A form is named by an [`Id`]. Each frame the form calls [`keys`] before its fields draw, and
//! each field calls [`register`] after it is added; [`keys`] works on the fields the last frame
//! registered, since egui moves the keyboard to a field only when that field is drawn.

use egui::{Context, Id, Key, Modifiers, Ui};

/// What kind of stop a registered field is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    /// A one-line text field.
    Line,
    /// A pick-from-a-list field ([`crate::ui::pick`]).
    Pick,
    /// A switch (a check box): Space turns it, Enter moves on.
    Switch,
}

/// A key the form itself acts on, reported by [`keys`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormKey {
    /// Nothing for the form: any move happened inside the model.
    Stay,
    /// Enter on the last field. The key is consumed.
    PastLast,
}

#[derive(Clone, Default)]
struct Fields {
    stops: Vec<(Id, Stop)>,
}

fn fields_key(form: Id) -> Id {
    form.with("form-fields")
}

fn drawing_key(form: Id) -> Id {
    form.with("form-fields-drawing")
}

fn focus_first_key(form: Id) -> Id {
    form.with("form-focus-first")
}

/// Notes that the field `id` was drawn in `form`, in drawing order. Gives it the keyboard when
/// [`focus_first`] asked for the form's first field and this is that field.
pub fn register(ctx: &Context, form: Id, id: Id, stop: Stop) {
    let first = ctx.data_mut(|d| {
        let drawing = d.get_temp_mut_or_default::<Fields>(drawing_key(form));
        drawing.stops.push((id, stop));
        drawing.stops.len() == 1
    });
    if first
        && ctx
            .data_mut(|d| d.remove_temp::<bool>(focus_first_key(form)))
            .is_some()
    {
        ctx.memory_mut(|m| m.request_focus(id));
    }
}

/// Asks that the form's first field get the keyboard the next time it is drawn.
pub fn focus_first(ctx: &Context, form: Id) {
    ctx.data_mut(|d| d.insert_temp(focus_first_key(form), true));
}

/// The fields `form` drew in the last whole frame, in order, with their kind. Read between
/// frames (a test, a capture); during a frame the walk is the one [`keys`] took.
#[must_use]
pub fn stops(ctx: &Context, form: Id) -> Vec<(Id, Stop)> {
    ctx.data(|d| {
        d.get_temp::<Fields>(drawing_key(form))
            .filter(|f| !f.stops.is_empty())
            .or_else(|| d.get_temp::<Fields>(fields_key(form)))
    })
    .map_or_default(|f| f.stops)
}

/// The walk [`keys`] took this frame: the fields of the frame before.
fn walk(ctx: &Context, form: Id) -> Vec<Id> {
    ctx.data(|d| d.get_temp::<Fields>(fields_key(form)))
        .map_or_default(|f| f.stops.into_iter().map(|(id, _)| id).collect())
}

/// The one-line text fields `form` drew in the last frame, in order.
#[must_use]
pub fn lines(ctx: &Context, form: Id) -> Vec<Id> {
    stops(ctx, form)
        .into_iter()
        .filter(|(_, s)| *s == Stop::Line)
        .map(|(id, _)| id)
        .collect()
}

/// Applies Enter, Shift+Enter, Tab and Shift+Tab to the field of `form` that has the keyboard.
/// Call it before the form's fields draw, every frame the form is shown.
pub fn keys(ui: &Ui, form: Id) -> FormKey {
    let ctx = ui.ctx();
    // The fields drawn last frame become the walk; this frame's drawing starts afresh.
    let drawn = ctx
        .data_mut(|d| d.remove_temp::<Fields>(drawing_key(form)))
        .unwrap_or_default();
    ctx.data_mut(|d| d.insert_temp(fields_key(form), drawn.clone()));
    let ids: Vec<Id> = drawn.stops.iter().map(|(id, _)| *id).collect();
    let Some(focused) = ctx.memory(egui::Memory::focused) else {
        return FormKey::Stay;
    };
    let Some(at) = ids.iter().position(|id| *id == focused) else {
        return FormKey::Stay;
    };
    // An open list keeps Enter for itself; Tab still leaves the field.
    let listing = crate::ui::pick::list_open(ctx, focused);
    let last = ids.len().saturating_sub(1);
    let (back, next, tab_back, tab_next) = ctx.input_mut(|i| {
        (
            !listing && i.consume_key(Modifiers::SHIFT, Key::Enter),
            !listing && i.consume_key(Modifiers::NONE, Key::Enter),
            at == 0 && i.consume_key(Modifiers::SHIFT, Key::Tab),
            at == last && i.consume_key(Modifiers::NONE, Key::Tab),
        )
    });
    let target = if back || tab_back {
        if at == 0 {
            ids.get(last)
        } else {
            ids.get(at - 1)
        }
    } else if next {
        if at == last {
            return FormKey::PastLast;
        }
        ids.get(at + 1)
    } else if tab_next {
        ids.first()
    } else {
        None
    };
    // Shift+Enter on the first field stays there: only Shift+Tab wraps.
    let target = if back && at == 0 { None } else { target };
    if let Some(id) = target.copied() {
        // egui read the Tab at the start of the frame and would move on again from `id`.
        ctx.memory_mut(|m| {
            m.request_focus(id);
            m.move_focus(egui::FocusDirection::None);
        });
    }
    FormKey::Stay
}

/// Gives the keyboard to the field after `id` in `form`, as Enter would; nothing when `id` is
/// the last field or not in the form. Returns whether `id` was the last field.
pub fn focus_after(ctx: &Context, form: Id, id: Id) -> bool {
    let ids = walk(ctx, form);
    match ids.iter().position(|i| *i == id) {
        Some(at) if at + 1 < ids.len() => {
            if let Some(next) = ids.get(at + 1) {
                ctx.memory_mut(|m| m.request_focus(*next));
            }
            false
        }
        Some(_) => true,
        None => false,
    }
}

/// The frames keys are held for at most while the keyboard is on its way, so a field that never
/// takes the keyboard cannot swallow them: after these the keys go to whatever has it.
const MOST_FRAMES_HELD: u8 = 8;

/// Keys typed while the keyboard is on its way to the next field (UX review F-23).
///
/// egui gives a field the keyboard one frame after it is asked for, and a screen asks only once
/// it has seen the Enter that moves on, so the keys a typist sends straight after Enter reach no
/// field and are lost. A screen calls [`TypeAhead::begin`] first thing every frame: the keys after
/// an Enter or a Tab, and every key while the keyboard has not reached the field the screen
/// wants, are held, and they are handed back, in the order they were typed, on the first frame the
/// keyboard is there.
#[derive(Debug, Clone, Default)]
pub struct TypeAhead {
    held: Vec<egui::Event>,
    /// An Enter or a Tab went through and the keyboard has not yet reached the field it wants.
    armed: bool,
    waited: u8,
}

impl TypeAhead {
    /// Holds or hands back this frame's keys. `settled` is whether the keyboard is on the field
    /// the screen wants (as the last frame drew it). Call before anything reads keys.
    pub fn begin(&mut self, ctx: &Context, settled: bool) {
        let armed = ctx.input_mut(|i| {
            let incoming = std::mem::take(&mut i.events);
            let (typed, other): (Vec<egui::Event>, Vec<egui::Event>) =
                incoming.into_iter().partition(is_typing);
            i.events = other;
            if self.armed && !settled && self.waited < MOST_FRAMES_HELD {
                self.held.extend(typed);
                self.waited = self.waited.saturating_add(1);
                return true;
            }
            let mut queue = std::mem::take(&mut self.held);
            queue.extend(typed);
            self.waited = 0;
            let cut = queue.iter().position(moves_on);
            self.armed = cut.is_some();
            self.held = queue.split_off(cut.map_or(queue.len(), |at| at + 1));
            i.events.extend(queue);
            self.armed
        });
        if armed {
            ctx.request_repaint();
        }
    }
}

/// A key or typed text, also from an input method (Hindi and other Indic keyboards commit their
/// text that way): what a field takes.
pub(crate) fn is_typing(event: &egui::Event) -> bool {
    matches!(
        event,
        egui::Event::Text(_)
            | egui::Event::Key { .. }
            | egui::Event::Paste(_)
            | egui::Event::Ime(_)
    )
}

/// An Enter or a Tab pressed: a key that may move the keyboard to another field.
fn moves_on(event: &egui::Event) -> bool {
    matches!(
        event,
        egui::Event::Key {
            key: Key::Enter | Key::Tab,
            pressed: true,
            ..
        }
    )
}
