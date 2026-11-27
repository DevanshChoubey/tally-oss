//! Users and security (S23, mock `SCREENS.security` states `users`, `off`, `encrypt` and
//! `recovery-key`): who may open the company and what each level may do, switching security
//! control on, and encrypting the company file.
//!
//! The rules are the security control's (`ledgerly_api::security`, read from the product's help
//! pages on security levels and user management); this screen only lays them out and calls the
//! API. Creating and altering users and levels is in the API and the command line, not on this
//! screen yet (PARITY-GAPS, S23).
//!
//! Every call runs on the API worker. Passwords stay in the screen's fields until submitted and
//! are never logged; the recovery key is shown once and dropped when the user leaves the view.

#![allow(clippy::float_arithmetic, reason = "layout in points")]

use egui::{Key, Modifiers, RichText};
use ledgerly_api::security::{AUDITOR, Access, DATA_ENTRY, OWNER, SecurityLevel};
use ledgerly_api::{Password, RecoveryKey, UserAccount};

use crate::i18n::Tr;
use crate::screen::SignedIn;
use crate::shell::KeyHint;
use crate::theme::{TEXT_BODY, TEXT_META};
use crate::ui::button::{ButtonKind, button_icon};
use crate::ui::card::{card, card_flush};
use crate::ui::icon::Icon;
use crate::ui::mock_table::{self, Width, panel_title};
use crate::ui::note::{NoteKind, note};
use crate::ui::page_head::page_head;
use crate::ui::{a11y, bold_font, para, tokens};
use crate::worker::{Poll, Ticket};
use crate::{AppCtx, Screen, ScreenAction};

/// What the screen shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    /// The users and levels, or "security control is off".
    Users,
    /// The vault password, twice.
    Encrypt,
    /// The recovery key, shown once.
    RecoveryKey,
}

/// What the company's security looks like, read on the worker.
#[derive(Debug, Clone)]
struct Snapshot {
    enabled: bool,
    encrypted: bool,
    users: Vec<UserAccount>,
    levels: Vec<SecurityLevel>,
    me: Option<UserAccount>,
}

/// The answer of a change.
enum Done {
    /// Security control is on; the administrator is signed in.
    Enabled(Result<UserAccount, String>),
    /// The file is encrypted; the key to show.
    Encrypted(Result<RecoveryKey, String>),
}

/// The recovery key on screen.
enum Shown {
    /// The key the API returned.
    Real(RecoveryKey),
    /// A fixed key for the capture tool's photograph; never produced by encrypting.
    Sample(&'static str),
}

impl Shown {
    fn text(&self) -> &str {
        match self {
            Self::Real(key) => key.expose(),
            Self::Sample(text) => text,
        }
    }
}

/// The Users and security screen.
pub struct SecurityScreen {
    view: View,
    snapshot: Option<Snapshot>,
    load: Option<Ticket<Result<Snapshot, String>>>,
    job: Option<Ticket<Done>>,
    admin_name: String,
    admin_password: String,
    vault_password: String,
    vault_again: String,
    key: Option<Shown>,
    error: Option<String>,
    selected: usize,
}

impl std::fmt::Debug for SecurityScreen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SecurityScreen")
            .field("view", &self.view)
            .finish_non_exhaustive()
    }
}

impl Default for SecurityScreen {
    fn default() -> Self {
        Self {
            view: View::Users,
            snapshot: None,
            load: None,
            job: None,
            admin_name: String::new(),
            admin_password: String::new(),
            vault_password: String::new(),
            vault_again: String::new(),
            key: None,
            error: None,
            selected: 0,
        }
    }
}

impl SecurityScreen {
    /// The screen at the vault password form (mock `security.encrypt`).
    #[must_use]
    pub fn at_encrypt() -> Self {
        Self {
            view: View::Encrypt,
            ..Self::default()
        }
    }

