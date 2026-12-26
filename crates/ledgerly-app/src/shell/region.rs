//! The regions of the window and the key that moves between them (UX review F-13).
//!
//! The screen's content comes first, then the sidebar, then the top bar. Tab with nothing focused
//! starts in the content; Ctrl+Shift+F6 ([`Action::NextRegion`]) goes to the next region and, from
//! the last one, back to the control the content was left at.

use egui::{Context, FocusDirection, Id, Key, Modifiers, Rect};

use super::{Shell, in_area};
use crate::keymap::Action;
use crate::ui::sideways::{self, Side};

/// A part of the window the keyboard can be in. The key bar has nothing to focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Region {
    /// The screen.
    Content,
    /// The sidebar.
    Sidebar,
    /// The top bar.
    TopBar,
}

/// Where the regions were last drawn, and what the content was left at.
#[derive(Debug, Default)]
pub(super) struct Regions {
    /// The sidebar's place.
    pub(super) sidebar: Option<Rect>,
    /// The top bar's place.
    pub(super) top_bar: Option<Rect>,
    /// The control the region key left in the content, if one had the keyboard.
    left: Option<Id>,
    /// The region that takes the keyboard this frame.
    wanted: Option<Region>,
}

impl Regions {
    /// The region the focused widget is in, if a widget of one of them has the keyboard.
    fn focused(&self, ctx: &Context) -> Option<Region> {
        let id = ctx.memory(egui::Memory::focused)?;
        let response = ctx.read_response(id)?;
        let within = |area: Option<Rect>| area.is_some_and(|a| in_area(a, &response));
        if within(self.sidebar) {
            Some(Region::Sidebar)
        } else if within(self.top_bar) {
            Some(Region::TopBar)
        } else {
            Some(Region::Content)
        }
    }

    /// Gives the keyboard to the first control of `region` when it is the wanted one. Called just
    /// before the region is drawn: egui then focuses the first widget that can take it.
    pub(super) fn enter(&mut self, ctx: &Context, region: Region) {
        if self.wanted != Some(region) {
            return;
        }
        self.wanted = None;
        ctx.memory_mut(|m| {
            m.stop_text_input();
            m.move_focus(FocusDirection::Next);
        });
    }

    /// Keeps the keys that work a focused control of the sidebar or the top bar from the screen
    /// behind it, so Enter on a sidebar row does not also open the row under the screen's cursor.
    pub(super) fn keep_keys(&self, ctx: &Context) {
        if !matches!(self.focused(ctx), Some(Region::Sidebar | Region::TopBar)) {
            return;
        }
        ctx.input_mut(|i| {
            for key in [
                Key::Enter,
                Key::Space,
                Key::ArrowUp,
                Key::ArrowDown,
                Key::ArrowLeft,
                Key::ArrowRight,
            ] {
                let _used = i.consume_key(Modifiers::NONE, key);
            }
        });
    }
}

impl Shell {
    /// Reads the region key and a Tab pressed with nothing focused, before anything draws.
    pub(super) fn region_keys(&mut self, ctx: &Context) {
        if self.palette.is_open()
            || self.voucher_question.is_some()
            || self.credit_question.is_some()
        {
            return;
        }
        for (action, side) in [
            (Action::ScrollLeft, Side::Left),
            (Action::ScrollRight, Side::Right),
        ] {
            if ctx.input_mut(|i| self.keymap.consume_action(i, action)) {
                sideways::ask(ctx, side);
            }
        }
        if ctx.input_mut(|i| self.keymap.consume_action(i, Action::NextRegion)) {
            match self.regions.focused(ctx) {
                Some(Region::Content) | None => {
                    self.regions.left = ctx.memory(egui::Memory::focused);
                    self.regions.wanted = Some(Region::Sidebar);
                }
                Some(Region::Sidebar) => self.regions.wanted = Some(Region::TopBar),
                Some(Region::TopBar) => {
                    let left = self.regions.left.take();
                    ctx.memory_mut(|m| match left {
                        Some(id) => m.request_focus(id),
                        // A screen worked by its row cursor had no control focused.
                        None => m.stop_text_input(),
                    });
                }
            }
            return;
        }
        let tab = ctx.input(|i| i.key_pressed(Key::Tab) && !i.modifiers.any());
        if tab && ctx.memory(|m| m.focused().is_none()) {
            // egui would give it to the first control drawn, the top bar's.
            ctx.memory_mut(|m| m.move_focus(FocusDirection::None));
            self.regions.wanted = Some(Region::Content);
        }
    }
}
