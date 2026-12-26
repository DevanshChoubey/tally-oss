//! Keyboard map (mock `keys.classic` and `keys.standard`): every action with its keys, grouped as
//! the mock groups them.
//!
//! The keys in use are the open company's preset (`Company::keyboard_preset`, round s35), or
//! [`keymap::DEFAULT_PRESET`] when it names none. The tabs choose which preset the map shows; the
//! Save key of the keys in use makes the shown preset the company's (mock `keys.standard`, then
//! `keys.standard-in-use`). The shell and the entry screens follow the company's preset. Keys the mock lists
//! that no [`Action`] exists for (Alt+R, Ctrl+H, Ctrl+J and the list and proposal keys)
//! are not shown: nothing in the app can say what they do. A key one screen handles itself, the
//! same in both presets, is shown as a [`ScreenKeyRow`] under its group when the map lists it:
//! F12, "Reverse charge on a purchase" (S24).

use crate::i18n::Tr;
use egui::{Key, Modifiers, RichText, Ui};

use super::wire;
use crate::keymap::{self, Action, Keymap, PRESET_NAMES};
use crate::screen::KeyHint;
use crate::theme::{SPACE_2, SPACE_3, TEXT_BODY, TEXT_META, Tokens};
use crate::ui::card::card;
use crate::ui::keycap::keycap;
use crate::ui::page_head::page_head;
use crate::ui::tabs::{tab_strip_with_keys, tab_strip_with_keys_width};
use crate::ui::{bold_font, tokens};
use crate::{AppCtx, Screen, ScreenAction};

/// Salt of the id that stores which preset the map shows, as an index into [`PRESET_NAMES`].
const VIEW_SALT: &str = "ledgerly-keymap-view";

/// The tab labels, in the order of [`PRESET_NAMES`].
const TAB_LABELS: [&str; 2] = ["Classic accountant keys", "Standard desktop keys"];

/// The mock's groups, in its order (`design/mock-v2/index.html`, the `KEYMAP` table, lines
/// 1835-1841). Each row is an action and the words the mock gives it.
const MOCK_GROUPS: [(&str, &[(Action, &str)]); 4] = [
    (
        "Go anywhere",
        &[
            (
                Action::OpenPalette,
                "Command palette: jump, search, type an entry",
            ),
            (Action::SwitchPalette, "Switch to, replacing this screen"),
            (Action::Back, "Back one level, never loses a saved voucher"),
            (Action::Help, "This map"),
            (Action::SwitchCompany, "Switch company"),
            (Action::ImportFile, "Import masters or vouchers from a file"),
            (Action::NextRegion, "Next part of the window"),
            (Action::ScrollLeft, "Wide table: columns on the left"),
            (Action::ScrollRight, "Wide table: columns on the right"),
        ],
    ),
    (
        "Vouchers",
        &[
            (Action::NewSales, "Sales"),
            (Action::NewPurchase, "Purchase"),
            (Action::NewCreditNote, "Credit note"),
            (Action::NewDebitNote, "Debit note"),
            (Action::NewPayment, "Payment"),
            (Action::NewReceipt, "Receipt"),
            (Action::NewContra, "Contra"),
            (Action::NewJournal, "Journal"),
            (Action::NewStockJournal, "Stock journal"),
            (Action::NewDeliveryNote, "Delivery note"),
            (Action::NewReceiptNote, "Receipt note"),
            (Action::NewRejectionIn, "Rejection in"),
            (Action::NewRejectionOut, "Rejection out"),
            (Action::NewPhysicalStock, "Physical stock"),
            (Action::NewSalesOrder, "Sales order"),
            (Action::NewPurchaseOrder, "Purchase order"),
            (Action::OtherVouchers, "Other vouchers"),
        ],
    ),
    (
        "Inside a voucher",
        &[
            (Action::Save, "Save"),
            (Action::CreateMaster, "Create a master from the field"),
            (Action::AlterMaster, "Alter the master in the field"),
            (Action::DeleteLine, "Delete line"),
            (Action::ChangePeriod, "Change date or period"),
        ],
    ),
    (
        "Reports",
        &[
            (Action::ToggleDetail, "Detailed or condensed"),
            (Action::Print, "Print"),
            (Action::Export, "Export"),
            (Action::Email, "Email"),
        ],
    ),
];

