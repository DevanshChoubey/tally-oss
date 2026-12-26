//! Round s111: an invoice from one GSTIN of the company to another.
//!
//! Provenance: `derived`, by hand. CGST Act s.25(4) and Schedule I para 2: a supply between two
//! registrations of one person is a supply between distinct persons
//! (<https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf>); CGST Rules, rule 28 (its value) and
//! rule 37(1) with its first proviso (deemed paid when made without consideration)
//! (<https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-A-Rules.pdf>), read 2026-12-25.
//! Karnataka to Maharashtra is inter-State (IGST Act s.7): 10,000.00 at 18% = 1,800.00 IGST.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use std::fmt::Debug;

use ledgerly_api::{Api, ApiError, Command, GstFiling, Gstr3bTaxAmounts, RULE_28_KEY, Rule28Value};
use ledgerly_core::{Gstin, LedgerId, Outcome, Paise, Period, VoucherId};
use ledgerly_gst::itc_conditions::UnpaidReversal;
use ledgerly_gst::unpaid_bills::BillStatus;
use ledgerly_model::{BaseVoucherKind, BillWiseConfig, ReservedGroup, Voucher, VoucherMode};
use s23_fixture::{
    COMPANY, PURCHASE, SALES, classify_purchases, company_file, gstin_of, invoice, items, ok,
    party, plain,
};
use time::macros::date;

const MAHARASHTRA: &str = "27ABCDE1234F1Z";
/// The Maharashtra registration as a customer, and the Karnataka one as a supplier.
const MUMBAI: LedgerId = LedgerId(60);
const MYSURU: LedgerId = LedgerId(61);
/// The branch's running account, which is no supplier.
const BRANCH_ACCOUNT: LedgerId = LedgerId(62);

fn ka() -> Gstin {
    gstin_of(COMPANY)
}

fn mh() -> Gstin {
    gstin_of(MAHARASHTRA)
}

fn october() -> Period {
    Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap()
}

fn two() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = company_file();
    classify_purchases(&mut api);
    ok(api.add_gst_registration(&mh(), date!(2026 - 04 - 01), false));
    for (id, name, group, text, code) in [
        (
            MUMBAI,
            "Mumbai Branch",
            ReservedGroup::SundryDebtors,
            MAHARASHTRA,
            27,
        ),
        (
            MYSURU,
            "Mysuru Branch",
            ReservedGroup::SundryCreditors,
            COMPANY,
            29,
        ),
    ] {
        ok(api.execute(Command::CreateLedger(party(id, name, group, text, code))));
    }
    (dir, api)
}

/// The invoice from Karnataka to Maharashtra, its value resting on `value`.
fn sale(value: Option<&str>) -> Voucher {
    let mut v = Voucher {
        inventory_lines: items(1, 1_000_000, SALES).into(),
        ..invoice(
            BaseVoucherKind::Sales,
            VoucherMode::ItemInvoice,
            MUMBAI,
            Some(27),
            Vec::new(),
        )
    };
    v.rare.gst_registration = Some(ka());
    if let Some(value) = value {
        v.rare
            .extra
            .insert(RULE_28_KEY.to_owned(), value.to_owned());
    }
    v
}

/// The same invoice as Maharashtra records it.
fn purchase() -> Voucher {
    let mut v = Voucher {
        id: VoucherId(2),
        number: Some("P-2".into()),
        reference: Some("1".into()),
        reference_date: Some(date!(2026 - 10 - 05)),
        inventory_lines: items(1, 1_000_000, PURCHASE).into(),
        ..invoice(
            BaseVoucherKind::Purchase,
            VoucherMode::ItemInvoice,
            MYSURU,
            Some(27),
            Vec::new(),
        )
    };
    v.rare.gst_registration = Some(mh());
    v
}

fn post(api: &mut Api, mut v: Voucher) {
    let built = ok(api.invoice_gst(&v));
    v.ledger_lines = built.ledger_lines.into();
    v.gst = Some(Box::new(built.stored));
    ok(api.execute(Command::PostVoucher(v)));
}

