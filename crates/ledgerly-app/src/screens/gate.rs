//! The company gate (S23, mock `SCREENS.security` states `unlock`, `unlock-wrong`, `recover`,
//! `sign-in`, `sign-in-wrong`): every company opened from the Start list, the F3 switch or the
//! setup wizard's "Open a file" passes here before Home.
//!
//! - An encrypted file ([`ledgerly_api::is_vault_file`]) asks for its vault password, or for the
//!   recovery key and a new password (Alt+R switches).
//! - A company with security control asks for a user name and password; nothing is read until a
//!   user signs in (`ledgerly_api` refuses every read signed out).
//!
//! The key derivation (Argon2id) and the sign-in run on a background thread, so the screen keeps
//! drawing while they work. Passwords live in the screen's fields only until submitted, and are
//! never logged.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};

use egui::{Key, Modifiers, RichText};
use ledgerly_api::{Api, ApiError, Password, StoreError, VaultSecret};

use crate::i18n::Tr;
use crate::open_company::{take_pending, upgrade_noted};
use crate::screen::SignedIn;
use crate::shell::{GatewayScreen, KeyHint, hand_over};
use crate::theme::{TEXT_BODY, TEXT_H1, TEXT_META};
use crate::ui::button::{ButtonKind, button};
use crate::ui::note::{NoteKind, note};
use crate::ui::{a11y, bold_font, card::card, para, tokens};
use crate::{AppCtx, Screen, ScreenAction};

/// What the gate asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ask {
    /// The vault password.
    Password,
    /// The recovery key and a new vault password.
    RecoveryKey,
    /// A user name and password.
    SignIn,
}

/// What a background job hands back.
enum Answer {
    /// The vault opened (and, with the recovery key and no security control, took the new
    /// password).
    Unlocked(Box<Api>),
    /// A user signed in.
    SignedIn(Box<Api>, SignedIn),
    /// Refused: the reason to show, and the company when it stays open for another try.
    Refused(String, Option<Box<Api>>),
}

/// The gate screen.
pub struct GateScreen {
    path: PathBuf,
    recent_dir: Option<PathBuf>,
    ask: Ask,
    password: String,
    recovery_key: String,
    new_password: String,
    new_again: String,
    user: String,
    /// The new vault password to set once the administrator signs in (recovery key on a company
    /// with security control).
    pending_password: Option<String>,
    api: Option<Box<Api>>,
    job: Option<Receiver<Answer>>,
    error: Option<String>,
    notice: Option<String>,
    done: bool,
}

impl std::fmt::Debug for GateScreen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GateScreen")
            .field("path", &self.path)
            .field("ask", &self.ask)
            .finish_non_exhaustive()
    }
}

impl GateScreen {
    fn new(path: PathBuf, recent_dir: Option<PathBuf>, ask: Ask, api: Option<Box<Api>>) -> Self {
        Self {
            path,
            recent_dir,
            ask,
            password: String::new(),
            recovery_key: String::new(),
            new_password: String::new(),
            new_again: String::new(),
            user: String::new(),
            pending_password: None,
            api,
            job: None,
            error: None,
            notice: None,
            done: false,
        }
    }

    /// The gate for the encrypted file at `path`; an opened company is recorded in the list in
    /// `recent_dir`.
    #[must_use]
    pub fn unlock(path: PathBuf, recent_dir: Option<PathBuf>) -> Self {
        Self::new(path, recent_dir, Ask::Password, None)
    }

    /// The sign-in for `api`, opened from `path`, a company with security control.
    #[must_use]
    pub fn sign_in(api: Api, path: PathBuf, recent_dir: Option<PathBuf>) -> Self {
        Self::new(path, recent_dir, Ask::SignIn, Some(Box::new(api)))
    }

    /// Fills the fields as typing does (the capture tool and tests).
    pub fn type_password(&mut self, text: &str) {
        match self.ask {
            Ask::Password | Ask::SignIn => text.clone_into(&mut self.password),
            Ask::RecoveryKey => text.clone_into(&mut self.new_password),
        }
    }

    /// Fills the user name as typing does.
    pub fn type_user(&mut self, name: &str) {
        name.clone_into(&mut self.user);
    }

    /// Whether the gate asks for a user name (the company is unlocked or not encrypted).
    #[must_use]
    pub fn asks_sign_in(&self) -> bool {
        self.ask == Ask::SignIn
    }

