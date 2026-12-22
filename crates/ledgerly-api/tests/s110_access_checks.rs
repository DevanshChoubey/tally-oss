//! Round s110: every call that shows, prints or writes out figures asks the signed-in user's
//! security level, and a company with security control shows nothing before a sign-in.
//!
//! Provenance: `derived` from the security pages, read 2026-12-21. "Set Up User Access to Reports:
//! Control which reports users can view, print, or modify ... select the report you want to
//! restrict, such as Day Book, Trial Balance, Profit & Loss A/c, or Payroll Reports" and "the
//! required statutory report, such as TDS Reports, TCS Reports"
//! (<https://help.tallysolutions.com/security-levels/>); a voucher type is given Create, Alter,
//! Print or Full Access
//! (<https://help.tallysolutions.com/docs/te9rel66/Data_Management/security-tally.htm>). Each
//! refusal below follows from the level's one Disallow line, each answer from what it leaves.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use std::collections::BTreeMap;
use std::fmt::Debug;

use ledgerly_api::security::{Access, Action, Facility, ReportFacility, Rule, SecurityLevel};
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::{DeductorDetails, DeductorIncomeTax, GovernmentDetails};
use ledgerly_api::tds::rules::{DeductorOffice, DeductorStatus};
use ledgerly_api::{Api, ApiError, Command, Password};
use ledgerly_core::{Outcome, Paise, Period, VoucherId};
use ledgerly_model::{BaseVoucherKind, Voucher, VoucherMode};
use s23_fixture::{COMPANY, KA_BUYER, SALES, company_file, gstin_of, invoice, items, ok, vtype};
use time::macros::date;

fn october() -> Period {
    Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap()
}

fn full(facility: Facility) -> Rule {
    Rule {
        access: Access::FullAccess,
        facility,
    }
}

/// The company's TDS details: its outstandings are worked out only for a company with a TAN.
fn deductor() -> DeductorDetails {
    DeductorDetails {
        tan: "BLRF12345C".to_owned(),
        status: DeductorStatus::NotIndividualHuf,
        office: DeductorOffice::Other,
        responsible_name: "Meera Rao".to_owned(),
        responsible_designation: "Director".to_owned(),
        buyer_years: BTreeMap::new(),
        bank: false,
        government_challan: None,
        government: GovernmentDetails::default(),
        seller_years: BTreeMap::new(),
        statement: Box::default(),
        income_tax: DeductorIncomeTax::default(),
    }
}

/// The shared company, which deducts tax at source, with one sale of 10,000.00 + CGST 900.00 + SGST 900.00 on 5 October 2026,
/// security control on, and Asha signed in at a level with these lists over Owner.
fn signed_in(disallow: Vec<Rule>, allow: Vec<Rule>) -> (tempfile::TempDir, Api) {
    let (dir, mut api) = company_file();
    let mut v = Voucher {
        inventory_lines: items(1, 1_000_000, SALES).into(),
        ..invoice(
            BaseVoucherKind::Sales,
            VoucherMode::ItemInvoice,
            KA_BUYER,
            Some(29),
            Vec::new(),
        )
    };
    v.number = Some("S/1".to_owned().into());
    let built = ok(api.invoice_gst(&v));
    v.ledger_lines = built.ledger_lines.into();
    v.gst = Some(Box::new(built.stored));
    ok(api.execute(Command::PostVoucher(v)));
    ok(api.set_deductor_details(TaxKind::Tds, Some(&deductor())));
    let password = Password::new("p");
    api.enable_security("Meera", &password).unwrap();
    api.save_security_level(&SecurityLevel {
        name: "Desk".to_owned(),
        base: Some("Owner".to_owned()),
        disallow,
        allow,
        back_dated_days: 0,
        cut_off: None,
    })
    .unwrap();
    api.create_user("Asha", "Desk", &password).unwrap();
    api.sign_out();
    api.sign_in("Asha", &password).unwrap();
    (dir, api)
}

fn denied<T: Debug>(what: &str, out: Result<T, ApiError>) {
    match out {
        Err(ApiError::AccessDenied(why)) => {
            assert!(why.contains("Asha (Desk level) may not"), "{what}: {why}");
        }
        other => panic!("{what}: expected AccessDenied, got {other:?}"),
    }
}

