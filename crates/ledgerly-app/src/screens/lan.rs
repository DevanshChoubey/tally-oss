//! Several computers (round s30, mock `SCREENS.lan`): sharing the open company with other computers
//! on the network, and opening a company another computer shares.
//!
//! Every network use here follows a press of the user: "Share this company", "Open". What the two
//! computers say to each other is `ledgerly_api::lan`; what a copy may do is `ledgerly_api::shared`.

#![allow(clippy::float_arithmetic, reason = "layout in points")]

use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError};

use egui::{Key, Modifiers, RichText};
use ledgerly_api::lan::{self, Code, JoinError, Line, Sharing};
use ledgerly_api::password::Password;
use ledgerly_api::shared::{Guest, Request};
use ledgerly_api::{Api, ApiError};

use crate::i18n::{Tr, t, tf};
use crate::screens::gate;
use crate::shell::{GatewayScreen, KeyHint, spawn_file_job, submit};
use crate::theme::{TEXT_BODY, TEXT_H1, TEXT_H2, TEXT_INPUT, TEXT_META};
use crate::ui::badge::{BadgeKind, badge_with_icon};
use crate::ui::button::{ButtonKind, button, button_icon};
use crate::ui::card::{card, card_flush};
use crate::ui::icon::{self, Icon};
use crate::ui::mock_table::{self, Width};
use crate::ui::note::{NoteKind, note_with_icon};
use crate::ui::page_head::page_head;
use crate::ui::{a11y, bold_font, para, para_text, tokens};
use crate::worker::{ApiWorker, Poll, Ticket};
use crate::{AppCtx, Screen, ScreenAction};

/// The open company as this computer shares it.
#[derive(Debug)]
pub struct Shared {
    /// What the other computers type first.
    pub address: String,
    /// What they type next.
    pub code: String,
    /// The connections; `None` where the capture tool shows the screen.
    live: Option<Sharing>,
    /// The computers shown when there is no connection behind them.
    shown: Vec<Guest>,
}

impl Shared {
    /// A company shown as shared, with no connection behind it (the capture tool).
    #[must_use]
    pub fn shown(address: &str, code: &str, guests: Vec<Guest>) -> Self {
        Self {
            address: address.to_owned(),
            code: code.to_owned(),
            live: None,
            shown: guests,
        }
    }

    fn guests(&self) -> Vec<Guest> {
        self.live.as_ref().map_or_else(
            || self.shown.clone(),
            |live| live.guests().into_iter().map(|(_, g)| g).collect(),
        )
    }
}

/// A company another computer keeps, open on this one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Joined {
    /// Where it is kept.
    pub address: String,
    /// The time the books here are from, when the other computer stopped answering: nothing can be
    /// saved now.
    pub lost: Option<String>,
    /// The time the books here are from, when the other computer started asking for a sign-in
    /// (security control was switched on there): nothing more comes over until the company is
    /// opened again with a user name and password.
    pub sign_in: Option<String>,
}

impl Joined {
    /// Where the copy `api` comes from.
    pub(crate) fn at(api: &Api) -> Self {
        Self {
            address: api.company_file().display().to_string(),
            lost: None,
            sign_in: None,
        }
    }
}

/// Shares the company open on `worker`: on the usual port, or on a free one when that is taken.
fn share(worker: &ApiWorker) -> Result<Shared, String> {
    let any = Ipv4Addr::UNSPECIFIED;
    let host = lan::own_address().unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
    TcpListener::bind((any, lan::PORT))
        .or_else(|_| TcpListener::bind((any, 0)))
        .and_then(|listener| share_on(worker, listener, host))
        .map_err(|e| tf("lan.not_shared", &[("error", &e.to_string())]))
}