    /// The screen showing `key` as the recovery key, for the capture tool's photograph of mock
    /// `security.recovery-key` only. The app shows the key the API returns.
    #[must_use]
    pub fn showing_sample_key(key: &'static str) -> Self {
        Self {
            view: View::RecoveryKey,
            key: Some(Shown::Sample(key)),
            ..Self::default()
        }
    }

    /// Fills the vault password fields as typing does (tests and the capture tool).
    pub fn type_vault_password(&mut self, password: &str, again: &str) {
        password.clone_into(&mut self.vault_password);
        again.clone_into(&mut self.vault_again);
    }

    /// Fills the administrator fields as typing does.
    pub fn type_admin(&mut self, name: &str, password: &str) {
        name.clone_into(&mut self.admin_name);
        password.clone_into(&mut self.admin_password);
    }

    /// Presses Enter on the current view (tests and the capture tool). Needs the company on
    /// `ctx`'s worker; the next frames collect the answer.
    pub fn submit_with(&mut self, ctx: &AppCtx) {
        let _ = self.act(Want::Submit, ctx);
    }

    /// The refusal shown, if any.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// The recovery key on screen, if any.
    #[must_use]
    pub fn recovery_key(&self) -> Option<&str> {
        self.key.as_ref().map(Shown::text)
    }