fn refusal<T: Debug>(out: Result<Outcome<T>, ApiError>) -> String {
    match out {
        Ok(Outcome::Unsupported(u)) => u.reason,
        Err(e) => e.to_string(),
        Ok(Outcome::Value(v)) => panic!("expected a refusal, got {v:?}"),
    }
}

fn igst(paise: i64) -> Gstr3bTaxAmounts {
    Gstr3bTaxAmounts {
        integrated: Paise::new(paise),
        ..Gstr3bTaxAmounts::default()
    }
}

#[test]
fn the_supplier_owes_the_tax_and_the_recipient_takes_it_once_it_records_the_invoice() {
    let (_dir, mut api) = two();
    post(&mut api, sale(Some(Rule28Value::FullCredit.mark())));
    let of_ka = ok(api.gstr3b(&ka(), october()));
    assert_eq!(of_ka.outward_taxable_value, Paise::new(1_000_000));
    assert_eq!(of_ka.outward_tax, igst(180_000));
    // Nothing is inward to Maharashtra until it records the document.
    let of_mh = ok(api.gstr3b(&mh(), october()));
    assert_eq!(of_mh.outward_tax, Gstr3bTaxAmounts::default());
    assert_eq!(of_mh.itc_all_other, Gstr3bTaxAmounts::default());

    post(&mut api, purchase());
    let of_mh = ok(api.gstr3b(&mh(), october()));
    assert_eq!(of_mh.outward_tax, Gstr3bTaxAmounts::default());
    assert_eq!(of_mh.itc_all_other, igst(180_000));
    let of_ka = ok(api.gstr3b(&ka(), october()));
    assert_eq!(of_ka.outward_tax, igst(180_000));
    assert_eq!(of_ka.itc_all_other, Gstr3bTaxAmounts::default());
    let _ = ok(api.gstr1(&ka(), october()));
}

#[test]
fn an_invoice_that_does_not_say_what_its_value_rests_on_is_refused() {
    let (_dir, api) = two();
    let reason = refusal(api.invoice_gst(&sale(None)));
    assert!(reason.contains("rule 28"), "{reason}");
    let reason = refusal(api.invoice_gst(&sale(Some("a guess"))));
    assert!(reason.contains("'a guess'"), "{reason}");
}

#[test]
fn an_invoice_of_a_gstin_to_itself_is_no_supply() {
    let (_dir, api) = two();
    let mut v = sale(Some(Rule28Value::OpenMarket.mark()));
    v.rare.gst_registration = Some(mh());
    let reason = refusal(api.invoice_gst(&v));
    assert!(reason.contains("no supply"), "{reason}");
}

const BILL_WISE: BillWiseConfig = BillWiseConfig {
    default_credit_days: None,
};

/// The one reversal of `gstin` on 1 June 2027.
fn reversal(api: &Api, gstin: &Gstin) -> UnpaidReversal {
    let w = ok(api.unpaid_bills(gstin, date!(2027 - 06 - 01)));
    assert_eq!(w.paid_in_time, 0);
    assert_eq!(w.bills.len(), 1);
    match &w.bills[0].status {
        Outcome::Value(BillStatus::Due(r)) => r.clone(),
        other @ (Outcome::Value(BillStatus::Running { .. }) | Outcome::Unsupported(_)) => {
            panic!("expected a reversal, got {other:?}")
        }
    }
}

