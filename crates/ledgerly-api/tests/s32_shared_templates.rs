//! Round s32: mapping templates saved for all companies.
//!
//! Provenance. The product saves a mapping template for All Companies or for This Company:
//! "All Companies: Saves the template in the TallyPrime application folder", "This Company: Saves
//! the template at the company level, allowing access across different computers"
//! (<https://help.tallysolutions.com/getting-started-with-importing-data-into-tallyprime/>, read
//! 2026-12-06); a template is deleted "for either All Companies or This Company"
//! (<https://help.tallysolutions.com/how-to-manage-mapping-templates-for-importing-data/>, read
//! 2026-12-06). Here All companies is a file in a folder of this computer that the caller names
//! (the app passes its settings folder); every company lists what is in it. The file's format is
//! ours. Expected values are `derived` from those sentences: what was saved is what is listed.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::fmt::Debug;
use std::path::{Path, PathBuf};

use ledgerly_api::{
    Api, ApiError, MappingTemplate, Password, SHARED_TEMPLATES_FILE, SheetColumn, SheetMapping,
    VoucherColumns,
};
use ledgerly_core::{Clock, CompanyId, Outcome, StateCode};
use ledgerly_model::{Address, Company, EntityKind, Features, NegativeStockPolicy};
use time::OffsetDateTime;
use time::macros::date;

fn company(name: &str) -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: name.to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(27).unwrap(),
        pan: None,
        registrations: Vec::new(),
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

fn ok<T: Debug>(out: Result<Outcome<T>, ApiError>) -> T {
    match out {
        Ok(Outcome::Value(v)) => v,
        other => panic!("expected a value, got {other:?}"),
    }
}

fn open(dir: &Path, file: &str) -> (PathBuf, Api) {
    let path = dir.join(file);
    let clock = Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 12 - 06),
        time::Time::MIDNIGHT,
    ));
    let api = ok(Api::create_company(&path, &company(file), clock));
    (path, api)
}

fn template(name: &str, header_row: u32) -> MappingTemplate {
    let h = |t: &str| SheetColumn::Header(t.to_owned());
    MappingTemplate {
        name: name.to_owned(),
        sheet: None,
        header_row,
        mapping: SheetMapping::Transactions(VoucherColumns {
            date: h("Date"),
            voucher_type: h("Type"),
            number: None,
            party: None,
            ledger: h("Ledger"),
            amount: h("Amount"),
            side: h("Dr/Cr"),
            narration: None,
            bill_type: None,
            bill_name: None,
            transaction_type: None,
            inst_no: None,
            inst_date: None,
        }),
    }
}

#[test]
fn a_template_saved_for_all_companies_is_listed_in_another_company_and_deleted_for_both() {
    let dir = tempfile::tempdir().unwrap();
    let settings = dir.path().join("settings");
    let (_, mut first) = open(dir.path(), "first.ledgerly");
    let (_, mut second) = open(dir.path(), "second.ledgerly");

    assert_eq!(ok(first.shared_mapping_templates(&settings)), Vec::new());
    ok(first.save_shared_mapping_template(&settings, &template("Monthly payments", 1)));
    assert_eq!(
        ok(second.shared_mapping_templates(&settings)),
        vec![template("Monthly payments", 1)]
    );
    // Neither company's own list holds it.
    assert_eq!(ok(first.mapping_templates()), Vec::new());
    assert_eq!(ok(second.mapping_templates()), Vec::new());

    // Saved again under the same name, it replaces the first.
    ok(second.save_shared_mapping_template(&settings, &template("Monthly payments", 2)));
    assert_eq!(
        ok(first.shared_mapping_templates(&settings)),
        vec![template("Monthly payments", 2)]
    );

    ok(second.delete_shared_mapping_template(&settings, "Monthly payments"));
    assert_eq!(ok(first.shared_mapping_templates(&settings)), Vec::new());
    // Deleting one that is not saved does nothing, as for a company's template.
    ok(first.delete_shared_mapping_template(&settings, "Monthly payments"));
}