    /// Whether a read or a change is running on the worker.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.load.is_some() || self.job.is_some()
    }

    /// The user names listed, top first; empty until read.
    #[must_use]
    pub fn user_names(&self) -> Vec<String> {
        self.snapshot.as_ref().map_or_else(Vec::new, |s| {
            s.users.iter().map(|u| u.name.clone()).collect()
        })
    }

    /// Whether security control is on, once read.
    #[must_use]
    pub fn security_on(&self) -> Option<bool> {
        self.snapshot.as_ref().map(|s| s.enabled)
    }

    fn reload(&mut self, ctx: &AppCtx) {
        let Some(worker) = ctx.api.as_ref() else {
            self.error = Some("No company is open.".to_owned());
            return;
        };
        self.load = Some(worker.run(|api| {
            let users = if api.security_enabled() {
                api.users()
            } else {
                Vec::new()
            };
            Ok(Snapshot {
                enabled: api.security_enabled(),
                encrypted: api.is_encrypted(),
                users,
                levels: api.security_levels(),
                me: api.signed_in(),
            })
        }));
    }

    fn poll(&mut self, ctx: &mut AppCtx) {
        if let Some(ticket) = self.load.as_mut() {
            match ticket.poll() {
                Poll::Pending => {}
                Poll::Ready(Ok(snapshot)) => {
                    self.load = None;
                    self.snapshot = Some(snapshot);
                }
                Poll::Ready(Err(reason)) => {
                    self.load = None;
                    self.error = Some(reason);
                }
                Poll::Taken | Poll::Lost => {
                    self.load = None;
                    self.error = Some("The company could not be read; open it again.".to_owned());
                }
            }
        }
        let Some(ticket) = self.job.as_mut() else {
            return;
        };
        match ticket.poll() {
            Poll::Pending => {}
            Poll::Ready(done) => {
                self.job = None;
                self.finish(done, ctx);
            }
            Poll::Taken | Poll::Lost => {
                self.job = None;
                self.error = Some("The change was not made; the worker stopped.".to_owned());
            }
        }
    }

    fn finish(&mut self, done: Done, ctx: &mut AppCtx) {
        match done {
            Done::Enabled(Ok(admin)) => {
                self.admin_password.clear();
                ctx.signed_in = Some(SignedIn {
                    name: admin.name,
                    level: admin.level,
                });
                crate::shell::submit::note_changed();
                self.reload(ctx);
            }
            Done::Encrypted(Ok(key)) => {
                self.vault_password.clear();
                self.vault_again.clear();
                self.key = Some(Shown::Real(key));
                self.view = View::RecoveryKey;
                self.reload(ctx);
            }
            Done::Enabled(Err(reason)) | Done::Encrypted(Err(reason)) => {
                self.error = Some(reason);
            }
        }
    }

    fn enable(&mut self, ctx: &AppCtx) {
        let Some(worker) = ctx.api.as_ref() else {
            return;
        };
        let name = self.admin_name.trim().to_owned();
        let password = Password::new(&self.admin_password);
        self.error = None;
        self.job = Some(worker.run(move |api| {
            Done::Enabled(
                api.enable_security(&name, &password)
                    .map_err(|e| sentence(&e.to_string()))
                    .and_then(|_| {
                        api.signed_in()
                            .ok_or_else(|| "The administrator is not signed in.".to_owned())
                    }),
            )
        }));
    }

    fn encrypt(&mut self, ctx: &AppCtx) {
        if self.vault_password != self.vault_again {
            self.error = Some("The two passwords are not the same.".to_owned());
            return;
        }
        let Some(worker) = ctx.api.as_ref() else {
            return;
        };
        let password = self.vault_password.clone();
        self.error = None;
        self.job = Some(worker.run(move |api| {
            Done::Encrypted(
                api.encrypt_company(&password)
                    .map_err(|e| sentence(&e.to_string())),
            )
        }));
    }

    fn take_keys(&mut self, ui: &egui::Ui) -> Option<Want> {
        // Read before `input_mut`: asking the context inside its input lock deadlocks.
        let typing = ui.ctx().text_edit_focused();
        ui.input_mut(|i| {
            if self.view == View::Users && i.consume_key(Modifiers::ALT, Key::E) {
                return Some(Want::ToEncrypt);
            }
            if self.view == View::Users && !typing {
                if i.consume_key(Modifiers::NONE, Key::J)
                    || i.consume_key(Modifiers::NONE, Key::ArrowDown)
                {
                    return Some(Want::Move(1));
                }
                if i.consume_key(Modifiers::NONE, Key::K)
                    || i.consume_key(Modifiers::NONE, Key::ArrowUp)
                {
                    return Some(Want::Move(-1));
                }
            }
            if self.view != View::Users && i.consume_key(Modifiers::NONE, Key::Escape) {
                return Some(Want::Back);
            }
            i.consume_key(Modifiers::NONE, Key::Enter)
                .then_some(Want::Submit)
        })
    }

    fn act(&mut self, want: Want, ctx: &AppCtx) -> ScreenAction {
        match want {
            Want::ToEncrypt => {
                self.error = None;
                self.view = View::Encrypt;
            }
            Want::Move(by) => {
                let last = self.user_names().len().saturating_sub(1);
                self.selected = self.selected.saturating_add_signed(by).min(last);
            }
            Want::Back => {
                self.error = None;
                self.key = None;
                self.view = View::Users;
            }
            Want::Submit => match self.view {
                View::Users => {
                    if self.snapshot.as_ref().is_some_and(|s| !s.enabled) {
                        self.enable(ctx);
                    }
                }
                View::Encrypt => self.encrypt(ctx),
                View::RecoveryKey => {
                    self.key = None;
                    self.view = View::Users;
                }
            },
        }
        ScreenAction::Stay
    }

    fn draw_off(&mut self, ui: &mut egui::Ui) -> Option<Want> {
        let t = tokens(ui);
        let mut want = None;
        ui.set_max_width(640.0);
        card(ui, |ui| {
            panel_title(ui, None, "Security control is off");
            para(
                ui,
                "Anyone who opens this company file may read and change everything. Switch security control on to give each person a user name, a password and a level.",
                TEXT_META,
                t.text_2,
            );
            ui.add_space(12.0);
            ui.columns(2, |cols| {
                if let [left, right] = cols {
                    field(left, "Administrator name", &mut self.admin_name, false);
                    field(
                        right,
                        "Administrator password",
                        &mut self.admin_password,
                        true,
                    );
                }
            });
            self.draw_error(ui);
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if button_icon(
                    ui,
                    Some(Icon::Users),
                    "Switch security control on",
                    Some("Enter"),
                    ButtonKind::Primary,
                )
                .clicked()
                {
                    want = Some(Want::Submit);
                }
                if button_icon(
                    ui,
                    None,
                    "Encrypt the company file",
                    Some("Alt+E"),
                    ButtonKind::Secondary,
                )
                .clicked()
                {
                    want = Some(Want::ToEncrypt);
                }
            });
        });
        want
    }

    fn draw_users(&mut self, ui: &mut egui::Ui, snapshot: &Snapshot) -> Option<Want> {
        if !snapshot.enabled {
            return self.draw_off(ui);
        }
        let t = tokens(ui);
        let want = None;
        ui.columns(2, |cols| {
            if let [left, right] = cols {
                card_flush(left, |ui| {
                    let mut rows: Vec<Vec<mock_table::Cell<'_>>> = snapshot
                        .users
                        .iter()
                        .map(|u| {
                            vec![
                                bold_cell(&u.name),
                                mock_table::text(&u.level),
                                mock_table::muted(if u.active {
                                    "Active"
                                } else {
                                    "Inactive: cannot sign in"
                                }),
                            ]
                        })
                        .collect();
                    let count = format!("{} users", snapshot.users.len());
                    rows.push(vec![
                        bold_cell_owned(count),
                        mock_table::text(""),
                        mock_table::text(""),
                    ]);
                    let selected = Some(self.selected.min(snapshot.users.len().saturating_sub(1)));
                    mock_table::table_rows(
                        ui,
                        &[Width::Rest, Width::Rest, Width::Rest],
                        Some(&["User", "Level", "Status"]),
                        rows,
                        selected,
                    );
                });
                card_flush(right, |ui| {
                    let rows = snapshot
                        .levels
                        .iter()
                        .map(|level| {
                            let (allow, disallow) = lists(level);
                            vec![
                                level_cell(&level.name, describe(level)),
                                muted_owned(allow),
                                muted_owned(disallow),
                            ]
                        })
                        .collect();
                    mock_table::table(
                        ui,
                        &[Width::Rest, Width::Fixed(150.0), Width::Fixed(120.0)],
                        Some(&["Level", "Allow", "Disallow"]),
                        rows,
                    );
                });
            }
        });
        ui.add_space(10.0);
        let me = snapshot.me.as_ref().map_or_else(
            || "Nobody is signed in.".to_owned(),
            |me| format!("Signed in as {}, {}.", me.name, me.level),
        );
        let vault = if snapshot.encrypted {
            "The company file is encrypted."
        } else {
            "The company file is not encrypted: Alt+E encrypts it."
        };
        para(ui, &format!("{me} {vault}"), TEXT_META, t.text_2);
        self.draw_error(ui);
        want
    }

    fn draw_encrypt(&mut self, ui: &mut egui::Ui) -> Option<Want> {
        let t = tokens(ui);
        let mut want = None;
        ui.set_max_width(640.0);
        card(ui, |ui| {
            panel_title(ui, None, "Vault password");
            para(
                ui,
                "The whole file is encrypted. Anyone opening it needs this password or the recovery key shown next. Without both, the books cannot be read by anyone.",
                TEXT_META,
                t.text_2,
            );
            ui.add_space(12.0);
            ui.columns(2, |cols| {
                if let [left, right] = cols {
                    field(left, "Vault password", &mut self.vault_password, true);
                    field(right, "Vault password again", &mut self.vault_again, true);
                }
            });
            self.draw_error(ui);
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if button_icon(
                    ui,
                    Some(Icon::Lock),
                    "Encrypt",
                    Some("Enter"),
                    ButtonKind::Primary,
                )
                .clicked()
                {
                    want = Some(Want::Submit);
                }
                if button_icon(ui, None, "Back", Some("Esc"), ButtonKind::Secondary).clicked() {
                    want = Some(Want::Back);
                }
            });
            if self.job.is_some() {
                ui.add_space(8.0);
                para(ui, "Encrypting the company file...", TEXT_META, t.text_3);
            }
        });
        want
    }

    fn draw_key(&self, ui: &mut egui::Ui) -> Option<Want> {
        let t = tokens(ui);
        let mut want = None;
        ui.set_max_width(640.0);
        card(ui, |ui| {
            panel_title(ui, None, "Write down the recovery key");
            note(
                ui,
                NoteKind::Ok,
                "The company file is encrypted. It now opens only with the vault password or this key.",
            );
            ui.add_space(14.0);
            let text = self.recovery_key().unwrap_or_default();
            egui::Frame::new()
                .stroke(egui::Stroke::new(1.0, t.border))
                .corner_radius(crate::theme::RADIUS_S)
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    let response = ui.add(
                        egui::Label::new(
                            RichText::new(text)
                                .font(egui::FontId::monospace(15.0))
                                .color(t.text),
                        )
                        .wrap(),
                    );
                    a11y::name(ui, &response, egui::Role::Label, "recovery key");
                });
            ui.add_space(14.0);
            para(
                ui,
                "This is shown once and is not saved anywhere. Keep it away from the computer. If the password is lost, this key opens the file and sets a new password.",
                TEXT_META,
                t.text_2,
            );
            ui.add_space(12.0);
            if button_icon(
                ui,
                None,
                "I have written it down",
                Some("Enter"),
                ButtonKind::Primary,
            )
            .clicked()
            {
                want = Some(Want::Submit);
            }
        });
        want
    }

    fn draw_error(&self, ui: &mut egui::Ui) {
        if let Some(error) = &self.error {
            ui.add_space(8.0);
            note(ui, NoteKind::Bad, error);
        }
    }
}

