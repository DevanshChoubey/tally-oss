//! The states of round s30 and the ones earlier rounds had no capture of.

use ledgerly_api::shared::Guest;
use ledgerly_api::update_check::UpdateChecker;
use ledgerly_api::{Command, PredefinedStep, UpgradeReport};
use ledgerly_app::AppCtx;
use ledgerly_app::open_company::OpenNote;
use ledgerly_app::screens::backup::{BackupScreen, Tab};
use ledgerly_app::screens::lan::{JoinScreen, Joined, LanScreen, Shared};
use ledgerly_app::screens::voucher_entry::UNASSIGNED_VOUCHER_ID;
use ledgerly_core::Outcome;
use ledgerly_model::{BaseVoucherKind, ReservedLedger};
use time::macros::datetime;

use super::{
    Date, Fixture, Key, LedgerId, Modifiers, NONE, Path, SaveTarget, Shot, date, gstin, shot, state,
};

pub(super) fn shots() -> Vec<Shot> {
    let mut all = Vec::new();
    all.extend(company());
    all.extend(day_book());
    all.extend(vouchers());
    all.extend(backup());
    all.extend(several_computers());
    all.push(
        shot("home.theme-menu", &[])
            .click_named("Theme: Light")
            .wait(6)
            .expect("Home", None),
    );
    all.push(
        shot("start.switch-empty", &[])
            .app(no_other_company)
            .press(&[(Key::F3, NONE)])
            .expect("Switch company", None),
    );
    // On 15 Jun 2027, after the 180 days of both unpaid bills.
    all.push(
        shot("gst.unpaid-bills-due", &[])
            .on(Fixture::GodavariMonthly)
            .push_screen(|_| {
                Box::new(ledgerly_app::screens::unpaid_bills::UnpaidBillsScreen::new(
                    gstin("27ZZZZZ0000Z1Z"),
                    state(27),
                    date!(2027 - 06 - 15),
                ))
            })
            .wait(60)
            .expect("Unpaid bills", None),
    );
    // On 15 Jul 2027, with both bills paid after their 180th days (round s72): the part for
    // the credit re-availed under Rule 37(2).
    all.push(
        shot("gst.unpaid-bills-reavailed", &[])
            .on(Fixture::GodavariPaidLate)
            .push_screen(|_| {
                Box::new(ledgerly_app::screens::unpaid_bills::UnpaidBillsScreen::new(
                    gstin("27ZZZZZ0000Z1Z"),
                    state(27),
                    date!(2027 - 07 - 15),
                ))
            })
            .wait(60)
            .expect("Unpaid bills", None),
    );
    // Round s73: GSTR-3B of June 2027 (4(B)(2) holds the two reversals) and of May 2027 (two
    // opening bills block 4(B)(2)), a monthly filer. The screens are built for the period: the
    // picker lists the months of the financial year the company opened with.
    all.push(
        shot("gst.gstr3b-rule37", &[])
            .on(Fixture::GodavariMonthly)
            .push_screen(|_| gstr3b_of(date!(2027 - 06 - 01), date!(2027 - 06 - 30)))
            .wait(60)
            .expect("GST returns", None),
    );
    all.push(
        shot("gst.gstr3b-rule37-refused", &[])
            .on(Fixture::GodavariMonthly)
            .push_screen(|_| gstr3b_of(date!(2027 - 05 - 01), date!(2027 - 05 - 31)))
            .wait(60)
            .expect("GST returns", None),
    );
    all
}

/// The GST returns screen on the GSTR-3B tab for the month `from` to `to` of the sample company
/// (state 27), listing the months of the financial year the month is in (April 2027 to March
/// 2028).
fn gstr3b_of(from: Date, to: Date) -> Box<dyn ledgerly_app::Screen> {
    use ledgerly_app::screens::gst::{GstScreen, GstTab};
    let own = gstin("27ZZZZZ0000Z1Z");
    let month = ledgerly_core::Period::new(from, to).unwrap();
    let year = ledgerly_core::Period::new(date!(2027 - 04 - 01), date!(2028 - 03 - 31)).unwrap();
    let mut screen = GstScreen::new(
        ledgerly_app::shell::navigate::return_label(month),
        Some(own.clone()),
    )
    .with_state(state(27))
    .with_year(year);
    screen.switch_tab(GstTab::Gstr3b);
    screen.request_load(own, month);
    Box::new(screen)
}

