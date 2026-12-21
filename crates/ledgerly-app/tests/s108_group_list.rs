//! Round s108: group companies are listed beside the companies, from the same data folder.
//!
//! provenance: derived; the rule is ours (a group is a `*.ledgerly-group` file in the folder the
//! company list reads), checked on files written by hand.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code: rule B2 lets tests unwrap"
)]

use ledgerly_app::recent::group_list;
use time::macros::date;

#[test]
fn groups_in_the_data_folder_are_listed_a_to_z_and_a_bad_file_is_marked() {
    // derived: three files with the group extension and one company file; names sort without
    // regard to case (beta before Gamma), the company file is not a group, and a file that is not
    // JSON is listed by its file name as not readable.
    let dir = tempfile::tempdir().unwrap();
    let member = |name: &str| ledgerly_api::GroupMember {
        name: name.to_owned(),
        path: format!("/{name}.ledgerly").into(),
    };
    let group = |name: &str| ledgerly_api::GroupCompany {
        name: name.to_owned(),
        members: vec![member("A"), member("B")],
        from: date!(2026 - 04 - 01),
    };
    group("Gamma Group")
        .save(&dir.path().join("gamma.ledgerly-group"))
        .unwrap();
    group("beta group")
        .save(&dir.path().join("beta.ledgerly-group"))
        .unwrap();
    let write = |file: &str, text: &str| std::fs::write(dir.path().join(file), text).unwrap();
    write("broken.ledgerly-group", "not json");
    write("books.ledgerly", "");
    let listed = group_list(Some(dir.path()));
    let names: Vec<&str> = listed.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(names, ["beta group", "broken", "Gamma Group"]);
    let readable: Vec<bool> = listed.iter().map(|g| g.readable).collect();
    assert_eq!(readable, [true, false, true]);
    assert!(listed[0].detail.contains("A, B"));
    assert_eq!(
        group_list(None),
        [] as [ledgerly_app::recent::GroupListing; 0]
    );
}
