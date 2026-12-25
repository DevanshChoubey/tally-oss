//! Round s111: what is typed or chosen on a form while its save runs stays on the screen when the
//! save comes back, and is saved next over the record just saved; a reply does not close a form
//! opened since.
//!
//! provenance: derived. What is checked is which of the texts typed here are on the screen and in
//! the file, not a worked out amount. The company is the sample company (godavari.toml); the
//! worker is held while the save is asked for, so the typing falls between the two.
//!
//! WIP: not compiled or run yet, and the screens are not changed yet.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap, index and panic"
)]

mod s111_saves;

use egui::{Key, Modifiers};
use ledgerly_api::schedule3_form::{Head, Target};
use ledgerly_api::{Gstr3bTaxAmounts, PartyDocKind};
use ledgerly_app::screens::budgets::{self, BudgetsScreen, BudgetsState};
use ledgerly_app::screens::cheques::{self, ChequesScreen, ChequesState, LayoutForm};
use ledgerly_app::screens::cost_classes::{ClassForm, CostClassesScreen, PartForm};
use ledgerly_app::screens::currencies::{self, CurrenciesScreen, CurrenciesState, NewForm};
use ledgerly_app::screens::einvoice::{EInvoiceScreen, EInvoiceState, SettingsForm};
use ledgerly_app::screens::gst::{GstScreen, GstTab};
use ledgerly_app::screens::interest::{InterestForm, InterestScreen, RateLine};
use ledgerly_app::screens::party_docs::PartyDocsScreen;
use ledgerly_app::screens::price_list::{PriceListScreen, SlabRow};
use ledgerly_app::screens::rule42::Rule42Screen;
use ledgerly_app::screens::scenarios::ScenariosScreen;
use ledgerly_app::screens::schedule3_heads::{HeadForm, HeadsState, Schedule3HeadsScreen};
use ledgerly_app::screens::setup::details::CompanyDetailsScreen;
use ledgerly_app::screens::setup::printing::InvoicePrintingScreen;
use ledgerly_app::screens::setup::registrations::GstRegistrationsScreen;
use ledgerly_core::{Gstin, Outcome, Paise, Period, StateCode, gstin_check_character};
use ledgerly_model::{
    InterestBalances, InterestBasis, InterestStyle, NegativeStockPolicy, ReservedGroup,
};
use s111_saves::{CLOCK, Rig, done, rig, sample};
use time::macros::date;

const KAVERI: &str = "Kaveri Packaging Pvt Ltd";

fn new_form<S: ledgerly_app::Screen>(r: &mut Rig<S>) {
    r.press(Key::C, Modifiers::ALT);
}

/// 18% on the balance of `ledger`, not rounded.
fn interest_of(ledger: ledgerly_core::LedgerId, percent: &str) -> InterestForm {
    InterestForm {
        ledger: Some(ledger),
        basis: Some(InterestBasis::Balance),
        balances: Some(InterestBalances::Credit),
        rates: vec![RateLine {
            percent: percent.to_owned(),
            style: Some(InterestStyle::Year365),
            start: String::new(),
        }],
        rounding: Some(None),
        ..InterestForm::default()
    }
}

fn stored_percent(r: &mut Rig<InterestScreen>, ledger: ledgerly_core::LedgerId) -> String {
    let terms = r.stored(|api| api.interest_terms().unwrap().remove(&ledger));
    terms.unwrap().rates[0].percent.0.normalize().to_string()
}

#[test]
fn interest_settings_typed_in_while_they_are_saved_stay_and_are_saved_next() {
    let mut r = sample(InterestScreen::new());
    r.until("read", |s| !s.is_busy());
    let ledger = r.ledger(KAVERI);
    new_form(&mut r);
    *r.screen.form_mut().unwrap() = interest_of(ledger, "18");
    r.save_during(InterestScreen::is_busy, |r| {
        "21".clone_into(&mut r.screen.form_mut().unwrap().rates[0].percent);
    });
    assert_eq!(stored_percent(&mut r, ledger), "18");
    assert_eq!(r.screen.form().unwrap().rates[0].percent, "21");
    r.save(InterestScreen::is_busy);
    assert_eq!(r.screen.form(), None, "{:?}", r.screen.form_error());
    assert_eq!(stored_percent(&mut r, ledger), "21");
}