fn company() -> Vec<Shot> {
    let open = |id| shot(id, &[(Key::K, Modifiers::ALT)]).wait(30);
    vec![
        open("company.details").expect("Company details", None),
        // Round s31: the books are taken away and asked for again behind the held worker, then
        // Alt+K opens the screen: the form waits for the company (its skeleton).
        shot("company.loading", &[])
            .on(Fixture::GodavariHeld)
            .drop_books()
            .press(&[(Key::K, Modifiers::ALT)])
            .wait(30)
            .expect("Company details", None),
        open("company.changed")
            .click_named("Company name")
            .press(&[(Key::End, NONE), (Key::Home, Modifiers::SHIFT)])
            .type_text("Godavari Pumps")
            .wait(6)
            .expect("Company details", None),
        // Inventory is the first switch; the books hold stock items.
        open("company.refused")
            .click_named("Inventory")
            .wait(6)
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(60)
            .expect("Company details", None),
    ]
}

fn day_book() -> Vec<Shot> {
    let open = |id| shot(id, &[(Key::D, NONE)]).expect("Day book", None);
    let november = |id| open(id).click_named("November").wait(60);
    vec![
        november("day-book.type-list")
            .press(&[(Key::F4, NONE)])
            .wait(6),
        november("day-book.type")
            .press(&[(Key::F4, NONE)])
            .wait(6)
            .type_text("Sales")
            .press(&[(Key::Enter, NONE)])
            .wait(60),
        open("day-book.cancel-question")
            .seek("Nilgiri Steel Traders")
            .press(&[(Key::X, Modifiers::ALT)])
            .wait(60),
        open("day-book.cancelled")
            .seek("Nilgiri Steel Traders")
            .press(&[(Key::X, Modifiers::ALT)])
            .wait(60)
            .press(&[(Key::Enter, NONE)])
            .wait(90),
        open("day-book.delete-refused")
            .seek("Patil Hardware Stores")
            .press(&[(Key::D, Modifiers::ALT)])
            .wait(60),
    ]
}