    /// The refusal shown, if any.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Whether a background unlock or sign-in is running.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.job.is_some()
    }

    fn file_name(&self) -> String {
        self.path.file_name().map_or_else(
            || self.path.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        )
    }

    /// Starts the unlock or sign-in the form describes.
    pub fn submit(&mut self) {
        if self.job.is_some() {
            return;
        }
        self.error = None;
        match self.ask {
            Ask::Password => {
                if self.password.is_empty() {
                    self.error = Some(crate::i18n::lit("Enter the vault password."));
                    return;
                }
                let (path, password) = (self.path.clone(), std::mem::take(&mut self.password));
                self.spawn(move || unlock(&path, VaultSecret::Password(&password), None));
            }
            Ask::RecoveryKey => {
                if self.new_password.is_empty() || self.new_password != self.new_again {
                    self.error = Some(crate::i18n::lit(
                        "Type the same new vault password twice; it replaces the old one.",
                    ));
                    return;
                }
                let path = self.path.clone();
                let key = std::mem::take(&mut self.recovery_key);
                let new = std::mem::take(&mut self.new_password);
                self.new_again.clear();
                self.pending_password = Some(new.clone());
                self.spawn(move || unlock(&path, VaultSecret::RecoveryKey(&key), Some(&new)));
            }
            Ask::SignIn => {
                let Some(api) = self.api.take() else {
                    self.error = Some(crate::i18n::lit(
                        "The company is not open; go back and open it again.",
                    ));
                    return;
                };
                let (user, password) = (self.user.clone(), std::mem::take(&mut self.password));
                let pending = self.pending_password.clone();
                self.spawn(move || sign_in(api, &user, &password, pending.as_deref()));
            }
        }
    }

    fn spawn(&mut self, job: impl FnOnce() -> Answer + Send + 'static) {
        let (tx, rx) = std::sync::mpsc::channel();
        match std::thread::Builder::new()
            .name("ledgerly-gate".to_owned())
            .spawn(move || {
                // The screen may have gone; then the answer is not wanted.
                let _unwanted = tx.send(job());
            }) {
            Ok(_) => {
                self.job = Some(rx);
                self.notice = Some(crate::i18n::lit("Checking..."));
            }
            Err(e) => {
                self.error = Some(crate::i18n::tf(
                    "s23.gate.not_started",
                    &[("error", &e.to_string())],
                ));
            }
        }
    }

    fn collect(&mut self, ctx: &mut AppCtx) {
        let Some(rx) = self.job.as_ref() else { return };
        let answer = match rx.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                Answer::Refused(crate::i18n::lit("The check stopped; try again."), None)
            }
        };
        self.job = None;
        self.notice = None;
        match answer {
            Answer::Unlocked(api) => {
                if api.security_enabled() {
                    self.api = Some(api);
                    self.ask = Ask::SignIn;
                } else {
                    self.pending_password = None;
                    self.finish(ctx, *api, None);
                }
            }
            Answer::SignedIn(api, user) => {
                self.pending_password = None;
                self.finish(ctx, *api, Some(user));
            }
            Answer::Refused(reason, api) => {
                if api.is_some() {
                    self.api = api;
                }
                self.error = Some(reason);
            }
        }
    }

    fn finish(&mut self, ctx: &mut AppCtx, api: Api, user: Option<SignedIn>) {
        let named = crate::recent::note_opened(&api, &self.path, self.recent_dir.as_deref());
        match hand_over(ctx, api) {
            Ok(()) => {
                if named.is_some() {
                    ctx.opening = named;
                }
                ctx.signed_in = user;
                // A company another computer keeps has no file here.
                ctx.company_file = ctx.joined.is_none().then(|| self.path.clone());
                ctx.reset_to_home = true;
                self.done = true;
            }
            Err(reason) => self.error = Some(reason),
        }
    }

    fn take_keys(&mut self, ui: &egui::Ui) -> bool {
        ui.input_mut(|i| {
            if self.ask != Ask::SignIn && i.consume_key(Modifiers::ALT, Key::R) {
                self.ask = if self.ask == Ask::Password {
                    Ask::RecoveryKey
                } else {
                    Ask::Password
                };
                self.error = None;
            }
            i.consume_key(Modifiers::NONE, Key::Enter)
        })
    }

    fn draw(&mut self, ui: &mut egui::Ui) -> (bool, bool) {
        let (mut submit, mut back) = (false, false);
        ui.add_space(40.0);
        let side = ((ui.available_width() - 520.0) / 2.0).max(0.0);
        let file = self.file_name();
        ui.horizontal_top(|ui| {
            ui.add_space(side);
            ui.vertical(|ui| {
                ui.set_width(ui.available_width().min(520.0));
                card(ui, |ui| {
                    let t = tokens(ui);
                    let (title, sub) = match self.ask {
                        Ask::Password => (
                            "Unlock company",
                            "This company file is encrypted. Enter its vault password to open it; the books are read into memory only.",
                        ),
                        Ask::RecoveryKey => (
                            "Unlock with the recovery key",
                            "Type the recovery key you wrote down when the file was encrypted, then choose a new vault password. The old password stops working.",
                        ),
                        Ask::SignIn => (
                            "Sign in",
                            "This company uses security control. Sign in to read or change the books; every change records your name.",
                        ),
                    };
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(crate::i18n::lit(title)).font(bold_font(ui, TEXT_H1)).color(t.text));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(&file).size(TEXT_META).color(t.text_3));
                        });
                    });
                    ui.add_space(6.0);
                    para(ui, &crate::i18n::lit(sub), TEXT_META, t.text_2);
                    ui.add_space(8.0);
                    self.draw_fields(ui);
                    if let Some(error) = &self.error {
                        ui.add_space(8.0);
                        note(ui, NoteKind::Bad, error);
                    }
                    ui.add_space(12.0);
                    (submit, back) = self.draw_buttons(ui);
                    if let Some(text) = &self.notice {
                        ui.add_space(8.0);
                        para(ui, text, TEXT_BODY, t.text_3);
                    }
                });
            });
        });
        (submit, back)
    }
}