/// Shares the company open on `worker` with the callers of `listener`, which the other computers
/// reach at `host`.
///
/// # Errors
/// The operating system's, when the listener cannot be used.
pub fn share_on(
    worker: &ApiWorker,
    listener: TcpListener,
    host: IpAddr,
) -> std::io::Result<Shared> {
    let door = worker.door();
    let answer = move |guest: Guest, request: Request| {
        door.run(move |api| {
            let mut guest = guest;
            let stood_at = api.head();
            let reply = api.answer(&mut guest, request);
            // The guest saved, or another program on this file had and the answer read it.
            if api.head() != stood_at {
                submit::note_changed();
            }
            (guest, reply)
        })
    };
    let live = lan::share(listener, Code::new(), Arc::new(answer))?;
    Ok(Shared {
        address: SocketAddr::new(host, live.port()).to_string(),
        code: live.code().text(),
        live: Some(live),
        shown: Vec::new(),
    })
}

/// What a press asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Want {
    Share,
    Stop,
    Yes,
    No,
    Leave,
}

/// The "Several computers" screen.
#[derive(Debug, Default)]
pub struct LanScreen {
    /// Whether the company has no security control, and whether this user may share it.
    asked: Option<Ticket<(bool, Result<(), String>)>>,
    secured: Option<bool>,
    refused: Option<String>,
    /// "Stop sharing?" is on screen.
    stopping: bool,
    /// What the keys did when the screen was last drawn, for the key bar.
    shown: Shows,
}

/// What the screen shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Shows {
    #[default]
    Off,
    On,
    Asking,
    Joined,
}

impl LanScreen {
    /// The question whether to stop sharing, as Alt+X asks it (the capture tool).
    #[must_use]
    pub fn asking_to_stop(mut self) -> Self {
        self.stopping = true;
        self
    }

    fn tick(&mut self, ctx: &AppCtx) {
        if self.secured.is_none()
            && self.asked.is_none()
            && let Some(worker) = &ctx.api
        {
            self.asked = Some(worker.run(|api| {
                (
                    api.security_enabled(),
                    api.may_share().map_err(|e| e.to_string()),
                )
            }));
        }
        if let Some(ticket) = self.asked.as_mut()
            && let Poll::Ready((secured, may)) = ticket.poll()
        {
            self.asked = None;
            self.secured = Some(secured);
            self.refused = may.err();
        }
    }

    fn keys_pressed(&self, ui: &egui::Ui, ctx: &AppCtx) -> Option<Want> {
        let press = |m, k| ui.input_mut(|i| i.consume_key(m, k));
        if self.stopping {
            if press(Modifiers::NONE, Key::Enter) {
                return Some(Want::Yes);
            }
            return press(Modifiers::NONE, Key::Escape).then_some(Want::No);
        }
        if ctx.joined.is_some() {
            return press(Modifiers::ALT, Key::X).then_some(Want::Leave);
        }
        if ctx.shared.is_some() {
            return press(Modifiers::ALT, Key::X).then_some(Want::Stop);
        }
        press(Modifiers::NONE, Key::Enter).then_some(Want::Share)
    }

    fn apply(&mut self, want: Want, ctx: &mut AppCtx) {
        match want {
            Want::Share => {
                if self.refused.is_none()
                    && let Some(worker) = &ctx.api
                {
                    match share(worker) {
                        Ok(shared) => ctx.shared = Some(shared),
                        Err(why) => self.refused = Some(why),
                    }
                }
            }
            Want::Stop => {
                self.stopping = ctx.shared.as_ref().is_some_and(|s| !s.guests().is_empty());
                if !self.stopping {
                    ctx.shared = None;
                }
            }
            Want::Yes => {
                self.stopping = false;
                ctx.shared = None;
            }
            Want::No => self.stopping = false,
            Want::Leave => {
                ctx.joined = None;
                ctx.books = None;
                if let Some(worker) = ctx.api.take() {
                    let _stopping = std::thread::spawn(move || {
                        crate::open_company::close_company(worker);
                    });
                }
                submit::note_changed();
            }
        }
    }