fn vouchers() -> Vec<Shot> {
    vec![
        shot("journal.discard-ask", &[(Key::F7, NONE)])
            .type_text("Freight inward")
            .press(&[(Key::Enter, NONE)])
            .type_text("1840")
            .press(&[(Key::Enter, NONE), (Key::Escape, NONE)])
            .wait(6)
            .expect("Journal", None),
        shot("payment.create-ledger", &[(Key::F5, NONE)])
            .type_text("Saptagiri")
            .press(&[(Key::Enter, NONE)])
            .type_text("NEFT")
            // Round s53: a bank account asks Inst No. and Inst date after the Mode (round s32);
            // the mock leaves them blank.
            .press(&[(Key::Enter, NONE); 3])
            .type_text("Vijaya Electricals")
            .press(&[(Key::C, Modifiers::ALT)])
            .wait(10)
            .expect("Payment", None),
        shot("sales-invoice.create-item", &[(Key::F8, NONE)])
            .type_text("Patil Hardware")
            .press(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            .type_text("Drip dripper")
            .press(&[(Key::C, Modifiers::ALT)])
            .wait(10)
            .expect("Sales invoice", None),
        // Ctrl+E on a saved sales invoice writes its e-invoice JSON.
        shot("balance-sheet.voucher-einvoice-exported", &[(Key::D, NONE)])
            .on(Fixture::GodavariEInvoicing)
            .expect("Day book", None)
            .seek("Patil Hardware Stores")
            // Ctrl+Enter opens it for display; Enter would alter it on the invoice screen.
            .press(&[(Key::Enter, Modifiers::COMMAND)])
            .wait(30)
            .script_save(SaveTarget::Writable)
            .press(&[(Key::E, Modifiers::COMMAND)])
            .wait(90),
    ]
}

fn backup() -> Vec<Shot> {
    vec![
        // A backup, then its restore beside the company file.
        shot("backup.restored", &[])
            .push_screen(|_| Box::new(BackupScreen::default()))
            .wait(60)
            .press(&[(Key::B, Modifiers::ALT)])
            .wait(120)
            .press(&[(Key::Enter, NONE)])
            .wait(10)
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(240)
            .expect("Backups and updates", None),
        // A letter changed in an event of the backup file: its audit chain no longer holds.
        shot("backup.restore-refused", &[])
            .push_screen(|_| Box::new(BackupScreen::default()))
            .wait(60)
            .press(&[(Key::B, Modifiers::ALT)])
            .wait(120)
            // Back to Home first, so the screen with the damaged backup is the only one open.
            .press(&[(Key::Escape, NONE)])
            .wait(10)
            .push_screen(damaged_backup)
            .wait(60)
            .press(&[(Key::Enter, NONE)])
            .wait(10)
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(240)
            .expect("Backups and updates", None),
        shot("backup.upgraded", &[])
            .push_screen(|_| Box::new(BackupScreen::after_open(upgrade_note())))
            .wait(60)
            .expect("Backups and updates", None),
        updates("backup.updates-none", |dir| {
            updates_screen(dir, 200, env!("CARGO_PKG_VERSION"))
        }),
        updates("backup.updates-available", |dir| {
            updates_screen(dir, 200, "1.1.0")
        }),
        updates("backup.updates-failed", |dir| {
            updates_screen(dir, 403, "1.1.0")
        }),
        // Round s32: C picks a downloaded file; the capture's server serves each file as the
        // bytes of its own name, so a file holding its name matches and any other differs.
        updates("backup.updates-file-matches", |dir| {
            picked_file(dir, b"ledgerly-1.1.0-linux-x86_64.tar.gz");
            updates_screen(dir, 200, "1.1.0")
        })
        .press(&[(Key::C, NONE)])
        .wait(10),
        updates("backup.updates-file-differs", |dir| {
            picked_file(dir, b"not the release's bytes");
            updates_screen(dir, 200, "1.1.0")
        })
        .press(&[(Key::C, NONE)])
        .wait(10),
    ]
}

/// The made-up address and code of the mock.
const ADDRESS: &str = "192.168.1.20:47115";
const CODE: &str = "7KQ4-M2XD-9RTB-HC6W-3PNE";

fn several_computers() -> Vec<Shot> {
    let open = |id| shot(id, &[]).push_screen(|_| Box::new(LanScreen::default()));
    let join = |id, build| shot(id, &[]).on(Fixture::Cold).push_screen(build).wait(10);
    vec![
        open("lan.off").wait(30).expect("Several computers", None),
        open("lan.on").app(|app| share(app, two_guests())).wait(10),
        open("lan.on-empty")
            .app(|app| share(app, Vec::new()))
            .wait(10),
        open("lan.stop-ask")
            .app(|app| share(app, two_guests()))
            .wait(6)
            .press(&[(Key::X, Modifiers::ALT)])
            .wait(6),
        open("lan.joined")
            .app(|app| keep_elsewhere(app, None))
            .wait(30),
        join("lan.join", |_| Box::new(JoinScreen::default())),
        join("lan.join-connecting", |_| {
            Box::new(JoinScreen::typed(ADDRESS, CODE, None).connecting())
        }),
        join("lan.join-wrong-code", |_| {
            let refused = ledgerly_app::i18n::t("lan.join.wrong_code");
            Box::new(JoinScreen::typed(
                ADDRESS,
                &CODE.replace('E', "F"),
                Some(refused),
            ))
        }),
        join("lan.join-unreachable", |_| {
            let refused = ledgerly_app::i18n::tf("lan.join.no_answer", &[("address", ADDRESS)]);
            Box::new(JoinScreen::typed(ADDRESS, CODE, Some(refused)))
        }),
        join("lan.join-sign-in", |_| {
            Box::new(JoinScreen::typed(ADDRESS, CODE, None).signing_in("", ""))
        }),
        join("lan.join-sign-in-wrong", |_| {
            // The keeper's words for a wrong name or password (`Api::check_password`).
            let refused = "The user name or the password is wrong; check both and try again.";
            Box::new(
                JoinScreen::typed(ADDRESS, CODE, Some(refused.to_owned()))
                    .signing_in("Ravi", "secret"),
            )
        }),
        shot("home.host-lost", &[])
            .wait(60)
            .hold_worker()
            .app(|app| keep_elsewhere(app, Some("11:32")))
            .wait(10)
            .expect("Home", None),
        shot("home.host-sign-in", &[])
            .wait(60)
            .hold_worker()
            .app(|app| {
                keep_elsewhere(app, None);
                if let Some(joined) = app.joined.as_mut() {
                    joined.sign_in = Some("11:32".to_owned());
                }
            })
            .wait(10)
            .expect("Home", None),
        // Another computer saves the next journal while this one is typed.
        shot("journal.number-taken", &[(Key::F7, NONE)])
            .wait(30)
            .app(another_journal)
            .type_text("Freight inward")
            .press(&[(Key::Enter, NONE)])
            .type_text("1840")
            .press(&[(Key::Enter, NONE)])
            .type_text("Purchases")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            .type_text("Freight inward on the Nilgiri consignment, moved from Purchases")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(60)
            .expect("Journal", None),
    ]
}

/// The list of companies of a computer that never opened another one.
fn no_other_company(app: &mut AppCtx) {
    // The two companies of the F3 switch's fixture, in the capture's own home folder.
    assert!(ledgerly_app::paths::home_is_overridden());
    let folder = ledgerly_app::recent::data_folder().unwrap();
    for file in ["kaveri-valley-traders.ledgerly", "narmada-agro.ledgerly"] {
        // An error means the fixture was not made yet.
        let _absent = std::fs::remove_file(folder.join(file));
    }
    let dir = std::env::temp_dir().join("ledgerly-no-companies");
    std::fs::create_dir_all(&dir).unwrap();
    app.recent_dir = Some(dir);
}

fn share(app: &mut AppCtx, guests: Vec<Guest>) {
    app.shared = Some(Shared::shown(ADDRESS, CODE, guests));
}

fn keep_elsewhere(app: &mut AppCtx, lost: Option<&str>) {
    app.joined = Some(Joined {
        address: ADDRESS.to_owned(),
        lost: lost.map(str::to_owned),
        sign_in: None,
    });
}

fn two_guests() -> Vec<Guest> {
    let guest = |computer: &str, user: &str, since| Guest {
        address: None,
        computer: computer.to_owned(),
        since: Some(since),
        user: None,
        user_name: Some(user.to_owned()),
    };
    vec![
        guest("Counter", "Ravi", datetime!(2026-11-21 10:42 +5:30)),
        guest("Godown", "Meera", datetime!(2026-11-21 11:15 +5:30)),
    ]
}

/// The newest journal once more, saved as another computer saves it: this one is not told.
fn another_journal(app: &mut AppCtx) {
    let Some(worker) = app.api.as_ref() else {
        return;
    };
    let _saved = worker.run(|api| {
        let Ok(Outcome::Value(books)) = api.books() else {
            return;
        };
        let newest = books
            .vouchers
            .values()
            .rfind(|v| books.masters.voucher_types[&v.type_id].base == BaseVoucherKind::Journal);
        if let Some(mut v) = newest.cloned() {
            v.id = UNASSIGNED_VOUCHER_ID;
            v.number = None;
            api.execute(Command::PostVoucher(v)).unwrap();
        }
    });
}

fn updates(id: &'static str, build: fn(&Path) -> Box<dyn ledgerly_app::Screen>) -> Shot {
    shot(id, &[])
        .push_screen(build)
        .wait(10)
        .press(&[(Key::U, NONE)])
        .wait(120)
        .expect("Backups and updates", None)
}

/// Writes `bytes` as the downloaded `ledgerly-1.1.0-linux-x86_64.tar.gz` under `dir` and makes
/// the next file dialog answer it.
fn picked_file(dir: &Path, bytes: &[u8]) {
    let folder = dir.join("downloads");
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("ledgerly-1.1.0-linux-x86_64.tar.gz");
    std::fs::write(&file, bytes).unwrap();
    ledgerly_app::ui::dialogs::script_open_file(file);
}

/// The Updates tab over a server of this machine that answers as the project's releases do.
fn updates_screen(dir: &Path, status: u16, version: &str) -> Box<dyn ledgerly_app::Screen> {
    let prefs = dir.join("update-pref");
    std::fs::create_dir_all(&prefs).unwrap();
    ledgerly_app::update_pref::save(&prefs, true).unwrap();
    let origin = release_server(status, version);
    let checker = UpdateChecker::with_endpoints(&format!("{origin}/latest"), &[origin.as_str()]);
    Box::new(BackupScreen::with_update_check(
        Tab::Updates,
        Some(prefs),
        checker,
    ))
}

/// What opening a company file of version 0.9.0 says.
fn upgrade_note() -> OpenNote {
    OpenNote {
        upgrade: Some(UpgradeReport {
            from_version: "0.9.0".to_owned(),
            to_version: env!("CARGO_PKG_VERSION"),
            backup: "~/Documents/Ledgerly/Backups/godavari-2026-11-21.ledgerly".into(),
            ledgers: vec![
                PredefinedStep::Adopted {
                    role: ReservedLedger::Cash,
                    id: LedgerId(1),
                    name: "Cash".to_owned(),
                },
                PredefinedStep::Created {
                    role: ReservedLedger::ProfitAndLoss,
                    id: LedgerId(2),
                    name: "Profit & Loss A/c".to_owned(),
                },
            ],
        }),
        not_upgraded: None,
        scheduled_failed: None,
    }
}

/// Changes one letter of a narration in every backup under `dir`, then shows the list again.
fn damaged_backup(dir: &Path) -> Box<dyn ledgerly_app::Screen> {
    const NARRATION: &[u8] = b"Monthly depreciation";
    let mut changed = 0_u32;
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            if !path.components().any(|c| c.as_os_str() == "Backups") {
                continue;
            }
            let mut bytes = std::fs::read(&path).unwrap();
            if let Some(at) = bytes.windows(NARRATION.len()).position(|w| w == NARRATION) {
                bytes[at] = b'm';
                std::fs::write(&path, bytes).unwrap();
                changed += 1;
            }
        }
    }
    assert!(changed > 0, "no backup holds the narration");
    Box::new(BackupScreen::default())
}

