//! Ledgerly desktop app entry point.

use std::process::ExitCode;

use ledgerly_app::{i18n, shell, start_check, ui};

fn main() -> ExitCode {
    tracing_subscriber::fmt::init();
    // Before the check: what stops the window is said in a box where there is no terminal.
    ui::dialogs::enable_system_dialogs();
    if let Some(text) = start_check::missing_library(&i18n::current()) {
        start_check::report(&text);
        return ExitCode::FAILURE;
    }
    match shell::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            start_check::report(&start_check::failure_text(&i18n::current(), &error));
            ExitCode::FAILURE
        }
    }
}
