//! Keys that arrive together act in the order they were pressed (UX review F-23).
//!
//! The shell takes its chords (Ctrl+K, F8, Alt+G) before the screen sees a frame's keys. Keys typed
//! fast, or while a frame was slow, can arrive in one frame as "Rent", Enter, Ctrl+K: the palette
//! would open first and the ledger's name would be lost. So a frame's keys end where typing turns
//! into a chord, or a Ctrl chord turns back into typing; the rest wait for the next frame.
//!
//! Enter and Tab act alone in a frame for the same reason: a form moves the keyboard on before the
//! field has drawn, so "Pune" and Enter in one frame put the end of the name in the next field.

use egui::{Context, Event, Key};

/// What a key event is to this rule.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sort {
    /// Text, or a key that edits it.
    Typed,
    /// Enter or Tab: the keyboard may move to another field.
    MovesOn,
    /// A Ctrl chord, which types nothing itself.
    Chord,
    /// An Alt chord or a function key. Alt with a letter also sends the letter as text, which must
    /// stay in the chord's own frame.
    ChordWithText,
    /// The mouse, a key let go: these do not count.
    Other,
}

fn sort(event: &Event) -> Sort {
    if is_text(event) {
        return Sort::Typed;
    }
    let Event::Key {
        key,
        pressed: true,
        modifiers,
        ..
    } = event
    else {
        return Sort::Other;
    };
    if modifiers.alt || is_function_key(*key) {
        Sort::ChordWithText
    } else if modifiers.command || modifiers.ctrl {
        Sort::Chord
    } else if matches!(key, Key::Enter | Key::Tab) {
        Sort::MovesOn
    } else {
        Sort::Typed
    }
}

/// F1 to F12, the only function keys the key map uses.
fn is_function_key(key: Key) -> bool {
    [
        Key::F1,
        Key::F2,
        Key::F3,
        Key::F4,
        Key::F5,
        Key::F6,
        Key::F7,
        Key::F8,
        Key::F9,
        Key::F10,
        Key::F11,
        Key::F12,
    ]
    .contains(&key)
}

/// The frames typing waits at most for the palette's query box, so it is never held for good.
const MOST_FRAMES: u8 = 8;

/// The keys waiting for the next frame.
#[derive(Debug, Default)]
pub(super) struct Burst {
    waiting: Vec<Event>,
    waited: u8,
}

impl Burst {
    /// Ends this frame's events where the rule says, and puts first what waited from the last one.
    /// Call before anything reads keys.
    pub(super) fn begin(&mut self, ctx: &Context) {
        ctx.input_mut(|i| {
            let mut events = std::mem::take(&mut self.waiting);
            events.append(&mut i.events);
            self.waiting = events.split_off(cut(&events));
            i.events = events;
        });
        if !self.waiting.is_empty() {
            ctx.request_repaint();
        }
    }

    /// Keeps this frame's typing for the next one unless the field it is for has the keyboard.
    pub(super) fn wait_unless(&mut self, ready: bool, ctx: &Context) {
        // Esc takes the keyboard from a field by itself, and the palette reads Esc without it.
        let text = ctx.input(|i| i.events.iter().any(is_text));
        if ready || !text || self.waited >= MOST_FRAMES {
            self.waited = 0;
            return;
        }
        let mut typed = ctx.input_mut(|i| {
            let (typed, other): (Vec<Event>, Vec<Event>) = std::mem::take(&mut i.events)
                .into_iter()
                .partition(crate::ui::form::is_typing);
            i.events = other;
            typed
        });
        typed.append(&mut self.waiting);
        self.waiting = typed;
        self.waited = self.waited.saturating_add(1);
        ctx.request_repaint();
    }
}

/// What only a field with the keyboard can take.
fn is_text(event: &Event) -> bool {
    matches!(event, Event::Text(_) | Event::Paste(_) | Event::Ime(_))
}

/// Where a frame's keys end.
fn cut(events: &[Event]) -> usize {
    let mut last = Sort::Other;
    for (at, event) in events.iter().enumerate() {
        let this = sort(event);
        match (last, this) {
            (_, Sort::Other) => {}
            (Sort::Typed, Sort::MovesOn | Sort::Chord | Sort::ChordWithText)
            | (Sort::Chord, Sort::MovesOn | Sort::Typed)
            | (Sort::MovesOn, _) => return at,
            (_, Sort::Typed | Sort::MovesOn | Sort::Chord | Sort::ChordWithText) => last = this,
        }
    }
    events.len()
}