#[test]
fn an_interest_form_opened_while_another_is_saved_is_not_closed_and_a_refusal_is_still_said() {
    let mut r = sample(InterestScreen::new());
    r.until("read", |s| !s.is_busy());
    let ledger = r.ledger(KAVERI);
    new_form(&mut r);
    *r.screen.form_mut().unwrap() = interest_of(ledger, "18");
    r.save_during(InterestScreen::is_busy, |r| {
        r.leave(|s| s.form().is_some());
        new_form(r);
        "9".clone_into(&mut r.screen.form_mut().unwrap().rates[0].percent);
    });
    assert_eq!(stored_percent(&mut r, ledger), "18");
    assert_eq!(r.screen.form().unwrap().rates[0].percent, "9");
}

#[test]
fn a_new_scenario_typed_in_while_it_is_saved_is_altered_next_and_not_made_twice() {
    let mut r = sample(ScenariosScreen::new());
    r.until("read", |s| !s.is_busy());
    let types = r.app.books.as_ref().unwrap().masters.voucher_types.keys();
    let kind = *types.min().unwrap();
    new_form(&mut r);
    let form = r.screen.form_mut().unwrap();
    "Plan".clone_into(&mut form.name);
    form.types = vec![kind];
    r.save_during(ScenariosScreen::is_busy, |r| {
        "Plan for March".clone_into(&mut r.screen.form_mut().unwrap().name);
    });
    let names = |r: &mut Rig<ScenariosScreen>| -> Vec<String> {
        let all = r.stored(|api| api.scenarios().unwrap());
        all.into_iter().map(|s| s.name).collect()
    };
    assert_eq!(names(&mut r), ["Plan"]);
    assert_eq!(r.screen.form_mut().unwrap().name, "Plan for March");
    r.save(ScenariosScreen::is_busy);
    assert!(r.screen.form_mut().is_none(), "{:?}", r.screen.form_error());
    assert_eq!(names(&mut r), ["Plan for March"]);
}

#[test]
fn a_cost_class_typed_in_while_it_is_saved_is_altered_next() {
    let company = |path: &std::path::Path| {
        ledgerly_sample::cost_centres::create_with_cost_centres(path, CLOCK)
    };
    let mut r = rig(|path| company(path).unwrap(), CostClassesScreen::new());
    r.until("read", |s| !s.is_busy());
    let centres = &r.app.books.as_ref().unwrap().masters.cost_centres;
    let pune = centres.values().find(|c| c.name == "Pune").unwrap().id;
    new_form(&mut r);
    *r.screen.form_mut().unwrap() = ClassForm {
        name: "All".to_owned(),
        parts: vec![PartForm {
            centre: Some(pune),
            percent: "100".to_owned(),
        }],
    };
    r.save_during(CostClassesScreen::is_busy, |r| {
        "All Pune".clone_into(&mut r.screen.form_mut().unwrap().name);
    });
    let names = |r: &mut Rig<CostClassesScreen>| -> Vec<String> {
        let all = r.stored(|api| api.cost_classes().unwrap());
        all.into_iter().map(|c| c.name).collect()
    };
    assert_eq!(names(&mut r), ["All"]);
    assert_eq!(r.screen.form_mut().unwrap().name, "All Pune");
    r.save(CostClassesScreen::is_busy);
    assert!(r.screen.form_mut().is_none(), "{:?}", r.screen.form_error());
    assert_eq!(names(&mut r), ["All Pune"]);
}