// derived: Rule 37(1), first proviso, deems paid only "the value of supplies made without
// consideration as specified in Schedule I". This invoice charges 10,000.00 + 1,800.00 IGST, and
// the books hold 11,800.00 as payable to the branch, so it has a consideration and the main rule
// stands. 180 days from 5 October 2026 end on 3 April 2027 (26 days to 31 October, 30, 31, 31, 28
// and 31 make 177 to 31 March, plus 3), so the May 2027 return takes back 1,800.00 x 11,800 /
// 11,800. (Round s111 first asserted that nothing is taken back, from the proviso without its
// words "without consideration"; that derivation was wrong.)
#[test]
fn a_priced_unpaid_invoice_between_own_gstins_is_under_the_180_day_rule() {
    let (_dir, mut api) = two();
    ok(api.set_gst_filing_of(&mh(), GstFiling::Monthly));
    post(&mut api, sale(Some(Rule28Value::FullCredit.mark())));
    let mut supplier = party(
        MYSURU,
        "Mysuru Branch",
        ReservedGroup::SundryCreditors,
        COMPANY,
        29,
    );
    supplier.bill_wise = Some(BILL_WISE);
    ok(api.execute(Command::AlterLedger(supplier)));
    post(&mut api, purchase());
    let r = reversal(&api, &mh());
    assert_eq!(r.unpaid, Paise::new(1_180_000));
    assert_eq!(r.reversal, igst(180_000));
    assert_eq!(r.tax_period.from(), date!(2027 - 05 - 01));
}

// derived: as above, for a company that keeps one GSTIN here and buys from a registration of the
// same PAN whose books are elsewhere. Maharashtra to Karnataka, 11,800.00 unpaid: 1,800.00 IGST.
#[test]
fn a_priced_unpaid_purchase_from_the_same_pan_is_under_the_rule_with_one_gstin_too() {
    let (_dir, mut api) = company_file();
    classify_purchases(&mut api);
    let mut branch = party(
        MUMBAI,
        "Mumbai Branch",
        ReservedGroup::SundryCreditors,
        MAHARASHTRA,
        27,
    );
    branch.bill_wise = Some(BILL_WISE);
    ok(api.execute(Command::CreateLedger(branch)));
    ok(api.set_gst_filing_of(&ka(), GstFiling::Monthly));
    let mut v = purchase();
    v.rare.gst_registration = None;
    v.party = Some(MUMBAI);
    v.place_of_supply = Some(ledgerly_core::StateCode::new(29).unwrap());
    post(&mut api, v);
    let r = reversal(&api, &ka());
    assert_eq!(r.unpaid, Paise::new(1_180_000));
    assert_eq!(r.reversal, igst(180_000));
}

// derived: the same proviso, where it does apply: the invoice states a value for the tax, and the
// books owe the branch nothing for it (the value is credited to the branch account, not to a
// supplier). The supply is without consideration under Schedule I para 2, so it is deemed paid.
#[test]
fn a_supply_with_nothing_payable_between_own_gstins_is_deemed_paid() {
    let (_dir, mut api) = two();
    ok(api.set_gst_filing_of(&mh(), GstFiling::Monthly));
    let account = plain(
        BRANCH_ACCOUNT,
        "Branch Account",
        ReservedGroup::BranchDivisions,
    );
    ok(api.execute(Command::CreateLedger(account)));
    let mut v = purchase();
    let built = ok(api.invoice_gst(&v));
    v.ledger_lines = built.ledger_lines.into();
    v.gst = Some(Box::new(built.stored));
    for line in v.ledger_lines.iter_mut().filter(|l| l.ledger == MYSURU) {
        line.ledger = BRANCH_ACCOUNT;
    }
    ok(api.execute(Command::PostVoucher(v)));
    let w = ok(api.unpaid_bills(&mh(), date!(2027 - 06 - 01)));
    assert_eq!(w.bills, Vec::new());
    assert_eq!(w.paid_in_time, 1);
}

// derived: a priced invoice on a supplier's ledger that is not kept bill by bill does not say what
// was paid, so it is refused as any other supplier's is, never taken as paid.
#[test]
fn a_priced_invoice_with_no_bill_between_own_gstins_is_refused() {
    let (_dir, mut api) = two();
    ok(api.set_gst_filing_of(&mh(), GstFiling::Monthly));
    post(&mut api, purchase());
    let w = ok(api.unpaid_bills(&mh(), date!(2027 - 06 - 01)));
    assert_eq!(w.paid_in_time, 0);
    match &w.bills[0].status {
        Outcome::Unsupported(u) => assert!(u.reason.contains("bill"), "{u:?}"),
        Outcome::Value(s) => panic!("expected a refusal, got {s:?}"),
    }
}
