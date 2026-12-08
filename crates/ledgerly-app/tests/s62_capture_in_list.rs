#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

//! Round s62: the capture harness clicks an option inside a named list, for a form whose lists
//! share their option names (the TDS role form's specified-person, treaty and surcharge lists all
//! read "Not answered", "No", "Yes"), so the capture `tds.role-specified` can choose "Yes" in the
//! 2023-24 list and nowhere else.
//!
//! derived: a list is a group the screen names for screen readers (an AccessKit radio group named
//! by its caption); egui registers that group's area like a widget's, so the harness reads it with
//! the other named widgets and takes the option whose middle is inside it.

use egui::{Context, Pos2, RawInput, Rect, UiBuilder, Vec2, accesskit::Role};
use ledgerly_app::ui::capture::{FindError, NamedRect, collect_named, find_named, find_named_in};

/// One pass with two lists, "First" and "Second", each holding "No" and "Yes"; a third list
/// named "Second" when `twin_list`, and a second "Yes" inside "First" when `twin_option`.
/// Returns the named widgets and, in order, the rects of First/No, First/Yes, Second/No,
/// Second/Yes.
fn run(twin_list: bool, twin_option: bool) -> (Vec<NamedRect>, Vec<Rect>) {
    let ctx = Context::default();
    ctx.enable_accesskit();
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 600.0))),
        ..RawInput::default()
    };
    let mut named = Vec::new();
    let mut rects = Vec::new();
    // The first pass only lays the widgets out; the second is the one read.
    for _ in 0..2 {
        named.clear();
        rects.clear();
        let output = ctx.run_ui(input.clone(), |ui| {
            ui.set_min_size(Vec2::new(600.0, 600.0));
            let mut lists = vec!["First", "Second"];
            if twin_list {
                lists.push("Second");
            }
            for (i, list) in lists.into_iter().enumerate() {
                ui.label(list);
                let group = UiBuilder::new()
                    .accessibility_role(Role::RadioGroup)
                    .accessibility_label(list);
                ui.scope_builder(group, |ui| {
                    rects.push(ui.button("No").rect);
                    rects.push(ui.button("Yes").rect);
                    if twin_option && i == 0 {
                        let _twin = ui.button("Yes");
                    }
                });
            }
            named = collect_named(ui.ctx());
        });
        output.drop_without_applying_deltas();
    }
    (named, rects)
}

#[test]
fn an_option_is_found_inside_its_list_when_another_list_has_the_same_option() {
    let (named, rects) = run(false, false);
    // The name alone picks no one widget: both lists have "Yes".
    assert_eq!(
        find_named(&named, "Yes"),
        Err(FindError::Ambiguous {
            name: "Yes".to_owned(),
            count: 2
        })
    );
    assert_eq!(
        find_named_in(&named, "Second", "Yes"),
        Ok(rects[3].center())
    );
    assert_eq!(find_named_in(&named, "First", "Yes"), Ok(rects[1].center()));
    assert_eq!(find_named_in(&named, "First", "No"), Ok(rects[0].center()));
}

#[test]
fn a_list_nothing_is_named_is_refused() {
    let (named, _) = run(false, false);
    let Err(FindError::NotFound { name, known }) = find_named_in(&named, "Third", "Yes") else {
        panic!("expected NotFound");
    };
    assert_eq!(name, "Third");
    assert!(known.contains(&"Second".to_owned()), "{known:?}");
}

#[test]
fn a_list_name_two_lists_share_is_refused_as_ambiguous() {
    let (named, _) = run(true, false);
    assert_eq!(
        find_named_in(&named, "Second", "Yes"),
        Err(FindError::Ambiguous {
            name: "Second".to_owned(),
            count: 2
        })
    );
}

#[test]
fn an_option_twice_in_its_list_is_refused_as_ambiguous() {
    let (named, rects) = run(false, true);
    assert_eq!(
        find_named_in(&named, "First", "Yes"),
        Err(FindError::Ambiguous {
            name: "Yes".to_owned(),
            count: 2
        })
    );
    // The other list is not affected.
    assert_eq!(
        find_named_in(&named, "Second", "Yes"),
        Ok(rects[3].center())
    );
}