/// Keys a screen handles itself, by the mock's group title, with the words the mock gives them.
/// They are the same in both presets (the mock's classic and standard columns agree).
const SCREEN_KEYS: [(&str, &[(&str, &str)]); 1] = [(
    "Inside a voucher",
    &[("F12", "Reverse charge on a purchase")],
)];

/// The size of a card title (`h3`, `--t-h3:14px`, index.html:24).
const TEXT_H3: f32 = 14.0;

/// The note under the tabs for the classic preset, as the mock words it.
const CLASSIC_NOTE: &str = "Classic keeps the function keys accountants already use: F8 sales, F5 payment, Ctrl+A save, Enter to move on.";

/// The note under the tabs for the standard preset, as the mock words it.
const STANDARD_NOTE: &str =
    "Standard uses common desktop shortcuts such as Ctrl+S. Function keys still work as aliases.";

/// One row of the map: an action and the words the map shows for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyRow {
    /// The action the row shows.
    pub action: Action,
    /// The words for the action on this map.
    pub label: &'static str,
}

/// A row for a key one screen handles itself rather than the keymap: its keys and words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenKeyRow {
    /// The key as the key bar writes it, such as `F12`.
    pub keys: &'static str,
    /// The words for what it does.
    pub label: &'static str,
}

/// One card of the map: a title and its rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyGroup {
    /// The card's heading.
    pub title: &'static str,
    /// The rows, in order.
    pub rows: Vec<KeyRow>,
    /// Keys a screen handles itself, drawn after [`Self::rows`].
    pub screen_keys: Vec<ScreenKeyRow>,
}

/// The map's layout: the mock's groups, then an "Other actions" group for every remaining
/// [`Action`], so each action appears exactly once.
#[must_use]
pub fn layout() -> Vec<KeyGroup> {
    let mut groups: Vec<KeyGroup> = MOCK_GROUPS
        .iter()
        .map(|&(title, rows)| KeyGroup {
            title,
            rows: rows
                .iter()
                .map(|&(action, label)| KeyRow { action, label })
                .collect(),
            screen_keys: SCREEN_KEYS
                .iter()
                .filter(|(group, _)| *group == title)
                .flat_map(|(_, keys)| keys.iter())
                .map(|&(keys, label)| ScreenKeyRow { keys, label })
                .collect(),
        })
        .collect();
    let placed: Vec<Action> = groups
        .iter()
        .flat_map(|group| group.rows.iter().map(|row| row.action))
        .collect();
    let rest: Vec<KeyRow> = Action::ALL
        .iter()
        .copied()
        .filter(|action| !placed.contains(action))
        .map(|action| KeyRow {
            action,
            label: action.label(),
        })
        .collect();
    if !rest.is_empty() {
        groups.push(KeyGroup {
            title: "Other actions",
            rows: rest,
            screen_keys: Vec::new(),
        });
    }
    groups
}

/// The tab label of a preset name, or a plain fallback for a name that is not a preset.
fn tab_label(name: &str) -> &'static str {
    PRESET_NAMES
        .iter()
        .position(|preset| *preset == name)
        .and_then(|i| TAB_LABELS.get(i).copied())
        .unwrap_or("this preset")
}

/// Draws the keys of one action: a keycap per chord, or "No key yet" when it has none.
fn chord_keys(ui: &mut Ui, keymap: &Keymap, action: Action) {
    let chords = keymap.chords(action);
    if chords.is_empty() {
        let t = tokens(ui);
        ui.label(
            RichText::new(crate::i18n::t("keymap.no_key"))
                .size(TEXT_META)
                .color(t.text_3),
        );
        return;
    }
    for chord in chords {
        keycap(ui, &chord.to_string());
    }
}

/// Width of the keys column inside a card, in points: room for two keycaps such as
/// `Ctrl+Shift+S` and `F8` side by side. Wider chords wrap onto a second line.
const KEYS_WIDTH: f32 = 120.0;