impl GateScreen {
    /// The fields the gate asks for (mock `security.unlock`, `recover`, `sign-in`).
    fn draw_fields(&mut self, ui: &mut egui::Ui) {
        match self.ask {
            Ask::Password => field(ui, "Vault password", &mut self.password, "", true),
            Ask::RecoveryKey => {
                field(
                    ui,
                    "Recovery key",
                    &mut self.recovery_key,
                    "64 letters and digits, dashes optional",
                    false,
                );
                field(ui, "New vault password", &mut self.new_password, "", true);
                field(
                    ui,
                    "New vault password again",
                    &mut self.new_again,
                    "",
                    true,
                );
            }
            Ask::SignIn => {
                field(ui, "User name", &mut self.user, "", false);
                field(ui, "Password", &mut self.password, "", true);
            }
        }
    }

    /// The button row: whether submit or back was clicked. The middle button swaps between the
    /// password and the recovery key.
    fn draw_buttons(&mut self, ui: &mut egui::Ui) -> (bool, bool) {
        let (mut submit, mut back) = (false, false);
        ui.horizontal(|ui| {
            let (label, other) = match self.ask {
                Ask::Password => ("Unlock", Some("Use the recovery key")),
                Ask::RecoveryKey => ("Unlock and set the password", Some("Use the password")),
                Ask::SignIn => ("Sign in", None),
            };
            if button(
                ui,
                &crate::i18n::lit(label),
                Some("Enter"),
                ButtonKind::Primary,
            )
            .clicked()
            {
                submit = true;
            }
            if let Some(other) = other
                && button(
                    ui,
                    &crate::i18n::lit(other),
                    Some("Alt+R"),
                    ButtonKind::Secondary,
                )
                .clicked()
            {
                self.ask = if self.ask == Ask::Password {
                    Ask::RecoveryKey
                } else {
                    Ask::Password
                };
                self.error = None;
            }
            if button(
                ui,
                &crate::i18n::lit("Back"),
                Some("Esc"),
                ButtonKind::Secondary,
            )
            .clicked()
            {
                back = true;
            }
        });
        (submit, back)
    }
}

/// A labelled one-line field the width of the card; `secret` hides what is typed.
fn field(ui: &mut egui::Ui, label: &str, text: &mut String, hint: &str, secret: bool) {
    let t = tokens(ui);
    ui.add_space(4.0);
    ui.label(
        RichText::new(crate::i18n::lit(label))
            .size(TEXT_META)
            .color(t.text_2),
    );
    a11y::text_edit(
        ui,
        label,
        crate::ui::form::line(text)
            .password(secret)
            .hint_text(if hint.is_empty() {
                String::new()
            } else {
                crate::i18n::lit(hint)
            })
            .desired_width(ui.available_width()),
    );
}

