//! Keys that arrive together act in the order they were pressed (UX review F-23).
//!
//! The shell takes its chords (Ctrl+K, F8, Alt+G) before the screen sees a frame's keys. Keys typed
//! fast, or while a frame was slow, can arrive in one frame as "Rent", Enter, Ctrl+K: the palette
//! would open first and the ledger's name would be lost. So a frame's keys end where typing turns
//! into a chord, or a Ctrl chord turns back into typing; the rest wait for the next frame.
//!
//! Enter and Tab act alone in a frame for the same reason: a form moves the keyboard on before the
//! field has drawn, so "Pune" and Enter in one frame put the end of the name in the next field.
//!
//! While a form is being saved ([`crate::worker::ApiWorker::save`]) keys and text wait too (round
//! s111). The answer to a save fills the form from the books or closes it, so what was typed in
//! between was replaced or lost; now it goes to the form as the save left it, as if the save had
//! taken no time. A click is not kept: what is under the mouse may have moved, so it does nothing
//! and can be made again.

use std::collections::VecDeque;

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

/// Drops the letter that Alt with a letter also sends as text. Alt+U is a key of its own whether
/// or not a screen reads it, and a field with the keyboard typed the "u" as well.
///
/// Not on macOS, where Option with a letter is how accented letters and signs are typed: there
/// only a chord something takes loses its letter ([`crate::keymap::take_press`]).
fn drop_alt_letters(events: &mut Vec<Event>) {
    if cfg!(target_os = "macos") {
        return;
    }
    let mut after_alt = false;
    events.retain(|event| {
        let letter = std::mem::take(&mut after_alt) && matches!(event, Event::Text(_));
        after_alt = matches!(
            event,
            Event::Key { pressed: true, modifiers, .. }
                if modifiers.alt && !modifiers.ctrl && !modifiers.command
        );
        !letter
    });
}

/// The frames typing waits at most for the palette's query box, so it is never held for good.
const MOST_FRAMES: u8 = 8;

/// The keys waiting for the next frame.
#[derive(Debug, Default)]
pub(super) struct Burst {
    waiting: Vec<Event>,
    waited: u8,
    /// The keys of each frame since a save began.
    held: VecDeque<Vec<Event>>,
    /// A save ran when the last frame began.
    saving: bool,
}

impl Burst {
    /// Ends this frame's events where the rule says, and puts first what waited from the last one.
    /// Call before anything reads keys. `saving` is whether a form is being saved
    /// ([`crate::worker::ApiWorker::is_saving`]).
    pub(super) fn begin(&mut self, ctx: &Context, saving: bool) {
        // The first frame after a save is the one that shows its answer.
        let hold = std::mem::replace(&mut self.saving, saving) || saving;
        if hold || !self.held.is_empty() {
            self.hold(ctx, hold);
        }
        if hold {
            ctx.request_repaint();
            return;
        }
        ctx.input_mut(|i| {
            drop_alt_letters(&mut i.events);
            let mut events = std::mem::take(&mut self.waiting);
            events.append(&mut i.events);
            self.waiting = events.split_off(cut(&events));
            i.events = events;
        });
        if !self.waiting.is_empty() || !self.held.is_empty() {
            ctx.request_repaint();
        }
    }

    /// Puts this frame's keys last among those held. While a save runs nothing takes a click;
    /// after it the keys held come back a frame at a time, as they were pressed, so a chord that
    /// opens a form still comes before what is typed in it.
    fn hold(&mut self, ctx: &Context, saving: bool) {
        ctx.input_mut(|i| {
            let (keys, mut other): (Vec<Event>, Vec<Event>) = std::mem::take(&mut i.events)
                .into_iter()
                .partition(is_keyboard);
            if !keys.is_empty() {
                self.held.push_back(keys);
            }
            if saving {
                other.retain(|e| !matches!(e, Event::PointerButton { pressed: true, .. }));
            } else if self.waiting.is_empty()
                && let Some(next) = self.held.pop_front()
            {
                other.extend(next);
            }
            i.events = other;
        });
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

/// Whether an event comes from the keyboard, or stands for one (a paste, a screen reader).
fn is_keyboard(event: &Event) -> bool {
    is_text(event)
        || matches!(
            event,
            Event::Key { .. } | Event::Copy | Event::Cut | Event::AccessKitActionRequest(_)
        )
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

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Modifiers;

    fn press(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    // derived: Alt+U is a key of its own, so its letter goes; "u" typed plainly and text after
    // Ctrl+Alt (AltGr on some keyboards) stay. On macOS Option types letters, so all stay.
    #[test]
    fn the_letter_of_an_alt_chord_is_not_typed() {
        let text = || Event::Text("u".to_owned());
        let alt = press(Key::U, Modifiers::ALT);
        let plain = press(Key::U, Modifiers::NONE);
        let alt_gr = press(Key::U, Modifiers::ALT | Modifiers::CTRL);
        let mut events = vec![
            alt.clone(),
            text(),
            plain.clone(),
            text(),
            alt_gr.clone(),
            text(),
        ];
        let kept = events.clone();
        drop_alt_letters(&mut events);
        if cfg!(target_os = "macos") {
            assert_eq!(events, kept);
        } else {
            assert_eq!(events, vec![alt, plain, text(), alt_gr, text()]);
        }
    }
}