/// What a key or a click asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Want {
    ToEncrypt,
    Move(isize),
    Back,
    Submit,
}

/// The reason as a sentence: a capital first letter and a full stop.
fn sentence(reason: &str) -> String {
    let mut chars = reason.chars();
    let first = chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().collect());
    let rest: String = chars.collect();
    let text = format!("{first}{rest}");
    if text.ends_with('.') {
        text
    } else {
        format!("{text}.")
    }
}

/// What the level is for, in the mock's words for the predefined levels.
fn describe(level: &SecurityLevel) -> String {
    match level.name.as_str() {
        OWNER => "Everything except managing users".to_owned(),
        DATA_ENTRY => "Starts as Owner; the administrator adds a Disallow list".to_owned(),
        AUDITOR => "Read-only: display, print and export".to_owned(),
        other => level.base.as_ref().map_or_else(
            || other.to_owned(),
            |base| format!("Basic facilities of {base}"),
        ),
    }
}

/// The access types of the Allow and the Disallow lists. A level with no lists has its base's
/// facilities; Owner, the base of every level, has Full Access.
fn lists(level: &SecurityLevel) -> (String, String) {
    let names = |rules: &[ledgerly_api::security::Rule]| {
        let mut seen: Vec<&'static str> = Vec::new();
        for rule in rules {
            let name = access_name(rule.access);
            if !seen.contains(&name) {
                seen.push(name);
            }
        }
        seen.join(", ")
    };
    let allow = if level.allow.is_empty() {
        match &level.base {
            None => "Full Access".to_owned(),
            Some(base) if base == OWNER => "Full Access".to_owned(),
            Some(base) => format!("As {base}"),
        }
    } else {
        names(&level.allow)
    };
    let disallow = if level.disallow.is_empty() {
        "—".to_owned()
    } else {
        names(&level.disallow)
    };
    (allow, disallow)
}