fn why<T: Debug>(out: &Outcome<T>) -> &str {
    match out {
        Outcome::Unsupported(u) => &u.reason,
        Outcome::Value(v) => panic!("expected a figure not shown, got {v:?}"),
    }
}

#[test]
fn a_level_without_gst_reports_sees_no_return_and_home_says_so() {
    let gst = Facility::Report(ReportFacility::GstReports);
    let (_dir, api) = signed_in(vec![full(gst)], Vec::new());
    let (gstin, period) = (gstin_of(COMPANY), october());
    denied("GSTR-1", api.gstr1(&gstin, period));
    denied("Table 12", api.gstr1_hsn_split(&gstin, period));
    denied("GSTR-3B", api.gstr3b(&gstin, period));
    denied("payment of tax", api.gstr3b_payment(&gstin, period));
    denied("2B", api.gstr2b_reconciliation(&gstin, period));
    denied("CMP-08", api.cmp08(&gstin, period.from()));
    denied("Rule 42", api.rule42_month(&gstin, period));
    denied(
        "e-invoices",
        api.einvoice_report(period.from(), period.to()),
    );
    denied("unpaid bills", api.unpaid_bills(&gstin, period.to()));
    let (from, to) = (period.from(), period.to());
    denied(
        "vouchers with no GSTIN",
        api.vouchers_without_registration(from, to),
    );
    denied(
        "vouchers taxed otherwise",
        api.vouchers_taxed_otherwise(&gstin, from, to),
    );

    // Home opens. The GST tile and the IMS count say they are not shown; they are not zero and
    // not "no 2B file". The other figures stay: 11,800.00 is owed by the one customer.
    let home = api.home_gst(period.to()).unwrap();
    assert!(why(&home.cash_payable).contains("not shown to you"));
    assert!(why(&home.ims_no_action).contains("not shown to you"));
    let figures = api.home_figures(period.to()).unwrap();
    assert_eq!(figures.receivables, Outcome::Value(Paise::new(1_180_000)));
}

#[test]
fn a_level_that_may_only_look_at_gst_reports_writes_none_out() {
    let gst = Facility::Report(ReportFacility::GstReports);
    let look = Rule {
        access: Access::Display,
        facility: gst,
    };
    let (_dir, api) = signed_in(vec![full(gst)], vec![look]);
    let (gstin, period) = (gstin_of(COMPANY), october());
    let working = ok(api.gstr3b(&gstin, period));
    assert_eq!(working.outward_tax.central, Paise::new(90_000));
    denied("GSTR-1 file", api.gstr1_json(&gstin, period));
    // What the command line and the screens ask before they write a working as text.
    denied(
        "a working as text",
        api.allow_report(ReportFacility::GstReports, Action::Print),
    );
}

#[test]
fn home_leaves_out_each_figure_of_a_report_the_level_may_not_see() {
    // Balances are read from the Group Summary, late bills from the Outstandings, and the sales of
    // a month are a line of the Profit & Loss A/c.
    let of = |report| vec![full(Facility::Report(report))];
    let on = date!(2026 - 10 - 31);
    let (_dir, api) = signed_in(of(ReportFacility::GroupSummary), Vec::new());
    let figures = api.home_figures(on).unwrap();
    assert!(why(&figures.cash_and_bank).contains("may not display the Group Summary"));
    assert!(why(&figures.receivables).contains("may not display the Group Summary"));

    let (_dir, api) = signed_in(of(ReportFacility::Outstandings), Vec::new());
    let figures = api.home_figures(on).unwrap();
    assert!(why(&figures.receivables_overdue).contains("not shown to you"));
    assert!(why(&figures.payables_past_due).contains("not shown to you"));

    let (_dir, api) = signed_in(of(ReportFacility::ProfitAndLoss), Vec::new());
    let figures = api.home_figures(on).unwrap();
    assert!(why(&figures.sales_by_month).contains("not shown to you"));
    assert_eq!(figures.receivables, Outcome::Value(Paise::new(1_180_000)));
}