#[test]
fn a_schedule_iii_head_chosen_while_another_is_saved_stays_and_is_saved_next() {
    let mut r = sample(Schedule3HeadsScreen::new());
    let busy = |s: &Schedule3HeadsScreen| s.is_busy() || *s.state() == HeadsState::Loading;
    r.until("read", |s| !busy(s));
    let groups = &r.app.books.as_ref().unwrap().masters.groups;
    let debtors = groups
        .values()
        .find(|g| g.reserved == Some(ReservedGroup::SundryDebtors));
    let target = Target::Group(debtors.unwrap().id);
    new_form(&mut r);
    *r.screen.form_mut().unwrap() = HeadForm {
        target: Some(target),
        head: Some(Head::TradeReceivables),
        ..HeadForm::default()
    };
    r.save_during(busy, |r| {
        r.screen.form_mut().unwrap().head = Some(Head::OtherCurrentAssets);
    });
    let head = |r: &mut Rig<Schedule3HeadsScreen>| {
        let mapping = r.stored(|api| api.schedule3_heads().unwrap().value().unwrap());
        mapping.heads.get(&target).copied()
    };
    assert_eq!(head(&mut r), Some(Head::TradeReceivables));
    assert_eq!(
        r.screen.form_mut().unwrap().head,
        Some(Head::OtherCurrentAssets)
    );
    r.save(busy);
    assert!(r.screen.form_mut().is_none(), "{:?}", r.screen.form_error());
    assert_eq!(head(&mut r), Some(Head::OtherCurrentAssets));
}

fn euro() -> NewForm {
    let text = str::to_owned;
    NewForm {
        symbol: text("\u{20ac}"),
        formal_name: text("EUR"),
        iso_code: text("EUR"),
        decimal_places: text("2"),
        millions: text("No"),
        suffix: text("No"),
        space: text("Yes"),
        word: text("Cent"),
        words_decimal_places: text("2"),
    }
}

/// The Currencies screen with a new currency typed and its save running while `later` is done.
fn saving_euro(later: impl FnOnce(&mut Rig<CurrenciesScreen>)) -> Rig<CurrenciesScreen> {
    let mut r = sample(CurrenciesScreen::new());
    let busy = |s: &CurrenciesScreen| s.is_busy() || matches!(s.state(), CurrenciesState::Loading);
    r.until("read", |s| !busy(s));
    new_form(&mut r);
    *r.screen.form_mut().unwrap() = currencies::Form::New(Box::new(euro()));
    r.save_during(busy, later);
    r
}

fn currency_names(r: &mut Rig<CurrenciesScreen>) -> Vec<String> {
    let books = r.stored(|api| api.books().unwrap().value().unwrap());
    let all = books.masters.currencies.values();
    all.map(|c| c.formal_name.clone())
        .filter(|n| n.starts_with("EU"))
        .collect()
}

#[test]
fn a_new_currency_typed_in_while_it_is_saved_is_altered_next_and_not_made_twice() {
    let mut r = saving_euro(|r| {
        let Some(currencies::Form::New(form)) = r.screen.form_mut() else {
            panic!("no form")
        };
        "EURO".clone_into(&mut form.formal_name);
        // Ctrl+A again while the save runs sends nothing.
        r.press(Key::A, Modifiers::COMMAND);
    });
    assert_eq!(currency_names(&mut r), ["EUR"]);
    let Some(currencies::Form::Alter(form)) = r.screen.form() else {
        panic!("{:?}", r.screen.form())
    };
    assert_eq!(form.fields.formal_name, "EURO");
    assert_eq!(r.screen.form_error(), None);
    r.save(CurrenciesScreen::is_busy);
    assert_eq!(r.screen.form(), None, "{:?}", r.screen.form_error());
    assert_eq!(currency_names(&mut r), ["EURO"]);
}

#[test]
fn a_currency_form_opened_while_another_is_saved_is_not_closed() {
    let r = saving_euro(|r| {
        r.leave(|s| s.form().is_some());
        r.press(Key::L, Modifiers::ALT);
        let Some(currencies::Form::Ledger(form)) = r.screen.form_mut() else {
            panic!("no form")
        };
        KAVERI.clone_into(&mut form.ledger);
    });
    let Some(currencies::Form::Ledger(form)) = r.screen.form() else {
        panic!("{:?}", r.screen.form())
    };
    assert_eq!(form.ledger, KAVERI);
}

