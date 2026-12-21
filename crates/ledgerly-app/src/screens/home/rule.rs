//! "Adjust rule" from the comparison of a possible double payment: rule D-02's own settings
//! (round s32, mock `home.adjust-rule`, `adjustRuleDialog()` in `design/mock-v2/index.html`).
//! Rule D-02 is Ledgerly's own rule, so the mock is its only source. The settings are read and
//! stored through [`ledgerly_api::Api::duplicate_rule`] and
//! [`ledgerly_api::Api::set_duplicate_rule`]; this file holds the dialog's state and draws it.

use egui::{Area, Frame, Margin, Order, RichText, Sense, Stroke, Ui, pos2};
use ledgerly_api::{DuplicateRule, MAX_DUPLICATE_WINDOW};

use crate::i18n::Tr;
use crate::theme::{self, RADIUS_L, SPACE_3, TEXT_BODY, TEXT_META, border_width};
use crate::ui::button::{ButtonKind, button, button_icon};
use crate::ui::icon::{self, Icon};
use crate::ui::{bold_font, kind, para, tokens};

/// Width of the dialog (`style="width:520px"`).
const DIALOG_WIDTH: f32 = 520.0;
/// Distance from the window's top to the dialog (`.scrim{padding-top:72px}`).
const DIALOG_TOP: f32 = 72.0;

/// The rule dialog's fields while it is open.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct RuleDialog {
    /// Whether the stored settings have arrived; the fields are empty until then.
    pub(super) loaded: bool,
    /// The stored settings as they arrived.
    pub(super) opened: DuplicateRule,
    /// "Days apart, at most", as typed.
    pub(super) days: String,
    /// "Narration must match": Yes or No.
    pub(super) narration: bool,
    /// Why the last Save was refused, shown under the fields.
    pub(super) error: Option<String>,
}

impl RuleDialog {
    /// Fills the fields from the stored `rule`.
    pub(super) fn load(&mut self, rule: DuplicateRule) {
        self.loaded = true;
        self.opened = rule;
        self.days = rule.window_days.to_string();
        self.narration = rule.match_narration;
        self.error = None;
    }

    /// The rule the fields describe, or `None` when the days are not a whole number from 1 to
    /// [`MAX_DUPLICATE_WINDOW`] (the mock's "1 to 366.").
    pub(super) fn rule(&self) -> Option<DuplicateRule> {
        let days = self.days.trim().parse::<u16>().ok()?;
        (1..=MAX_DUPLICATE_WINDOW)
            .contains(&days)
            .then_some(DuplicateRule {
                window_days: days,
                match_narration: self.narration,
            })
    }
}

/// "30 days", or "1 day".
pub(super) fn window_words(days: u16, tr: &Tr) -> String {
    tr.tf(
        if days == 1 {
            "home.rule.days_one"
        } else {
            "home.rule.days_many"
        },
        &[("days", &days.to_string())],
    )
}

/// The toast after a save: "Rule D-02 saved: within 30 days, narration must match."
pub(super) fn saved_words(rule: DuplicateRule, tr: &Tr) -> String {
    tr.tf(
        if rule.match_narration {
            "home.rule.saved_match"
        } else {
            "home.rule.saved_any"
        },
        &[("window", &window_words(rule.window_days, tr))],
    )
}

/// What the user did in the rule dialog this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RuleChoice {
    /// Nothing yet.
    None,
    /// "Save" (Ctrl+A).
    Save,
    /// "Back" (Esc), or a click on the scrim: back to the comparison.
    Back,
}

/// Draws the rule dialog over a scrim.
#[allow(clippy::float_arithmetic, reason = "placing the dialog")]
pub(super) fn draw(ui: &Ui, dialog: &mut RuleDialog, tr: &Tr) -> RuleChoice {
    let ctx = ui.ctx().clone();
    let screen = ctx.content_rect();
    let k = kind(ui);
    let t = tokens(ui);
    let scrim_clicked = Area::new(ui.scope_id().with("home-rule-scrim"))
        .order(Order::Middle)
        .fixed_pos(screen.min)
        .show(&ctx, |ui| {
            let (rect, response) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(rect, 0.0, theme::scrim(k));
            response.clicked()
        })
        .inner;
    let width = DIALOG_WIDTH.min(screen.width() - 2.0 * SPACE_3);
    let left = screen.center().x - width / 2.0;
    let mut choice = RuleChoice::None;
    Area::new(ui.scope_id().with("home-rule-dialog"))
        .order(Order::Foreground)
        .fixed_pos(pos2(left, screen.top() + DIALOG_TOP))
        .show(&ctx, |ui| {
            Frame::new()
                .fill(t.surface)
                .stroke(Stroke::new(border_width(k), t.border_strong))
                .corner_radius(RADIUS_L)
                .shadow(theme::shadow_2(k))
                .inner_margin(Margin::same(16))
                .show(ui, |ui| {
                    ui.set_width(width - 32.0);
                    choice = fields(ui, dialog, tr);
                });
        });
    if choice == RuleChoice::None && scrim_clicked {
        choice = RuleChoice::Back;
    }
    choice
}

/// The dialog's heading, fields and buttons.
fn fields(ui: &mut Ui, dialog: &mut RuleDialog, tr: &Tr) -> RuleChoice {
    let t = tokens(ui);
    let mut choice = RuleChoice::None;
    ui.horizontal(|ui| {
        // The mock's `ic('edit')`: the icon set has no pencil, so the settings icon stands in.
        icon::icon(ui, Icon::Sliders, t.text);
        ui.label(
            RichText::new(tr.t("home.rule.title"))
                .font(bold_font(ui, 16.0))
                .color(t.text),
        );
    });
    ui.add_space(4.0);
    para(ui, &tr.t("home.rule.intro"), TEXT_BODY, t.text_2);
    ui.add_space(12.0);
    let days_label = tr.t("home.rule.days");
    para(ui, &days_label, TEXT_META, t.text_2);
    crate::ui::a11y::text_edit(
        ui,
        &days_label,
        crate::ui::form::line(&mut dialog.days).desired_width(80.0),
    );
    para(ui, &tr.t("home.rule.days_meta"), TEXT_META, t.text_3);
    ui.add_space(10.0);
    para(ui, &tr.t("home.rule.narration"), TEXT_META, t.text_2);
    ui.horizontal(|ui| {
        for (on, key) in [(true, "home.rule.yes"), (false, "home.rule.no")] {
            let kind = if dialog.narration == on {
                ButtonKind::Primary
            } else {
                ButtonKind::Secondary
            };
            if button(ui, &tr.t(key), None, kind).clicked() {
                dialog.narration = on;
            }
        }
    });
    para(ui, &tr.t("home.rule.narration_meta"), TEXT_META, t.text_3);
    if let Some(error) = &dialog.error {
        ui.add_space(6.0);
        para(ui, error, TEXT_META, t.bad);
    }
    ui.add_space(10.0);
    para(ui, &tr.t("home.rule.stored"), TEXT_META, t.text_3);
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        // Right to left: the mock's `.actions` sit at the right, Save then Back.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if button(
                ui,
                &tr.t("home.rule.back"),
                Some("Esc"),
                ButtonKind::Secondary,
            )
            .clicked()
            {
                choice = RuleChoice::Back;
            }
            if button_icon(
                ui,
                None,
                &tr.t("home.rule.save"),
                Some("Ctrl+A"),
                ButtonKind::Primary,
            )
            .clicked()
            {
                choice = RuleChoice::Save;
            }
        });
    });
    choice
}