/// The access type as the security level screen names it.
fn access_name(access: Access) -> &'static str {
    match access {
        Access::FullAccess => "Full Access",
        Access::Create => "Create",
        Access::Alter => "Alter",
        Access::CreateAlter => "Create, Alter",
        Access::Display => "Display",
        Access::Print => "Print",
        Access::DisplayPrint => "Display, Print",
    }
}

fn muted_owned(text: String) -> mock_table::Cell<'static> {
    Box::new(move |ui| {
        let t = tokens(ui);
        ui.add(egui::Label::new(crate::ui::para_text(&text, TEXT_BODY, t.text_2)).wrap());
    })
}

fn bold_cell(text: &str) -> mock_table::Cell<'_> {
    Box::new(move |ui| {
        let t = tokens(ui);
        ui.label(
            RichText::new(text)
                .font(bold_font(ui, TEXT_BODY))
                .color(t.text),
        );
    })
}

fn bold_cell_owned(text: String) -> mock_table::Cell<'static> {
    Box::new(move |ui| {
        let t = tokens(ui);
        ui.label(
            RichText::new(text)
                .font(bold_font(ui, TEXT_BODY))
                .color(t.text),
        );
    })
}

fn level_cell(name: &str, detail: String) -> mock_table::Cell<'_> {
    Box::new(move |ui| {
        let t = tokens(ui);
        ui.label(
            RichText::new(name)
                .font(bold_font(ui, TEXT_BODY))
                .color(t.text),
        );
        ui.add(egui::Label::new(RichText::new(detail).size(TEXT_META).color(t.text_3)).wrap());
    })
}