    /// The company is not shared.
    fn draw_off(&self, ui: &mut egui::Ui) -> Option<Want> {
        let mut want = None;
        narrow(ui, 720.0, |ui| {
            title(ui, &t("lan.off.title"));
            meta(ui, &t("lan.off.text"));
            ui.add_space(12.0);
            said(ui, NoteKind::Info, Icon::Info, &t("lan.off.copy"));
            if self.secured == Some(false) {
                ui.add_space(12.0);
                said(ui, NoteKind::Warn, Icon::Users, &t("lan.off.unsecured"));
            }
            if let Some(why) = &self.refused {
                ui.add_space(12.0);
                said(ui, NoteKind::Bad, Icon::Alert, why);
            }
            ui.add_space(12.0);
            let icon = Some(Icon::Link);
            let label = t("lan.share");
            if button_icon(ui, icon, &label, Some("Enter"), ButtonKind::Primary).clicked() {
                want = Some(Want::Share);
            }
        });
        want
    }

    /// The address and the code, and the computers connected.
    fn draw_on(&self, ui: &mut egui::Ui, shared: &Shared) -> Option<Want> {
        let guests = shared.guests();
        let mut want = None;
        ui.columns(2, |halves| {
            let [left, right] = halves else { return };
            card(left, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    title(ui, &t("lan.on.title"));
                    badge_with_icon(ui, BadgeKind::Ok, &t("lan.on.badge"), Some(Icon::Check));
                });
                meta(ui, &t("lan.on.text"));
                ui.add_space(8.0);
                for (name, value) in [
                    (t("lan.address"), &shared.address),
                    (t("lan.code"), &shared.code),
                ] {
                    ui.horizontal(|ui| {
                        let (cell, _) =
                            ui.allocate_exact_size(egui::vec2(120.0, 32.0), egui::Sense::hover());
                        ui.painter().text(
                            cell.left_center() + egui::vec2(8.0, 0.0),
                            egui::Align2::LEFT_CENTER,
                            &name,
                            egui::FontId::proportional(TEXT_BODY),
                            tokens(ui).text_2,
                        );
                        let mono = egui::FontId::monospace(TEXT_INPUT);
                        ui.add(
                            egui::Label::new(
                                RichText::new(value).font(mono).color(tokens(ui).text),
                            )
                            .selectable(true),
                        );
                    });
                }
                ui.add_space(8.0);
                meta(ui, &t("lan.on.ends"));
                ui.add_space(12.0);
                want = if self.stopping {
                    stop_question(ui, guests.len())
                } else {
                    button(ui, &t("lan.stop"), Some("Alt+X"), ButtonKind::Secondary)
                        .clicked()
                        .then_some(Want::Stop)
                };
            });
            card_flush(right, |ui| draw_guests(ui, &guests));
        });
        want
    }
}

fn stop_question(ui: &mut egui::Ui, guests: usize) -> Option<Want> {
    let mut want = None;
    note_with_icon(ui, NoteKind::Warn, Icon::Alert, |ui, ink| {
        ui.vertical(|ui| {
            let text = if guests == 1 {
                t("lan.stop.text_one")
            } else {
                tf("lan.stop.text", &[("count", &guests.to_string())])
            };
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let bold = bold_font(ui, TEXT_BODY);
                ui.label(RichText::new(t("lan.stop.ask")).font(bold).color(ink));
                ui.label(para_text(&text, TEXT_BODY, ink));
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if button(ui, &t("lan.stop.yes"), Some("Enter"), ButtonKind::Secondary).clicked() {
                    want = Some(Want::Yes);
                }
                if button(ui, &t("lan.stop.no"), Some("Esc"), ButtonKind::Secondary).clicked() {
                    want = Some(Want::No);
                }
            });
        });
    });
    want
}