#[test]
fn a_budget_line_typed_in_while_it_is_saved_stays_and_is_saved_next() {
    let mut r = sample(BudgetsScreen::new());
    let busy = |s: &BudgetsScreen| s.is_busy() || matches!(s.state(), BudgetsState::Loading);
    r.until("read", |s| !busy(s));
    new_form(&mut r);
    let text = str::to_owned;
    *r.screen.form_mut().unwrap() = budgets::Form::Budget(budgets::BudgetForm {
        name: text("Plan"),
        under: String::new(),
        from: text("01-04-2026"),
        to: text("31-03-2027"),
    });
    r.save(busy);
    r.press(Key::L, Modifiers::ALT);
    let line = |amount: &str| {
        budgets::Form::Line(budgets::LineForm {
            budget: text("Plan"),
            master: text("Rent"),
            how: text("Nett transactions"),
            amount: text(amount),
            side: text("Dr"),
        })
    };
    *r.screen.form_mut().unwrap() = line("3,00,000");
    r.save_during(busy, |r| *r.screen.form_mut().unwrap() = line("3,60,000"));
    let amounts = |r: &mut Rig<BudgetsScreen>| -> Vec<Paise> {
        let all = r.stored(|api| api.budgets().unwrap());
        all[0].lines.iter().map(|l| l.amount.amount).collect()
    };
    assert_eq!(amounts(&mut r), [Paise::new(30_000_000)]);
    assert_eq!(r.screen.form(), Some(&line("3,60,000")));
    r.save(busy);
    assert_eq!(r.screen.form(), None, "{:?}", r.screen.form_error());
    assert_eq!(amounts(&mut r), [Paise::new(36_000_000)]);
}

#[test]
fn a_cheque_layout_typed_in_while_it_is_saved_stays_and_is_saved_next() {
    let mut r = sample(ChequesScreen::new());
    let busy = |s: &ChequesScreen| s.is_busy() || matches!(s.state(), ChequesState::Loading);
    r.until("read", |s| !busy(s));
    let bank = r.screen.banks()[0].clone();
    r.press(Key::Enter, Modifiers::COMMAND);
    let layout = |width: &str| {
        cheques::Form::Layout(Box::new(LayoutForm {
            bank: bank.name.clone(),
            width: width.to_owned(),
            height: "92".to_owned(),
            spots: [
                ["150", "10", "40"],
                ["20", "25", "150"],
                ["20", "40", "120"],
                ["160", "40", "40"],
            ]
            .map(|spot| spot.map(str::to_owned)),
        }))
    };
    *r.screen.form_mut().unwrap() = layout("203");
    r.save_during(busy, |r| *r.screen.form_mut().unwrap() = layout("210"));
    let stored = |r: &mut Rig<ChequesScreen>| r.stored(|api| api.cheque_layout(bank.bank).unwrap());
    let first = stored(&mut r).unwrap();
    assert!(first.contains("203"), "{first}");
    assert_eq!(r.screen.form(), Some(&layout("210")));
    r.save(busy);
    assert_eq!(r.screen.form(), None, "{:?}", r.screen.form_error());
    let second = stored(&mut r).unwrap();
    assert!(second.contains("210"), "{second}");
}

#[test]
fn e_invoice_settings_typed_in_while_they_are_saved_stay_and_are_saved_next() {
    let october = Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap();
    let mut r = sample(EInvoiceScreen::new(october));
    r.until("read", |s| matches!(s.state(), EInvoiceState::Ready { .. }));
    r.press(Key::Enter, Modifiers::COMMAND);
    let settings = |upi: &str| SettingsForm {
        applicable_from: "01-04-2026".to_owned(),
        upi: upi.to_owned(),
    };
    *r.screen.form_mut().unwrap() = settings("first@bank");
    r.save_during(EInvoiceScreen::is_busy, |r| {
        *r.screen.form_mut().unwrap() = settings("second@bank");
    });
    let upi = |r: &mut Rig<EInvoiceScreen>| r.stored(|api| api.upi_address().unwrap());
    assert_eq!(upi(&mut r).as_deref(), Some("first@bank"));
    assert_eq!(r.screen.form(), Some(&settings("second@bank")));
    r.save(EInvoiceScreen::is_busy);
    assert_eq!(r.screen.form(), None, "{:?}", r.screen.form_error());
    assert_eq!(upi(&mut r).as_deref(), Some("second@bank"));
}