/// A labelled one-line field; `secret` hides what is typed.
fn field(ui: &mut egui::Ui, label: &str, text: &mut String, secret: bool) {
    let t = tokens(ui);
    ui.label(RichText::new(label).size(TEXT_META).color(t.text_2));
    a11y::text_edit(
        ui,
        label,
        egui::TextEdit::singleline(text)
            .password(secret)
            .desired_width(ui.available_width()),
    );
}

impl Screen for SecurityScreen {
    fn title(&self, _tr: &Tr) -> String {
        "Users and security".to_owned()
    }

    fn keys(&self, _tr: &Tr) -> Vec<KeyHint> {
        match self.view {
            View::Users => vec![
                KeyHint::new("", "Users and security"),
                KeyHint::new("J / K", "Move"),
                KeyHint::new("Alt+E", "Encrypt"),
                KeyHint::new("Esc", "Back"),
            ],
            View::Encrypt => vec![
                KeyHint::new("", "Encrypt"),
                KeyHint::new("Enter", "Encrypt"),
                KeyHint::new("Esc", "Back"),
            ],
            View::RecoveryKey => vec![KeyHint::new("", "Encrypt"), KeyHint::new("Enter", "Done")],
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut AppCtx) -> ScreenAction {
        if self.snapshot.is_none() && self.load.is_none() && self.error.is_none() {
            self.reload(ctx);
        }
        self.poll(ctx);
        if self.is_busy() {
            ui.ctx().request_repaint();
        }
        let keyed = if self.job.is_some() {
            None
        } else {
            self.take_keys(ui)
        };
        let title = match self.view {
            View::Users => "Users and security",
            View::Encrypt | View::RecoveryKey => "Encrypt the company file",
        };
        page_head(
            ui,
            title,
            Some(
                "Who may open this company and what each level may do. Only the administrator changes these.",
            ),
            |_| {},
        );
        let drawn = match self.view {
            View::Users => {
                if let Some(snapshot) = self.snapshot.clone() {
                    self.draw_users(ui, &snapshot)
                } else {
                    if let Some(error) = &self.error {
                        note(ui, NoteKind::Bad, error);
                    } else {
                        para(ui, "Reading the users...", TEXT_META, tokens(ui).text_3);
                    }
                    None
                }
            }
            View::Encrypt => self.draw_encrypt(ui),
            View::RecoveryKey => self.draw_key(ui),
        };
        match keyed.or(drawn) {
            Some(want) if self.job.is_none() => self.act(want, ctx),
            Some(_) | None => ScreenAction::Stay,
        }
    }
}