/// The computers connected now.
fn draw_guests(ui: &mut egui::Ui, guests: &[Guest]) {
    ui.set_min_width(ui.available_width());
    ui.add_space(16.0);
    ui.horizontal(|ui| {
        ui.add_space(16.0);
        title(ui, &t("lan.guests"));
    });
    ui.add_space(8.0);
    if guests.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            meta(ui, &t("lan.guests.none"));
        });
        ui.add_space(16.0);
        return;
    }
    let heads = [
        t("lan.guests.computer"),
        t("lan.guests.user"),
        t("lan.guests.since"),
    ];
    let rows = guests
        .iter()
        .map(|g| {
            vec![
                mock_table::text(&g.computer),
                mock_table::muted_owned(g.user_name.clone().unwrap_or_default()),
                mock_table::muted_owned(g.since.map_or_else(String::new, clock_text)),
            ]
        })
        .collect();
    mock_table::table(
        ui,
        &[Width::Rest, Width::Rest, Width::Rest],
        Some(&heads.each_ref().map(String::as_str)),
        rows,
    );
}

/// A time of day as the screens say it (India Standard Time, as the dates are).
pub(crate) fn clock_text(at: time::OffsetDateTime) -> String {
    let at = time::UtcOffset::from_hms(5, 30, 0).map_or(at, |india| at.to_offset(india));
    format!("{:02}:{:02}", at.hour(), at.minute())
}

fn title(ui: &mut egui::Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .font(bold_font(ui, TEXT_H2))
            .color(tokens(ui).text),
    );
}

fn meta(ui: &mut egui::Ui, text: &str) {
    let ink = tokens(ui).text_2;
    para(ui, text, TEXT_META, ink);
}

fn said(ui: &mut egui::Ui, kind: NoteKind, icon: Icon, text: &str) {
    note_with_icon(ui, kind, icon, |ui, ink| {
        ui.add(egui::Label::new(para_text(text, TEXT_BODY, ink)).wrap());
    });
}

/// "Open a company shared by another computer", under a list of companies. Whether it was pressed.
pub(crate) fn join_line(ui: &mut egui::Ui) -> bool {
    let text = t("lan.join.line");
    let ink = tokens(ui).text_2;
    let row = ui
        .horizontal(|ui| {
            icon::icon_sized(ui, Icon::Link, ink, 16.0);
            ui.label(RichText::new(&text).size(TEXT_BODY).color(ink));
            crate::ui::keycap::keycap(ui, "Ctrl+J");
        })
        .response
        .interact(egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    a11y::name(ui, &row, egui::Role::Button, &text);
    row.clicked()
}

/// A card at most `width` wide.
fn narrow(ui: &mut egui::Ui, width: f32, add: impl FnOnce(&mut egui::Ui)) {
    ui.vertical(|ui| {
        ui.set_max_width(width.min(ui.available_width()));
        card(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add(ui);
        });
    });
}

impl Screen for LanScreen {
    fn title(&self, tr: &Tr) -> String {
        tr.t("lan.title")
    }

    fn keys(&self, tr: &Tr) -> Vec<KeyHint> {
        let mut keys = vec![KeyHint::new("", tr.t("lan.title"))];
        keys.extend(match self.shown {
            Shows::Off => vec![KeyHint::new("Enter", tr.t("lan.share.key"))],
            Shows::On => vec![KeyHint::new("Alt+X", tr.t("lan.stop"))],
            Shows::Asking => vec![
                KeyHint::new("Enter", tr.t("lan.stop")),
                KeyHint::new("Esc", tr.t("lan.keep")),
            ],
            Shows::Joined => vec![KeyHint::new("Alt+X", tr.t("lan.joined.key"))],
        });
        keys
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut AppCtx) -> ScreenAction {
        self.tick(ctx);
        self.shown = match (&ctx.joined, &ctx.shared) {
            (Some(_), _) => Shows::Joined,
            (None, Some(_)) if self.stopping => Shows::Asking,
            (None, Some(_)) => Shows::On,
            (None, None) => Shows::Off,
        };
        let keyed = self.keys_pressed(ui, ctx);
        let sub = if ctx.joined.is_some() {
            "lan.sub.joined"
        } else {
            "lan.sub"
        };
        page_head(ui, &t("lan.title"), Some(&t(sub)), |_| {});
        let drawn = if let Some(joined) = &ctx.joined {
            let name = ctx
                .books
                .as_ref()
                .map_or_else(String::new, |b| b.company.name.clone());
            let mut want = None;
            narrow(ui, 720.0, |ui| {
                title(ui, &tf("lan.joined.title", &[("company", &name)]));
                meta(ui, &tf("lan.joined.text", &[("address", &joined.address)]));
                ui.add_space(12.0);
                let label = t("lan.joined.close");
                if button(ui, &label, Some("Alt+X"), ButtonKind::Secondary).clicked() {
                    want = Some(Want::Leave);
                }
            });
            want
        } else if let Some(shared) = &ctx.shared {
            // The list follows the computers that come and go.
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs(1));
            self.draw_on(ui, shared)
        } else {
            self.draw_off(ui)
        };
        if let Some(want) = keyed.or(drawn) {
            self.apply(want, ctx);
        }
        ScreenAction::Stay
    }
}