#[test]
fn a_letters_wording_typed_in_while_it_is_stored_stays_and_is_stored_next() {
    let year = Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap();
    let kind = PartyDocKind::Reminder;
    let day = date!(2026 - 10 - 15);
    let mut r = sample(PartyDocsScreen::new(kind, year, day, Vec::new()));
    r.until("read", PartyDocsScreen::is_ready);
    r.press(Key::W, Modifiers::ALT);
    "Please pay.".clone_into(&mut r.screen.wording_mut().unwrap().before);
    r.save_during(PartyDocsScreen::is_storing, |r| {
        "Please pay soon.".clone_into(&mut r.screen.wording_mut().unwrap().before);
        r.press(Key::A, Modifiers::COMMAND);
    });
    let before = |r: &mut Rig<PartyDocsScreen>, kind| {
        r.stored(|api| api.party_doc_wording(kind).unwrap().before)
    };
    assert_eq!(before(&mut r, kind), "Please pay.");
    let error = r.screen.wording_error().map(str::to_owned);
    assert_eq!(error, None);
    assert_eq!(r.screen.wording_mut().unwrap().before, "Please pay soon.");
    r.save(PartyDocsScreen::is_storing);
    assert!(
        r.screen.wording_mut().is_none(),
        "{:?}",
        r.screen.wording_error()
    );
    assert_eq!(before(&mut r, kind), "Please pay soon.");

    // The wording of another letter, opened while this one is stored, is not closed.
    r.until("read again", PartyDocsScreen::is_ready);
    r.press(Key::W, Modifiers::ALT);
    "Pay.".clone_into(&mut r.screen.wording_mut().unwrap().before);
    r.save_during(PartyDocsScreen::is_storing, |r| {
        r.screen.set_kind(PartyDocKind::Statement);
        r.press(Key::W, Modifiers::ALT);
        "Your account.".clone_into(&mut r.screen.wording_mut().unwrap().before);
    });
    assert_eq!(before(&mut r, kind), "Pay.");
    assert_eq!(r.screen.wording_mut().unwrap().before, "Your account.");
}