#[test]
fn one_name_can_be_saved_for_this_company_and_for_all_companies_apart() {
    let dir = tempfile::tempdir().unwrap();
    let settings = dir.path().join("settings");
    let (_, mut api) = open(dir.path(), "one.ledgerly");
    ok(api.save_mapping_template(&template("Bank payments", 1)));
    ok(api.save_shared_mapping_template(&settings, &template("Bank payments", 3)));
    ok(api.delete_mapping_template("Bank payments"));
    assert_eq!(ok(api.mapping_templates()), Vec::new());
    assert_eq!(
        ok(api.shared_mapping_templates(&settings)),
        vec![template("Bank payments", 3)]
    );
}

#[test]
fn a_blank_or_padded_name_is_not_saved_for_all_companies() {
    let dir = tempfile::tempdir().unwrap();
    let settings = dir.path().join("settings");
    let (_, mut api) = open(dir.path(), "one.ledgerly");
    for name in ["", " Padded "] {
        match api.save_shared_mapping_template(&settings, &template(name, 1)) {
            Ok(Outcome::Unsupported(_)) => {}
            other => panic!("{name:?} must be refused: {other:?}"),
        }
    }
    assert_eq!(ok(api.shared_mapping_templates(&settings)), Vec::new());
}

#[test]
fn a_file_that_cannot_be_read_is_an_error_naming_it_never_an_empty_list() {
    let dir = tempfile::tempdir().unwrap();
    let settings = dir.path().join("settings");
    std::fs::create_dir_all(&settings).unwrap();
    let file = settings.join(SHARED_TEMPLATES_FILE);
    std::fs::write(&file, "not a list of templates").unwrap();
    let (_, mut api) = open(dir.path(), "one.ledgerly");
    for answer in [
        api.shared_mapping_templates(&settings).map(|_| ()),
        api.save_shared_mapping_template(&settings, &template("X", 1))
            .map(|_| ()),
    ] {
        match answer {
            Err(ApiError::SharedTemplates { path, .. }) => assert_eq!(path, file),
            other => panic!("expected an error naming the file: {other:?}"),
        }
    }
    // Nothing was written over the file.
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "not a list of templates"
    );
}

/// Provenance: derived. A template for all companies is guarded as a company's own: a session
/// nobody signed in to reads and saves neither, and a level that may not save a company template
/// may not save one for all companies (the users test of round s23 holds the company side).
#[test]
fn the_sign_in_and_level_guards_are_those_of_a_company_template() {
    let dir = tempfile::tempdir().unwrap();
    let settings = dir.path().join("settings");
    let (path, mut api) = open(dir.path(), "secured.ledgerly");
    api.enable_security("Meera", &Password::new("admin-pass"))
        .unwrap();
    api.create_user("Kavya", "Auditor", &Password::new("kavya-pass"))
        .unwrap();
    drop(api);
    let mut api = Api::open(&path).unwrap();
    assert!(matches!(
        api.shared_mapping_templates(&settings),
        Err(ApiError::SignInRequired)
    ));
    assert!(matches!(
        api.save_shared_mapping_template(&settings, &template("T", 1)),
        Err(ApiError::SignInRequired)
    ));
    api.sign_in("Kavya", &Password::new("kavya-pass")).unwrap();
    let company = api.save_mapping_template(&template("T", 1));
    let shared = api.save_shared_mapping_template(&settings, &template("T", 1));
    assert!(
        matches!(company, Err(ApiError::AccessDenied(_))),
        "{company:?}"
    );
    assert!(
        matches!(shared, Err(ApiError::AccessDenied(_))),
        "{shared:?}"
    );
    assert!(matches!(
        api.delete_shared_mapping_template(&settings, "T"),
        Err(ApiError::AccessDenied(_))
    ));
    assert!(!settings.join(SHARED_TEMPLATES_FILE).exists());
}
