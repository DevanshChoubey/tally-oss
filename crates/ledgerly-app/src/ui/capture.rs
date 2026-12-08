//! Helpers for the capture harness (`examples/ui_snapshots.rs`).

/// Parks the pointer off the window for this frame: nothing under it is hovered, so a hover
/// state left by the real pointer (or by an earlier shot's click) never reaches a capture.
pub fn park_pointer(raw: &mut egui::RawInput) {
    raw.events.insert(0, egui::Event::PointerGone);
}

/// A widget the capture harness can click by name: its accessible name (the label a screen reader
/// is told, `AccessKit`'s) and where it is on screen, in points.
#[derive(Clone, Debug, PartialEq)]
pub struct NamedRect {
    /// The widget's accessible name.
    pub name: String,
    /// The widget's clickable area.
    pub rect: egui::Rect,
}

/// Why [`find_named`] could not pick one widget.
#[derive(Debug, thiserror::Error, PartialEq)]
pub enum FindError {
    /// No widget on screen has this accessible name. `known` lists the names that are there.
    #[error("no widget is named {name:?}; the names on screen are {known:?}")]
    NotFound {
        /// The name asked for.
        name: String,
        /// Every name drawn this frame, sorted.
        known: Vec<String>,
    },
    /// More than one widget has this accessible name, so a click could land on the wrong one.
    #[error("{count} widgets are named {name:?}; the click would be ambiguous")]
    Ambiguous {
        /// The name asked for.
        name: String,
        /// How many widgets carry it.
        count: usize,
    },
}

/// The named widgets drawn in the pass that is running, to be read at its end. Needs
/// [`egui::Context::enable_accesskit`] to have been called: without it no widget has a name and
/// the list is empty.
#[must_use]
pub fn collect_named(ctx: &egui::Context) -> Vec<NamedRect> {
    let widgets: Vec<(egui::Id, egui::Rect, bool)> = ctx.viewport(|viewport| {
        viewport
            .this_pass
            .widgets
            .layers()
            .flat_map(|(_, rects)| rects.iter())
            .map(|w| (w.id, w.interact_rect, w.enabled))
            .collect()
    });
    widgets
        .into_iter()
        .filter(|(id, rect, enabled)| *enabled && rect.is_positive() && ctx.has_accesskit_node(*id))
        .filter_map(|(id, rect, _)| {
            let name = ctx.accesskit_node_builder(id, |node| node.label().map(str::to_owned))??;
            Some(NamedRect { name, rect })
        })
        .collect()
}

/// The point near the left end, at the vertical middle, of the one widget named `name`: for a
/// widget whose middle another popup covers.
///
/// # Errors
/// As [`find_named`].
pub fn find_named_start(rects: &[NamedRect], name: &str) -> Result<egui::Pos2, FindError> {
    // The widget's own middle, then moved to its left end.
    let middle = find_named(rects, name)?;
    let width = rects
        .iter()
        .find(|r| r.name == name)
        .map_or(0.0, |r| r.rect.width());
    let inset = START_INSET.min(width / 2.0);
    Ok(egui::pos2(middle.x - width / 2.0 + inset, middle.y))
}

/// Points from a widget's left edge that [`find_named_start`] aims at.
const START_INSET: f32 = 12.0;

/// The point at the middle of the one widget named `name`.
///
/// # Errors
/// [`FindError::NotFound`] when none has that name and [`FindError::Ambiguous`] when several do.
pub fn find_named(rects: &[NamedRect], name: &str) -> Result<egui::Pos2, FindError> {
    one_named(rects.iter(), name).map(|r| r.rect.center())
}

/// The point at the middle of the one option named `option` inside the one list named `list`:
/// for a form whose lists share their option names (two lists of "No" and "Yes"). A list is a
/// group the screen names for screen readers (a radio group under its caption), and an option is
/// in it when its middle is inside the group's area.
///
/// # Errors
/// [`FindError::NotFound`] or [`FindError::Ambiguous`] for the list as [`find_named`] gives them,
/// and the same for the option among the widgets inside that list.
pub fn find_named_in(
    rects: &[NamedRect],
    list: &str,
    option: &str,
) -> Result<egui::Pos2, FindError> {
    let group = one_named(rects.iter(), list)?;
    one_named(
        rects
            .iter()
            .filter(|r| r.name != list && group.rect.contains(r.rect.center())),
        option,
    )
    .map(|r| r.rect.center())
}

