//! Button with its key inside (`.btn` in the mock): the label, then the key as a keycap, such as
//! "Save" followed by `Ctrl+A`. Every button can be used with the mouse, labelled in words.

use egui::{
    Align2, Color32, FontId, Painter, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2,
    pos2,
};

use super::a11y;
use super::icon::{self, ICON_SIZE, Icon};
use super::{keycap, kind, tokens};
use crate::theme::{RADIUS_S, TEXT_BODY, Tokens, border_width};

/// The three button roles in the mock: the main action, a plain action and a destructive one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    /// The primary action of a screen: accent fill.
    Primary,
    /// Any other action: surface with a strong border.
    Secondary,
    /// A destructive action such as delete or reject: red text and border.
    Danger,
}

/// Height of a button, in points.
const HEIGHT: f32 = 32.0;

/// The height of every button, for laying out rows of them.
pub const BUTTON_HEIGHT: f32 = HEIGHT;
/// Horizontal padding inside a button.
const PAD_X: f32 = 12.0;
/// Space between the label and its key.
const GAP: f32 = 8.0;

/// Fill, edge and label colours of a button. Disabled buttons are sunken with muted text.
#[must_use]
pub fn colors(
    kind_of: ButtonKind,
    enabled: bool,
    hovered: bool,
    t: &Tokens,
) -> (Color32, Color32, Color32) {
    if !enabled {
        return (t.sunken, t.border, t.text_3);
    }
    match kind_of {
        ButtonKind::Primary => (t.accent, t.accent, t.on_accent),
        ButtonKind::Secondary => {
            let fill = if hovered { t.hover } else { t.surface };
            (fill, t.border_strong, t.text)
        }
        ButtonKind::Danger => (t.surface, t.bad, t.bad),
    }
}

/// The painter a button draws with. A disabled `Ui` fades everything to egui's `disabled_alpha`;
/// the mock draws a disabled button in its own tokens at full opacity (index.html:131
/// `.btn[disabled]{opacity:1}`), so for a disabled button the fade is undone.
fn full_opacity(ui: &Ui, enabled: bool) -> Painter {
    let mut painter = ui.painter().clone();
    if !enabled {
        let alpha = ui.visuals().disabled_alpha();
        if alpha > 0.0 {
            #[expect(clippy::float_arithmetic, reason = "undoing one opacity factor")]
            let restored = (ui.opacity() / alpha).min(1.0);
            painter.set_opacity(restored);
        }
    }
    painter
}

/// Draws a button reading `label`, with `key` (such as `Ctrl+A`) as a keycap at its right end.
/// Pass `None` for a button without a key. Disabled when the surrounding `Ui` is disabled.
pub fn button(ui: &mut Ui, label: &str, key: Option<&str>, kind_of: ButtonKind) -> Response {
    button_icon(ui, None, label, key, kind_of)
}

/// The width [`button`] gives a button reading `label` with `key`, so a row of buttons can be
/// laid out before it is drawn.
#[must_use]
#[expect(clippy::float_arithmetic, reason = "layout in points")]
pub fn button_width(ui: &Ui, label: &str, key: Option<&str>) -> f32 {
    let text_w = ui
        .painter()
        .layout_no_wrap(
            label.to_owned(),
            FontId::proportional(TEXT_BODY),
            Color32::WHITE,
        )
        .size()
        .x;
    let key_w = key.map_or(0.0, |k| GAP + keycap::width(ui, k));
    2.0 * PAD_X + text_w + key_w
}

/// Draws a button like [`button`], with `which` first when given (`.btn` with an icon: the icon,
/// 8 points, the label).
pub fn button_icon(
    ui: &mut Ui,
    which: Option<Icon>,
    label: &str,
    key: Option<&str>,
    kind_of: ButtonKind,
) -> Response {
    let t = tokens(ui);
    let bw = border_width(kind(ui));
    let enabled = ui.is_enabled();
    let font = FontId::proportional(TEXT_BODY);
    let text_w = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE)
        .size()
        .x;
    let key_w = key.map_or(0.0, |k| GAP + keycap::width(ui, k));
    let icon_w = which.map_or(0.0, |_| ICON_SIZE + GAP);
    let width = 2.0 * PAD_X + icon_w + text_w + key_w;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, HEIGHT), Sense::click());
    a11y::name(ui, &response, Role::Button, label);
    let (fill, edge, ink) = colors(kind_of, enabled, response.hovered(), &t);
    let painter = &full_opacity(ui, enabled);
    painter.rect_filled(rect, RADIUS_S, fill);
    painter.rect_stroke(rect, RADIUS_S, Stroke::new(bw, edge), StrokeKind::Inside);
    if let Some(i) = which {
        let r = Rect::from_min_size(
            pos2(rect.min.x + PAD_X, rect.center().y - ICON_SIZE / 2.0),
            Vec2::splat(ICON_SIZE),
        );
        icon::paint(painter, r, i, ink);
    }
    painter.text(
        pos2(rect.min.x + PAD_X + icon_w, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        ink,
    );
    if let Some(k) = key {
        let w = keycap::width(ui, k);
        let top = rect.center().y - keycap::KEYCAP_HEIGHT / 2.0;
        let key_rect = Rect::from_min_size(
            pos2(rect.max.x - PAD_X - w, top),
            Vec2::new(w, keycap::KEYCAP_HEIGHT),
        );
        keycap::paint(painter, key_rect, k, fill, ink, ink);
    }
    a11y::focus_ring(ui, &response, rect);
    a11y::show_focused(&response);
    response
}

/// Styles the combo boxes drawn in `ui` after this call as the secondary button (`.btn`: 32
/// high, a strong border, radius 6, 12 points of padding), so a drop-down that sits in a page
/// head or an empty state looks like the buttons beside it. Call it inside a scope.
pub fn style_combo(ui: &mut Ui) {
    let t = tokens(ui);
    let bw = border_width(kind(ui));
    let style = ui.style_mut();
    style.spacing.interact_size.y = HEIGHT;
    style.spacing.button_padding.x = PAD_X;
    for w in [
        &mut style.visuals.widgets.inactive,
        &mut style.visuals.widgets.hovered,
        &mut style.visuals.widgets.active,
        &mut style.visuals.widgets.open,
    ] {
        w.weak_bg_fill = t.surface;
        w.bg_stroke = Stroke::new(bw, t.border_strong);
        w.fg_stroke.color = t.text;
        w.corner_radius = egui::CornerRadius::same(RADIUS_S);
        w.expansion = 0.0;
    }
}