/// This computer's name, for the list on the other one.
fn computer_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .or_else(|_| std::fs::read_to_string("/etc/hostname"))
        .map(|name| name.trim().to_owned())
        .ok()
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| t("lan.a_computer"))
}

/// What a first try to open a shared company came to.
enum Reached {
    /// The company, open.
    Company(Box<Api>),
    /// The company uses security control: a user signs in before anything of it comes over.
    SignIn,
}

/// Reaches the computer at `address`, in words for the user when it cannot.
fn reach(address: &str, code: &str, computer: &str) -> Result<Line, String> {
    let wrong = || t("lan.join.wrong_code");
    let code = Code::read(code).ok_or_else(wrong)?;
    Line::connect(address, code, computer).map_err(|e| match e {
        JoinError::NoAnswer => tf("lan.join.no_answer", &[("address", address)]),
        JoinError::WrongCode => wrong(),
        JoinError::Refused(why) => why,
    })
}

/// The API's words as a sentence: a capital first, a full stop last (as the gate's refusals).
fn sentence(e: &ApiError) -> String {
    let words = e.to_string();
    let mut chars = words.chars();
    let mut out = chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect::<String>()
    });
    if !out.ends_with(['.', '!', '?']) {
        out.push('.');
    }
    out
}

/// Opens the company shared at `address`, or says that a user signs in first.
fn join(address: &str, code: &str, computer: &str) -> Result<Reached, String> {
    let line = reach(address, code, computer)?;
    if line.sign_in_needed() {
        return Ok(Reached::SignIn);
    }
    Api::open_shared(address, Box::new(line))
        .map(|api| Reached::Company(Box::new(api)))
        .map_err(|e: ApiError| sentence(&e))
}

/// Opens the company shared at `address` with `user` signed in.
fn join_signed_in(
    address: &str,
    code: &str,
    computer: &str,
    user: &str,
    password: &Password,
) -> Result<Reached, String> {
    let line = reach(address, code, computer)?;
    Api::open_shared_signed_in(address, Box::new(line), user, password)
        .map(|api| Reached::Company(Box::new(api)))
        .map_err(|e: ApiError| sentence(&e))
}

/// What [`JoinScreen`] asks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Step {
    /// The address and the code.
    #[default]
    Address,
    /// A user name and password: the company uses security control.
    SignIn,
}

/// "Open a shared company": the address and the code, a sign-in when the company uses security
/// control, then the company.
#[derive(Default)]
pub struct JoinScreen {
    address: String,
    code: String,
    job: Option<Receiver<Result<Reached, String>>>,
    /// Keeps the job of [`Self::connecting`] waiting.
    never: Option<Sender<Result<Reached, String>>>,
    error: Option<String>,
    opened: bool,
    /// The first field has had the keyboard once.
    focused: bool,
    /// What is asked: the address and the code, or (the other computer asked) a sign-in.
    step: Step,
    user: String,
    password: String,
    /// A sign-in was refused: the keyboard goes back to the password.
    again: bool,
}

impl std::fmt::Debug for JoinScreen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JoinScreen")
            .field("address", &self.address)
            .field("step", &self.step)
            .finish_non_exhaustive()
    }
}

