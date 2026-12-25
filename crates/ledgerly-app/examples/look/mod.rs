use super::*;
use ledgerly_app::screens::masters::{MasterKind, MastersScreen};
use ledgerly_app::screens::setup::registrations::GstRegistrationsScreen;
use ledgerly_core::Outcome;

fn ours(code: &str) -> Gstin {
    gstin(&format!("{code}ZZZZZ0000Z1Z"))
}
fn good<T: std::fmt::Debug, E: std::fmt::Debug>(r: Result<Outcome<T>, E>) -> T {
    match r {
        Ok(Outcome::Value(t)) => t,
        other => panic!("{other:?}"),
    }
}
fn address(a: &str, b: &str, pin: &str) -> Address {
    Address {
        lines: vec![a.into(), b.into()],
        pincode: Some(pin.into()),
        state: None,
        country: String::new(),
    }
}
fn add(api: &mut Api) {
    let from = date!(2026 - 04 - 01);
    good(api.add_gst_registration_at(
        &ours("29"),
        from,
        false,
        &address(
            "Shed 14, Sample Peenya Industrial Area",
            "Bengaluru",
            "560058",
        ),
    ));
    good(api.add_gst_registration(&ours("33"), from, false));
}
pub(super) fn two(dir: &Path) -> Api {
    let mut api = godavari_rcm_documents_file(dir, false);
    add(&mut api);
    run(&mut api, Command::LockPeriod(date!(2026 - 04 - 01)));
    good(api.record_registration_between(
        &ours("27"),
        date!(2026 - 04 - 01),
        date!(2027 - 03 - 31),
    ));
    let mut company = good(api.books()).company;
    company.features.godowns = true;
    good(api.alter_company(&company));
    let books = good(api.books());
    let next = books.masters.ledgers.keys().map(|id| id.0).max().unwrap() + 1;
    let mut l = ledger(
        LedgerId(next),
        "Godavari Bengaluru branch",
        ReservedGroup::SundryDebtors,
    );
    l.party = Some(PartyDetails {
        registration: RegistrationType::Regular,
        gstin: Some(ours("29")),
        pan: None,
        state: Some(state(29)),
        address: address(
            "Shed 14, Sample Peenya Industrial Area",
            "Bengaluru",
            "560058",
        ),
        price_level: None,
        uin: None,
        ecommerce_operator: None,
        registration_changes: Vec::new(),
    });
    run(&mut api, Command::CreateLedger(l));
    api
}
pub(super) fn comp(dir: &Path) -> Api {
    let mut api = composition_file(dir, true);
    good(api.add_gst_registration(&ours("29"), date!(2026 - 04 - 01), true));
    good(api.record_registration_between(
        &good(api.books()).company.registrations[0].gstin.clone(),
        date!(2026 - 04 - 01),
        date!(2027 - 03 - 31),
    ));
    api
}
pub(super) fn mixed(dir: &Path) -> Api {
    let mut api = composition_file(dir, true);
    good(api.add_gst_registration(&ours("29"), date!(2026 - 04 - 01), false));
    api
}
pub(super) fn filed(dir: &Path) -> Api {
    let mut api = godavari_early_lock_file(dir);
    let books = good(api.books());
    let mut sales = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Sales")
        .unwrap()
        .clone();
    sales.gst.as_mut().unwrap().hsn = Some(ledgerly_core::Hsn::parse("8413").unwrap());
    run(&mut api, Command::AlterLedger(sales));
    let october = ledgerly_core::Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap();
    let own = books.company.registrations[0].gstin.clone();
    good(api.record_gstr1_filed(&own, october, date!(2026 - 11 - 10), None));
    let mut v = books
        .vouchers
        .values()
        .find(|v| v.number.as_deref() == Some("SI/0390"))
        .unwrap()
        .clone();
    v.id = VoucherId(books.vouchers.keys().map(|k| k.0).max().unwrap() + 1);
    v.number = Some("SI/0389".to_owned().into());
    for l in v.ledger_lines.iter_mut() {
        for b in l.bills.iter_mut() {
            "SI/0389".clone_into(&mut b.name);
        }
    }
    run(&mut api, Command::PostVoucher(v));
    api
}

fn say(lang: &str, key: &str) -> &'static str {
    let c = ledgerly_app::i18n::Catalog::builtin().unwrap();
    Box::leak(c.tr(lang).t(key).into_boxed_str())
}

