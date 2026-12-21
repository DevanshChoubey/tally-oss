//! Ledgerly desktop app entry point.

use std::process::ExitCode;

use ledgerly_app::{i18n, shell, start_check};

fn main() -> ExitCode {
    tracing_subscriber::fmt::init();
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