impl JoinScreen {
    /// The screen with this typed, and the last try refused for `error` (the capture tool).
    #[must_use]
    pub fn typed(address: &str, code: &str, error: Option<String>) -> Self {
        Self {
            address: address.to_owned(),
            code: code.to_owned(),
            error,
            ..Self::default()
        }
    }

    /// The same screen asking for a user name and password, with `user` typed (the capture
    /// tool). A password is shown as typed only as its dots.
    #[must_use]
    pub fn signing_in(mut self, user: &str, password: &str) -> Self {
        self.step = Step::SignIn;
        user.clone_into(&mut self.user);
        password.clone_into(&mut self.password);
        self
    }

    /// The same screen waiting for the other computer (the capture tool).
    #[must_use]
    pub fn connecting(mut self) -> Self {
        let (never, job) = std::sync::mpsc::channel();
        self.job = Some(job);
        self.never = Some(never);
        self
    }

    fn signs_in(&self) -> bool {
        self.step == Step::SignIn
    }

    fn ready(&self) -> bool {
        let typed = if self.signs_in() {
            !self.user.trim().is_empty() && !self.password.is_empty()
        } else {
            !self.address.trim().is_empty() && !self.code.trim().is_empty()
        };
        self.job.is_none() && typed
    }

    fn open(&mut self) {
        self.error = None;
        let (address, code) = (self.address.trim().to_owned(), self.code.clone());
        let computer = computer_name();
        let tr = crate::i18n::current();
        let signed = self.signs_in().then(|| {
            (
                self.user.trim().to_owned(),
                Password::new(std::mem::take(&mut self.password)),
            )
        });
        match spawn_file_job(move || {
            crate::i18n::set_current(&tr);
            match signed {
                Some((user, password)) => {
                    join_signed_in(&address, &code, &computer, &user, &password)
                }
                None => join(&address, &code, &computer),
            }
        }) {
            Ok(rx) => self.job = Some(rx),
            Err(why) => self.error = Some(why),
        }
    }

    /// Takes a finished try: the company opens, or its sign-in is asked.
    fn collect(&mut self, ctx: &mut AppCtx) -> Option<ScreenAction> {
        let answer = match self.job.as_ref()?.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(t("lan.join.stopped")),
        };
        self.job = None;
        let opened = match answer {
            Ok(Reached::SignIn) => {
                self.step = Step::SignIn;
                self.focused = false;
                return None;
            }
            Ok(Reached::Company(api)) => {
                let path = api.company_file().to_path_buf();
                gate::after_open(ctx, *api, Some(path), None)
            }
            Err(why) => Err(why),
        };
        match opened {
            Ok(Some(gate)) => return Some(ScreenAction::Push(Box::new(gate))),
            Ok(None) => {
                ctx.reset_to_home = true;
                self.opened = true;
            }
            Err(why) => {
                self.again = self.signs_in();
                self.error = Some(why);
            }
        }
        None
    }

    /// The address and the code, or the user name and the password.
    fn fields(&mut self, ui: &mut egui::Ui) {
        let first = !std::mem::replace(&mut self.focused, true);
        let signing_in = self.signs_in();
        ui.columns(2, |halves| {
            let [left, right] = halves else { return };
            let (one, two) = if signing_in {
                let user = field(
                    left,
                    &crate::i18n::lit("User name"),
                    &mut self.user,
                    "",
                    false,
                );
                let label = crate::i18n::lit("Password");
                (user, field(right, &label, &mut self.password, "", true))
            } else {
                let label = t("lan.address");
                let address = field(left, &label, &mut self.address, "192.168.1.20:47115", false);
                (
                    address,
                    field(right, &t("lan.code"), &mut self.code, "", false),
                )
            };
            if first {
                one.request_focus();
            }
            if std::mem::take(&mut self.again) {
                two.request_focus();
            }
            // Enter on the first field goes on to the second while it is empty.
            let empty = if signing_in {
                self.password.is_empty()
            } else {
                self.code.trim().is_empty()
            };
            if one.lost_focus() && left.input(|i| i.key_pressed(Key::Enter)) && empty {
                two.request_focus();
            }
        });
    }

    fn draw(&mut self, ui: &mut egui::Ui) -> (bool, bool) {
        let (mut open, mut back) = (false, false);
        ui.set_width(ui.available_width().min(620.0));
        card(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let h1 = bold_font(ui, TEXT_H1);
            ui.label(
                RichText::new(t("lan.join.title"))
                    .font(h1)
                    .color(tokens(ui).text),
            );
            ui.add_space(6.0);
            if self.signs_in() {
                let address = self.address.trim();
                meta(ui, &tf("lan.join.sign_in_text", &[("address", address)]));
            } else {
                meta(ui, &t("lan.join.text"));
            }
            ui.add_space(14.0);
            if let Some(error) = &self.error {
                said(ui, NoteKind::Bad, Icon::Alert, error);
                ui.add_space(12.0);
            }
            self.fields(ui);
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.add_enabled_ui(self.ready(), |ui| {
                    open = if self.signs_in() {
                        let label = crate::i18n::lit("Sign in");
                        let kind = ButtonKind::Primary;
                        button_icon(ui, Some(Icon::Users), &label, Some("Enter"), kind).clicked()
                    } else {
                        let label = crate::i18n::lit("Open");
                        button(ui, &label, Some("Enter"), ButtonKind::Primary).clicked()
                    };
                });
                let label = crate::i18n::lit("Back");
                back = button(ui, &label, Some("Esc"), ButtonKind::Secondary).clicked();
            });
            if self.job.is_some() {
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    let ink = tokens(ui).text_2;
                    icon::icon(ui, Icon::Clock, ink);
                    let text = tf("lan.join.connecting", &[("address", self.address.trim())]);
                    let shown = ui.label(para_text(&text, TEXT_BODY, ink));
                    a11y::name(ui, &shown, egui::Role::Status, &text);
                });
            }
        });
        (open, back)
    }
}