/// The one widget among `rects` named `name`.
fn one_named<'a>(
    rects: impl Iterator<Item = &'a NamedRect> + Clone,
    name: &str,
) -> Result<&'a NamedRect, FindError> {
    let mut hits = rects.clone().filter(|r| r.name == name);
    match (hits.next(), hits.next()) {
        (Some(only), None) => Ok(only),
        (Some(_), Some(_)) => Err(FindError::Ambiguous {
            name: name.to_owned(),
            count: rects.filter(|r| r.name == name).count(),
        }),
        (None, _) => {
            let mut known: Vec<String> = rects.map(|r| r.name.clone()).collect();
            known.sort();
            known.dedup();
            Err(FindError::NotFound {
                name: name.to_owned(),
                known,
            })
        }
    }
}

/// Every piece of text painted so far in the pass that is running, in paint order: what the
/// capture tool checks before it photographs a frame (see
/// [`crate::ui::shown_path::first_local_path`]).
#[must_use]
pub fn painted_text(ctx: &egui::Context) -> Vec<String> {
    let layers: Vec<egui::LayerId> = ctx.memory(|m| m.layer_ids().collect());
    let mut texts = Vec::new();
    ctx.graphics(|graphics| {
        for layer in &layers {
            if let Some(list) = graphics.get(*layer) {
                for clipped in list.all_entries() {
                    push_text(&clipped.shape, &mut texts);
                }
            }
        }
    });
    texts
}

/// The text of `shape` and of the shapes inside it, onto `texts`.
fn push_text(shape: &egui::Shape, texts: &mut Vec<String>) {
    match shape {
        egui::Shape::Text(text) => texts.push(text.galley.text().to_owned()),
        egui::Shape::Vec(shapes) => {
            for inner in shapes {
                push_text(inner, texts);
            }
        }
        egui::Shape::Noop
        | egui::Shape::Circle(_)
        | egui::Shape::Ellipse(_)
        | egui::Shape::LineSegment { .. }
        | egui::Shape::Path(_)
        | egui::Shape::Band(_)
        | egui::Shape::Rect(_)
        | egui::Shape::Mesh(_)
        | egui::Shape::QuadraticBezier(_)
        | egui::Shape::CubicBezier(_)
        | egui::Shape::Callback(_) => {}
    }
}

/// The folder under the capture tool's output where a flow's open dialogs find their files and
/// its save dialogs write: one folder, so a shown path reads back as one real path.
pub const CAPTURE_DOCUMENTS: &str = "documents";

/// What every capture shows for [`CAPTURE_DOCUMENTS`]: the user's documents folder, as the mock
/// names it (`~/Documents/...`), so no image shows where it was taken.
pub const CAPTURE_SHOWN_FOLDER: &str = "~/Documents";

/// What every capture shows for the capture tool's output folder itself (the company files and
/// their backups): the folder the setup wizard names for company files.
pub const CAPTURE_SHOWN_OUT: &str = "~/Documents/Ledgerly";

/// Makes the capture tool's folders show as neutral folders: `out`/[`CAPTURE_DOCUMENTS`] as
/// [`CAPTURE_SHOWN_FOLDER`] and `out` as [`CAPTURE_SHOWN_OUT`], both as given and as the system
/// resolves them (a backup path is often the resolved one).
pub fn show_capture_paths(out: &std::path::Path) {
    let mut outs = vec![out.to_path_buf()];
    if let Ok(real) = std::fs::canonicalize(out)
        && real != out
    {
        outs.push(real);
    }
    for folder in outs {
        crate::ui::shown_path::show_paths_under(
            folder.join(CAPTURE_DOCUMENTS),
            CAPTURE_SHOWN_FOLDER,
        );
        crate::ui::shown_path::show_paths_under(folder, CAPTURE_SHOWN_OUT);
    }
}