pub(super) fn shots() -> Vec<Shot> {
    let enter = (Key::Enter, NONE);
    let tab = (Key::Tab, NONE);
    let alt = |k| (k, Modifiers::ALT);
    let palette = (Key::K, Modifiers::COMMAND);
    let mut out = Vec::new();
    for lang in ["en", "hi"] {
        let id = |n: &str| -> &'static str { Box::leak(format!("{lang}.{n}").into_boxed_str()) };
        let two =
            |n: &str, keys: &[(Key, Modifiers)]| shot(id(n), keys).on(Fixture::LookTwo).lang(lang);
        let gstins = |n: &str| {
            two(n, &[])
                .push_screen(|_| Box::new(GstRegistrationsScreen::default()))
                .wait(60)
        };
        out.push(gstins("a1.gstins"));
        out.push(
            gstins("a2.gstins-chosen")
                .press(&[tab, (Key::ArrowDown, NONE), enter])
                .wait(10),
        );
        out.push(
            gstins("a3.gstins-list")
                .press(&[tab, (Key::ArrowDown, NONE)])
                .wait(10),
        );
        out.push(
            gstins("a4.gstins-remove")
                .press(&[tab, (Key::ArrowDown, NONE), enter, alt(Key::D)])
                .wait(10),
        );
        out.push(
            gstins("a5.gstins-tab4")
                .press(&[tab, (Key::ArrowDown, NONE), enter, tab, tab, tab])
                .wait(10),
        );
        let godown = |n: &str| {
            two(n, &[])
                .push_screen(|_| Box::new(MastersScreen::with_kind(MasterKind::Godown)))
                .wait(20)
                .press(&[alt(Key::C)])
                .wait(10)
                .type_text("Hosur Road Store")
        };
        out.push(godown("b1.godown"));
        out.push(
            godown("b2.godown-list")
                .press(&[enter, enter, (Key::ArrowDown, NONE)])
                .wait(10),
        );
        out.push(
            godown("b3.godown-state")
                .press(&[enter, enter])
                .type_text("goa")
                .press(&[enter])
                .wait(10),
        );
        let bank = |n: &str| {
            two(n, &[palette])
                .query("Bank Reconciliation")
                .then(&[enter])
                .seek("Saptagiri Commercial Bank A/c")
                .press(&[enter])
                .wait(40)
        };
        let j = (Key::J, NONE);
        let one = |n: &str| {
            bank(n)
                .press(&[j, j, j, j, alt(Key::C)])
                .wait(5)
                .type_text("CGST")
        };
        out.push(one("c1.bank-one"));
        out.push(
            one("c2.bank-one-gstin")
                .press(&[alt(Key::F3), alt(Key::F3)])
                .wait(5),
        );
        out.push(one("c3.bank-one-tabs").press(&[tab, tab]).wait(5));
        let many = |n: &str| {
            bank(n)
                .press(&[
                    j,
                    j,
                    j,
                    j,
                    (Key::Space, NONE),
                    j,
                    (Key::Space, NONE),
                    alt(Key::C),
                ])
                .wait(5)
                .type_text("CGST")
        };
        out.push(many("c4.bank-many"));
        out.push(many("c5.bank-many-gstin").press(&[alt(Key::F3)]).wait(5));
        let journal = |n: &str| two(n, &[(Key::F7, NONE)]);
        out.push(journal("d1.rcm-none").press(&[alt(Key::J)]).wait(60));
        out.push(
            journal("d2.rcm-chosen")
                .press(&[alt(Key::F3), alt(Key::J)])
                .wait(60),
        );
        let fill = say(lang, "voucher.rcm.fill");
        out.push(
            journal("d3.rcm-filled")
                .press(&[alt(Key::F3), alt(Key::J)])
                .wait(60)
                .click_named(fill)
                .wait(30),
        );
        let itc = say(lang, "voucher.itc.nature_itc");
        out.push(
            journal("d4.itc-none")
                .press(&[alt(Key::J)])
                .wait(60)
                .click_named(itc)
                .wait(60),
        );
        out.push(
            journal("d5.itc-chosen")
                .press(&[alt(Key::F3), alt(Key::J)])
                .wait(60)
                .click_named(itc)
                .wait(60),
        );
        let pay = |n: &str| {
            journal(n)
                .press(&[alt(Key::F3), alt(Key::J)])
                .wait(60)
                .click_named(fill)
                .wait(30)
                .press(&[(Key::A, Modifiers::COMMAND)])
                .wait(420)
                .press(&[(Key::Escape, NONE)])
                .wait(10)
                .press(&[(Key::F5, NONE)])
                .type_text("Saptagiri")
                .press(&[enter])
                .press(&[(Key::F2, NONE), SELECT_ALL])
                .type_text("05-12-2026")
                .press(&[enter])
        };
        out.push(
            pay("e1.pay-none")
                .press(&[(Key::F, Modifiers::COMMAND)])
                .wait(60),
        );
        out.push(
            pay("e2.pay-chosen")
                .press(&[alt(Key::F3), (Key::F, Modifiers::COMMAND)])
                .wait(60),
        );
        out.push(
            pay("e3.pay-filled")
                .press(&[alt(Key::F3), (Key::F, Modifiers::COMMAND)])
                .wait(60)
                .click_named(fill)
                .wait(30),
        );
        let inv = |n: &str| {
            two(n, &[(Key::F8, NONE)])
                .type_text("Godavari Beng")
                .press(&[enter])
                .type_text("29")
                .press(&[enter])
                .type_text("Sales")
                .press(&[enter, enter])
                .press(&[alt(Key::F3)])
        };
        out.push(
            inv("f1.own-supply")
                .type_text("Hand sprayer")
                .press(&[enter])
                .type_text("2")
                .press(&[enter])
                .type_text("1300")
                .press(&[enter])
                .wait(40),
        );
        out.push(
            inv("f2.own-supply-list")
                .click_named(say(lang, "invoice.own_supply.label"))
                .wait(10),
        );
        out.push(
            shot(id("g1.cmp08"), &[(Key::G, NONE)])
                .on(Fixture::LookComp)
                .lang(lang)
                .wait(60),
        );
        out.push(
            shot(id("g2.cmp08-next"), &[(Key::G, NONE)])
                .on(Fixture::LookComp)
                .lang(lang)
                .wait(60)
                .press(&[alt(Key::F3)])
                .wait(60),
        );
        out.push(
            shot(id("h1.gstr1-earlier"), &[(Key::G, NONE)])
                .on(Fixture::LookFiled)
                .lang(lang)
                .wait(60),
        );
        out.push(
            shot(
                id("h2.gstr3b-earlier"),
                &[(Key::G, NONE), (Key::Num2, NONE)],
            )
            .on(Fixture::LookFiled)
            .lang(lang)
            .wait(60),
        );
    }
    let dark: Vec<Shot> = out.iter().map(|s| s.clone().themed(Theme::Dark)).collect();
    out.extend(dark);
    out
}