/// A labelled one-line field; `secret` shows dots for what is typed.
fn field(
    ui: &mut egui::Ui,
    label: &str,
    text: &mut String,
    hint: &str,
    secret: bool,
) -> egui::Response {
    let ink = tokens(ui).text_2;
    ui.label(RichText::new(label).size(TEXT_META).color(ink));
    a11y::text_edit(
        ui,
        label,
        crate::ui::form::line(text)
            .hint_text(hint)
            .password(secret)
            .desired_width(ui.available_width()),
    )
}

impl Screen for JoinScreen {
    fn title(&self, tr: &Tr) -> String {
        tr.t("lan.join.title")
    }

    fn keys(&self, tr: &Tr) -> Vec<KeyHint> {
        let enter = if self.signs_in() { "Sign in" } else { "Open" };
        vec![
            KeyHint::new("", tr.t("lan.join.title")),
            KeyHint::new("Enter", tr.lit(enter)),
        ]
    }

    fn shows_breadcrumbs(&self) -> bool {
        false
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut AppCtx) -> ScreenAction {
        if let Some(action) = self.collect(ctx) {
            return action;
        }
        if std::mem::take(&mut self.opened) {
            return ScreenAction::Replace(Box::new(GatewayScreen::new()));
        }
        if self.job.is_some() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        let entered = self.ready() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
        // Esc on the sign-in goes back to the address and the code, not off the screen.
        let esc = self.signs_in() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        ui.add_space(40.0);
        let side = ((ui.available_width() - 620.0) / 2.0).max(0.0);
        let (open, back) = ui
            .horizontal_top(|ui| {
                ui.add_space(side);
                ui.vertical(|ui| self.draw(ui)).inner
            })
            .inner;
        if entered || (open && self.ready()) {
            self.open();
        }
        if (back || esc) && self.signs_in() {
            // Back from the sign-in is back to the address and the code.
            self.step = Step::Address;
            self.password.clear();
            self.error = None;
            self.focused = false;
        } else if back {
            return ScreenAction::Pop;
        }
        ScreenAction::Stay
    }
}