fn sha256(text: &[u8]) -> String {
    use sha2::Digest as _;
    use std::fmt::Write as _;
    sha2::Sha256::digest(text)
        .iter()
        .fold(String::new(), |mut out, b| {
            let _written = write!(out, "{b:02x}");
            out
        })
}

/// Serves a release of `version` as the project's release API does, with `status` as its answer.
fn release_server(status: u16, version: &str) -> String {
    use std::io::{BufRead as _, BufReader, Write as _};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let files = [
        format!("ledgerly-{version}-windows-x86_64-setup.exe"),
        format!("ledgerly-{version}-linux-x86_64.tar.gz"),
        format!("ledgerly_{version}_amd64.deb"),
    ];
    let sums = files
        .iter()
        .map(|f| format!("{}  {f}\n", sha256(f.as_bytes())))
        .collect::<Vec<_>>()
        .concat();
    let assets: Vec<String> = files
        .iter()
        .map(|f| (f.as_str(), sha256(f.as_bytes())))
        .chain([("SHA256SUMS.txt", sha256(sums.as_bytes()))])
        .map(|(name, sha)| {
            format!(
                r#"{{"name":"{name}","digest":"sha256:{sha}","browser_download_url":"{origin}/{name}"}}"#
            )
        })
        .collect();
    let release = format!(
        r#"{{"tag_name":"v{version}","html_url":"https://github.com/DevanshChoubey/tally-oss/releases/tag/v{version}","assets":[{}]}}"#,
        assets.join(",")
    );
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut first = String::new();
            let _read = reader.read_line(&mut first);
            let mut line = String::new();
            while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                line.clear();
            }
            let body = if first.contains("SHA256SUMS") {
                &sums
            } else {
                &release
            };
            let _written = write!(
                stream,
                "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    origin
}