/// Draws one card: its heading, then a row per action with its keys and words. The card fills its
/// column and the words wrap, so a long label never widens the card past the column.
fn group_ui(ui: &mut Ui, group: &KeyGroup, keymap: &Keymap, t: &Tokens) {
    ui.set_width(ui.available_width());
    let heading = bold_font(ui, TEXT_H3);
    ui.label(
        RichText::new(crate::i18n::lit(group.title))
            .font(heading)
            .color(t.text),
    );
    ui.add_space(SPACE_2);
    for row in &group.rows {
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(KEYS_WIDTH, 0.0),
                egui::Layout::left_to_right(egui::Align::Min).with_main_wrap(true),
                |ui| {
                    ui.set_width(KEYS_WIDTH);
                    chord_keys(ui, keymap, row.action);
                },
            );
            ui.add_space(SPACE_3);
            crate::ui::para(ui, &crate::i18n::lit(row.label), TEXT_BODY, t.text);
        });
        ui.add_space(SPACE_2);
    }
    for row in &group.screen_keys {
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(KEYS_WIDTH, 0.0),
                egui::Layout::left_to_right(egui::Align::Min).with_main_wrap(true),
                |ui| {
                    ui.set_width(KEYS_WIDTH);
                    keycap(ui, row.keys);
                },
            );
            ui.add_space(SPACE_3);
            crate::ui::para(ui, &crate::i18n::lit(row.label), TEXT_BODY, t.text);
        });
        ui.add_space(SPACE_2);
    }
}

/// The Keyboard map screen (mock `keys`). It shows the keys in use, and a preset for reference.
#[derive(Debug, Default)]
pub struct KeymapScreen {
    /// The card rectangles of the last frame, in drawing order.
    cards: Vec<egui::Rect>,
    /// The company's preset being stored, while the engine works.
    saving: Option<crate::worker::Ticket<Result<(), String>>>,
    /// What the last store said.
    notice: Option<String>,
    /// The key that uses the shown preset, when it is not the one in use.
    use_key: Option<String>,
}

impl KeymapScreen {
    /// The card rectangles of the last frame, in the order of [`layout`]. Empty before the first
    /// frame.
    #[must_use]
    pub fn card_rects(&self) -> &[egui::Rect] {
        &self.cards
    }
}

impl KeymapScreen {
    /// The line naming the keys in use; reads the Save key of those keys, which makes the shown
    /// preset the open company's, and collects the engine's answer.
    fn in_use(&mut self, ui: &Ui, ctx: &AppCtx, shown_name: &str) -> String {
        self.collect();
        self.use_key = None;
        let Some(books) = ctx.books.as_ref() else {
            return ctx.tr.t("keymap.no_company");
        };
        let now = keymap::company_preset(&books.company);
        let mut line = ctx.tr.tf(
            "keymap.in_use",
            &[("now", &crate::i18n::lit(tab_label(now)))],
        );
        if now != shown_name
            && let Ok(in_use) = keymap::preset(now)
        {
            self.use_key = in_use.shortcut_label(Action::Save);
            if let Some(key) = &self.use_key {
                line.push(' ');
                line.push_str(&ctx.tr.tf("keymap.use_hint", &[("key", key)]));
            }
            let pressed = ui
                .ctx()
                .input_mut(|i| in_use.consume_action(i, Action::Save));
            if pressed
                && self.saving.is_none()
                && let Some(worker) = ctx.api.as_ref()
            {
                let opened = books.company.clone();
                let mut company = opened.clone();
                company.keyboard_preset = Some(shown_name.to_owned());
                self.saving =
                    Some(
                        worker.save(move |api| match api.alter_company_from(&opened, &company) {
                            Ok(ledgerly_core::Outcome::Value(())) => {
                                crate::shell::submit::note_changed();
                                Ok(())
                            }
                            Ok(ledgerly_core::Outcome::Unsupported(u)) => Err(u.reason),
                            Err(e) => Err(e.to_string()),
                        }),
                    );
            }
        }
        if let Some(notice) = &self.notice {
            line.push(' ');
            line.push_str(notice);
        }
        line
    }