/// Opens the vault at `path`; with `new_password`, sets it when no sign-in is needed first.
fn unlock(path: &Path, secret: VaultSecret<'_>, new_password: Option<&str>) -> Answer {
    match ledgerly_api::open_vault(path, secret) {
        Ok(mut api) => {
            // A note of a company opened before this one is not about this one.
            let _other = take_pending();
            if let Some(new) = new_password
                && !api.security_enabled()
                && let Err(e) = api.change_vault_password(new)
            {
                return Answer::Refused(
                    crate::i18n::tf("s23.gate.password_not_set", &[("error", &e.to_string())]),
                    None,
                );
            }
            if !api.security_enabled() {
                upgrade_noted(&mut api);
            }
            Answer::Unlocked(Box::new(api))
        }
        Err(e) => Answer::Refused(refusal(&e, &crate::i18n::lit("Nothing was opened.")), None),
    }
}

/// Signs `name` in; then sets `new_password` (recovery key), which only the administrator may.
fn sign_in(mut api: Box<Api>, name: &str, password: &str, new_password: Option<&str>) -> Answer {
    match api.sign_in(name, &Password::new(password)) {
        Ok(user) => {
            if let Some(new) = new_password
                && let Err(e) = api.change_vault_password(new)
            {
                api.sign_out();
                return Answer::Refused(
                    refusal(&e, &crate::i18n::lit("The vault password is unchanged.")),
                    Some(api),
                );
            }
            upgrade_noted(&mut api);
            let signed = SignedIn {
                name: user.name,
                level: user.level,
            };
            Answer::SignedIn(api, signed)
        }
        Err(e) => Answer::Refused(refusal(&e, ""), Some(api)),
    }
}

/// The words for a refusal: the reason as a sentence, then `then`.
fn refusal(e: &ApiError, then: &str) -> String {
    let reason = if let ApiError::Store(StoreError::VaultRefused(reason))
    | ApiError::SignInRefused(reason) = e
    {
        reason.clone()
    } else {
        e.to_string()
    };
    let mut chars = reason.chars();
    let sentence = chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect::<String>()
    });
    if then.is_empty() {
        format!("{sentence}.")
    } else {
        format!("{sentence}. {then}")
    }
}

impl Screen for GateScreen {
    fn title(&self, tr: &Tr) -> String {
        match self.ask {
            Ask::Password | Ask::RecoveryKey => tr.lit("Unlock company"),
            Ask::SignIn => tr.lit("Sign in"),
        }
    }

    fn shows_breadcrumbs(&self) -> bool {
        false
    }

    fn keys(&self, tr: &Tr) -> Vec<KeyHint> {
        match self.ask {
            Ask::Password => vec![
                KeyHint::new("", tr.lit("Unlock company")),
                KeyHint::new("Enter", tr.lit("Unlock")),
                KeyHint::new("Alt+R", tr.lit("Recovery key")),
                KeyHint::new("Esc", tr.lit("Back")),
            ],
            Ask::RecoveryKey => vec![
                KeyHint::new("", tr.lit("Unlock company")),
                KeyHint::new("Enter", tr.lit("Unlock")),
                KeyHint::new("Alt+R", tr.lit("Password")),
                KeyHint::new("Esc", tr.lit("Back")),
            ],
            Ask::SignIn => vec![
                KeyHint::new("", tr.lit("Sign in")),
                KeyHint::new("Enter", tr.lit("Sign in")),
                KeyHint::new("Esc", tr.lit("Back")),
            ],
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut AppCtx) -> ScreenAction {
        self.collect(ctx);
        if std::mem::take(&mut self.done) {
            return ScreenAction::Replace(Box::new(GatewayScreen::new()));
        }
        if self.job.is_some() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        let entered = self.take_keys(ui);
        let (clicked, back) = self.draw(ui);
        if back {
            return ScreenAction::Pop;
        }
        if entered || clicked {
            self.submit();
        }
        ScreenAction::Stay
    }
}

/// Where an open from a list goes: the gate when the file at `path` is encrypted.
#[must_use]
pub fn gate_for_file(path: &Path, recent_dir: Option<PathBuf>) -> Option<GateScreen> {
    matches!(ledgerly_api::is_vault_file(path), Ok(true))
        .then(|| GateScreen::unlock(path.to_path_buf(), recent_dir))
}

/// Hands an opened company over, or returns the sign-in when it uses security control.
///
/// # Errors
/// The text to show when the worker cannot start.
pub fn after_open(
    ctx: &mut AppCtx,
    api: Api,
    path: Option<PathBuf>,
    recent_dir: Option<PathBuf>,
) -> Result<Option<GateScreen>, String> {
    if api.security_enabled() && api.signed_in().is_none() {
        let path = path.unwrap_or_default();
        return Ok(Some(GateScreen::sign_in(api, path, recent_dir)));
    }
    hand_over(ctx, api)?;
    Ok(None)
}