#[test]
fn invoice_printing_typed_in_while_it_is_saved_stays_and_is_saved_next() {
    let mut r = sample(InvoicePrintingScreen::default());
    for _ in 0..2000 {
        r.frame(Vec::new());
        if r.screen.draft_mut().is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    "Pay in 15 days.".clone_into(&mut r.screen.draft_mut().unwrap().terms);
    r.during(
        |r| r.screen.save(&r.app),
        |s| s.notice().is_none(),
        |r| "Partner".clone_into(&mut r.screen.draft_mut().unwrap().signatory),
    );
    let stored = r.stored(|api| api.invoice_settings().unwrap());
    assert_eq!(
        (stored.terms.as_str(), stored.signatory.as_str()),
        ("Pay in 15 days.", "")
    );
    assert_eq!(r.screen.draft_mut().unwrap().signatory, "Partner");
    r.screen.save(&r.app);
    for _ in 0..200 {
        r.frame(Vec::new());
        std::thread::sleep(std::time::Duration::from_millis(5));
        if r.stored(|api| api.invoice_settings().unwrap().signatory == "Partner") {
            return;
        }
    }
    panic!("not saved: {:?}", r.screen.notice());
}

#[test]
fn a_gstin_typed_while_another_is_added_stays() {
    let mut r = sample(GstRegistrationsScreen::default());
    r.until("read", |s| s.left().is_some());
    // A GSTIN of Karnataka (29) of the fictional PAN, with its check character worked out.
    let body = "29ZZZZZ0000Z1Z";
    let gstin = format!("{body}{}", gstin_check_character(body).unwrap());
    gstin.clone_into(&mut r.screen.new_mut().gstin);
    "1 Apr 2026".clone_into(&mut r.screen.new_mut().from);
    r.during(
        |r| r.screen.add(&r.app),
        |s| s.notice().is_none(),
        |r| "33ZZ".clone_into(&mut r.screen.new_mut().gstin),
    );
    let books = r.stored(|api| api.books().unwrap().value().unwrap());
    assert_eq!(
        books.company.registrations.len(),
        2,
        "{:?}",
        r.screen.notice()
    );
    assert_eq!(r.screen.new_mut().gstin, "33ZZ");
}

/// The choice about stock made while the details were saved was taken for the stored one, so it
/// was never saved.
#[test]
fn a_stock_choice_made_while_the_company_is_saved_is_saved_next() {
    let mut r = sample(CompanyDetailsScreen::default());
    r.until("read", |s| s.stock_policy().is_some());
    let kept = r.screen.stock_policy().unwrap();
    let (first, second) = match kept {
        NegativeStockPolicy::Warn => (NegativeStockPolicy::Block, NegativeStockPolicy::Allow),
        NegativeStockPolicy::Block => (NegativeStockPolicy::Warn, NegativeStockPolicy::Allow),
        NegativeStockPolicy::Allow => (NegativeStockPolicy::Warn, NegativeStockPolicy::Block),
    };
    r.screen.choose_stock_policy(first);
    r.during(
        |r| r.screen.save(&r.app),
        |s| s.notice().is_none(),
        |r| r.screen.choose_stock_policy(second),
    );
    assert_eq!(r.stored(|api| api.stock_policy().unwrap()), first);
    assert_eq!(r.screen.stock_policy(), Some(second));
    r.press(Key::A, Modifiers::COMMAND);
    for _ in 0..200 {
        r.frame(Vec::new());
        std::thread::sleep(std::time::Duration::from_millis(5));
        if r.stored(|api| api.stock_policy().unwrap()) == second {
            return;
        }
    }
    panic!("the second choice was not saved: {:?}", r.screen.notice());
}

fn gstin() -> Gstin {
    Gstin::parse("27ZZZZZ0000Z1ZQ").unwrap()
}

fn november() -> Period {
    Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap()
}

#[test]
fn payment_answers_typed_in_while_they_are_saved_stay_and_are_saved_next() {
    let mut screen = GstScreen::new("November 2026", Some(gstin()));
    screen.switch_tab(GstTab::Gstr3b);
    screen.request_load(gstin(), november());
    let mut r = sample(screen);
    let busy = |s: &GstScreen| s.is_loading() || s.has_pending_changes();
    r.until("read", |s| !busy(s));
    r.screen.open_payment_answers();
    let opening = |integrated: &str| [integrated, "200", "100", "0"].map(str::to_owned);
    r.screen.payment_answers_form_mut().unwrap().opening = opening("5000");
    r.save_during(busy, |r| {
        r.screen.payment_answers_form_mut().unwrap().opening = opening("6000");
        r.press(Key::A, Modifiers::COMMAND);
    });
    let stored = |r: &mut Rig<GstScreen>| -> Gstr3bTaxAmounts {
        let answers = r.stored(|api| api.gstr3b_payment_answers(&gstin(), november()).unwrap());
        answers.opening_credit.unwrap()
    };
    assert_eq!(stored(&mut r).integrated, Paise::new(500_000));
    let form = r.screen.payment_answers_form().unwrap();
    assert_eq!(form.opening, opening("6000"));
    r.save(busy);
    assert!(r.screen.payment_answers_form().is_none());
    assert_eq!(stored(&mut r).integrated, Paise::new(600_000));
}

/// The marks of Rule 42 are read again after a change; marks whose save was refused were then
/// replaced by the stored ones, and the reason was gone with them.
#[test]
fn rule_42_marks_whose_save_is_refused_are_still_in_the_form() {
    let company = |path: &std::path::Path| {
        let mut api = ledgerly_sample::create(path, CLOCK).unwrap();
        done(
            api.set_gst_filing(ledgerly_api::GstFiling::Monthly)
                .unwrap(),
        );
        api
    };
    let state = StateCode::new(27).unwrap();
    let mut r = rig(company, Rule42Screen::new(gstin(), state, november()));
    r.until("read", |s| !s.is_busy());
    r.press(Key::E, Modifiers::NONE);
    r.screen.type_in(2, 0, "100");
    // Another program changes the marks: T4 of the integrated tax is 50.
    r.other.catch_up().unwrap();
    let mut marks = r.other.rule42_marks(november().from()).unwrap();
    marks.taxable_only.integrated = Paise::new(5_000);
    done(r.other.set_rule42_marks(november().from(), marks).unwrap());
    r.save(Rule42Screen::is_busy);
    r.until("the reading after it", |s| !s.is_busy());
    let stored = |r: &mut Rig<Rule42Screen>| {
        r.stored(|api| {
            api.rule42_marks(november().from())
                .unwrap()
                .taxable_only
                .integrated
        })
    };
    assert_eq!(stored(&mut r), Paise::new(5_000), "nothing was saved");
    // The form opens with the 100 typed, now over the 50 of the other program.
    r.press(Key::E, Modifiers::NONE);
    assert!(r.screen.form_open());
    r.save(Rule42Screen::is_busy);
    assert_eq!(stored(&mut r), Paise::new(10_000));
}

/// The rates of the level on show were taken for those of the level saved, so its next save was
/// refused as another user's change.
#[test]
fn a_price_level_chosen_while_another_is_saved_keeps_its_own_rates() {
    let mut r = sample(PriceListScreen::new(date!(2026 - 11 - 01)));
    r.until("the levels", PriceListScreen::levels_loaded);
    let item = *r
        .app
        .books
        .as_ref()
        .unwrap()
        .masters
        .stock_items
        .keys()
        .min()
        .unwrap();
    let rate = |rate: &str| SlabRow {
        rate: rate.to_owned(),
        ..SlabRow::default()
    };
    "Dealer A".clone_into(&mut r.screen.draft_mut().level);
    r.frame(Vec::new());
    r.screen.rows_mut(item).unwrap().push(rate("100"));
    r.save_during(PriceListScreen::is_saving, |r| {
        "Dealer B".clone_into(&mut r.screen.draft_mut().level);
        r.frame(Vec::new());
        r.screen.rows_mut(item).unwrap().push(rate("90"));
    });
    assert!(!r.screen.notice_is_error(), "{:?}", r.screen.notice_text());
    r.save(PriceListScreen::is_saving);
    assert!(!r.screen.notice_is_error(), "{:?}", r.screen.notice_text());
    let books = r.stored(|api| api.books().unwrap().value().unwrap());
    let lists = &books.masters.stock_items[&item].prices;
    let mut kept: Vec<(&str, String)> = lists
        .iter()
        .filter(|l| l.level.starts_with("Dealer "))
        .map(|l| (l.level.as_str(), l.slabs[0].rate.0.normalize().to_string()))
        .collect();
    kept.sort();
    assert_eq!(
        kept,
        [
            ("Dealer A", "100".to_owned()),
            ("Dealer B", "90".to_owned())
        ]
    );
}

/// The refusal of a save whose form was closed meanwhile is said on the screen.
#[test]
fn a_refusal_is_said_when_the_form_was_closed_meanwhile() {
    let mut r = sample(CurrenciesScreen::new());
    let busy = |s: &CurrenciesScreen| s.is_busy() || matches!(s.state(), CurrenciesState::Loading);
    r.until("read", |s| !busy(s));
    // The sample has a currency by the symbol of its first one: a second is refused.
    let taken = r.screen.currencies()[0].fields.clone();
    new_form(&mut r);
    *r.screen.form_mut().unwrap() = currencies::Form::New(Box::new(taken));
    r.save_during(busy, |r| r.leave(|s| s.form().is_some()));
    let note = r.screen.note().unwrap_or_default().to_owned();
    assert!(note.starts_with("Not saved"), "{note}");
    assert!(matches!(
        r.stored(|api| api.books().unwrap()),
        Outcome::Value(_)
    ));
}