    fn collect(&mut self) {
        let Some(ticket) = self.saving.as_mut() else {
            return;
        };
        self.notice = Some(match ticket.poll() {
            crate::worker::Poll::Pending => return,
            crate::worker::Poll::Ready(Ok(())) => crate::i18n::t("keymap.saved"),
            crate::worker::Poll::Ready(Err(why)) => why,
            crate::worker::Poll::Taken | crate::worker::Poll::Lost => {
                crate::i18n::t("company.save_lost")
            }
        });
        self.saving = None;
    }
}

impl Screen for KeymapScreen {
    fn title(&self, tr: &Tr) -> String {
        tr.t("sidebar.keymap")
    }

    fn subtitle(&self, tr: &Tr) -> Option<String> {
        Some(tr.t("keymap.subtitle"))
    }

    fn keys(&self, tr: &Tr) -> Vec<KeyHint> {
        let mut hints = vec![
            KeyHint::new("1", tr.t("keymap.classic")),
            KeyHint::new("2", tr.t("keymap.standard")),
        ];
        if let Some(key) = &self.use_key {
            hints.push(KeyHint::new(key, tr.t("keymap.use_these")));
        }
        hints
    }

    #[allow(
        clippy::too_many_lines,
        reason = "one screen's layout, read top to bottom"
    )]
    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        let id = ui.scope_id().with(VIEW_SALT);
        let t = tokens(ui);
        let mut view: usize = ui.ctx().data(|d| d.get_temp::<usize>(id)).unwrap_or(0);

        let pressed: Option<usize> = ui.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::Num1) {
                Some(0)
            } else if i.consume_key(Modifiers::NONE, Key::Num2) {
                Some(1)
            } else {
                None
            }
        });
        if let Some(index) = pressed {
            view = index;
        }

        let title = self.title(&ctx.tr);
        let subtitle = self.subtitle(&ctx.tr);
        // index.html:1845: the two presets are tabs at the right of the head, each with its key,
        // and no rule under them.
        let tab_names = [
            crate::i18n::lit(TAB_LABELS[0]),
            crate::i18n::lit(TAB_LABELS[1]),
        ];
        let items = [(tab_names[0].as_str(), "1"), (tab_names[1].as_str(), "2")];
        let mut clicked = None;
        page_head(ui, &title, subtitle.as_deref(), |ui| {
            let size = egui::vec2(tab_strip_with_keys_width(ui, &items), ui.available_height());
            clicked = ui
                .allocate_ui_with_layout(
                    size,
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| tab_strip_with_keys(ui, &items, Some(view)).clicked,
                )
                .inner;
        });
        if let Some(clicked) = clicked {
            view = clicked;
        }
        ui.ctx().data_mut(|d| d.insert_temp(id, view));

        let shown_name = PRESET_NAMES
            .get(view)
            .copied()
            .unwrap_or(keymap::DEFAULT_PRESET);
        let shown = match keymap::preset(shown_name) {
            Ok(keymap) => keymap,
            Err(error) => {
                ui.label(wire::unsupported_message(
                    "the keyboard map",
                    &error.to_string(),
                ));
                return ScreenAction::Stay;
            }
        };
        let note = crate::i18n::lit(if shown_name == keymap::DEFAULT_PRESET {
            CLASSIC_NOTE
        } else {
            STANDARD_NOTE
        });
        // `p.meta` (index.html:1846): 12 point, the tertiary colour.
        crate::ui::para(ui, &note, TEXT_META, t.text_3);
        let in_use_line = self.in_use(ui, ctx, shown_name);
        ui.label(RichText::new(in_use_line).size(TEXT_META).color(t.text_3));
        ui.add_space(SPACE_3);

        let groups = layout();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut rects = vec![egui::Rect::NOTHING; groups.len()];
                ui.columns(3, |cols| {
                    for (i, group) in groups.iter().enumerate() {
                        if let Some(col) = cols.get_mut(i % 3) {
                            let drawn = card(col, |ui| group_ui(ui, group, &shown, &t));
                            if let Some(slot) = rects.get_mut(i) {
                                *slot = drawn.response.rect;
                            }
                            col.add_space(SPACE_3);
                        }
                    }
                });
                self.cards = rects;
            });
        ScreenAction::Stay
    }
}