#[test]
fn payroll_and_tds_are_reports_a_level_can_be_denied() {
    let payroll = Facility::Report(ReportFacility::Payroll);
    let tds = Facility::Report(ReportFacility::TdsReports);
    let (from, to) = (date!(2026 - 10 - 01), date!(2026 - 10 - 31));

    let (_dir, api) = signed_in(vec![full(payroll)], Vec::new());
    denied("employees and salaries", api.payroll_masters());
    denied("salary vouchers", api.payroll_vouchers());
    denied("attendance", api.attendance_sheet(from, to, None));
    denied("salary tax", api.salary_tax_payments());
    let _shown = api.stat_payments(TaxKind::Tds).unwrap();
    // provenance: derived: the level is denied payroll and not TDS, so the outstandings are shown,
    // and their line on salary's tax says it is not.
    let o = ok(api.tds_outstandings(TaxKind::Tds, to));
    let salary = why(&o.salary);
    assert!(salary.contains("not shown to you"), "{salary}");
    assert!(salary.contains("Asha (Desk level) may not"), "{salary}");

    let (_dir, api) = signed_in(vec![full(tds)], Vec::new());
    denied("TDS outstanding", api.tds_outstandings(TaxKind::Tds, to));
    denied("TDS payments", api.stat_payments(TaxKind::Tds));
    denied("TDS return", api.quarterly_return(TaxKind::Tds, 2026, 3));
    assert!(api.payroll_masters().unwrap().employees.is_empty());

    // A level that is denied every report is denied these too, though it was made before they
    // had names of their own.
    let (_dir, api) = signed_in(vec![full(Facility::Reports)], Vec::new());
    denied("employees and salaries", api.payroll_masters());
    denied("TDS outstanding", api.tds_outstandings(TaxKind::Tds, to));
}

#[test]
fn a_voucher_is_printed_and_opened_only_as_its_type_allows() {
    let sales = Facility::VoucherType(vtype(BaseVoucherKind::Sales));
    let id = VoucherId(1);

    // Create and Alter, no Print: the clerk works on the invoice and does not print it.
    let work = Rule {
        access: Access::CreateAlter,
        facility: sales,
    };
    let (_dir, api) = signed_in(vec![full(Facility::Vouchers)], vec![work]);
    let detail = ok(api.voucher_detail(id));
    assert_eq!(detail.debit_total, Paise::new(1_180_000));
    denied("print an invoice", api.print_voucher(id));

    // Nothing on the type: it is not opened either, and the refusal names the type.
    let (_dir, api) = signed_in(vec![full(sales)], Vec::new());
    denied("open an invoice", api.voucher_detail(id));
    let refused = api.print_voucher(id).unwrap_err().to_string();
    assert!(refused.contains("Sales vouchers"), "{refused}");
}

#[test]
fn a_level_without_banking_sees_no_statement() {
    let (_dir, api) = signed_in(vec![full(Facility::Banking)], Vec::new());
    denied("statements", api.stored_bank_statements(SALES));
    denied("reconciliation", api.brs(SALES, date!(2026 - 10 - 31)));
    // The Review queue still opens, and names banking as left out.
    let queue = api.review_queue_on(date!(2026 - 10 - 31)).unwrap();
    assert!(
        queue
            .unlisted
            .iter()
            .any(|u| u.reason.contains("not shown to you"))
    );
}

#[test]
fn nothing_kept_in_the_settings_is_read_before_a_sign_in() {
    // Salaries, tax details, printed details and the assistant's answers are kept as settings and
    // records beside the books, and are as private as the books are.
    let (_dir, mut api) = signed_in(Vec::new(), Vec::new());
    assert!(api.payroll_masters().is_ok());
    api.sign_out();
    let gstin = gstin_of(COMPANY);
    let asked: [(&str, Option<ApiError>); 9] = [
        ("salaries", api.payroll_masters().err()),
        ("TDS details", api.deductor_details(TaxKind::Tds).err()),
        ("TDS roles", api.tds_ledger_roles().err()),
        ("UPI address", api.upi_address().err()),
        ("budgets", api.budgets().err()),
        ("assistant", api.ai_activity().err()),
        ("statements", api.stored_bank_statements(SALES).err()),
        ("filed returns", api.annual_returns_filed(&gstin).err()),
        ("filing frequency", api.gst_filing().err()),
    ];
    for (what, error) in asked {
        assert!(
            matches!(error, Some(ApiError::SignInRequired)),
            "{what}: {error:?}"
        );
    }
    assert!(api.users().is_empty(), "nor who the users are");
    // The company's own backup is due whoever is, or is not, signed in.
    assert!(api.backup_settings().is_ok());
}
