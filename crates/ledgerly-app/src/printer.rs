//! Printing to a device (round s49): the system's print queues and sending a PDF to one.
//!
//! The product's print flow: "In the Print Configuration screen, select Printer." and "Press P
//! (Print) to print the invoice." (help.tallysolutions.com/print-invoices-reports/, read
//! 2026-12-07). Ledgerly asks the system's print service, CUPS, which Linux and macOS ship, through
//! its command-line programs (man pages `lp(1)` and `lpstat(1)`, CUPS, dated 2022-05-02, read
//! 2026-12-07):
//! - `lpstat -e` "Shows all available destinations on the local network", one per line;
//! - `lpstat -d` "Shows the current default destination";
//! - `lp -d <destination> -t <name> -` prints standard input ("Use a filename of "-" to force
//!   printing from the standard input") to "the named printer", with "-t" setting "the job name".
//!
//! The PDF is sent as the preview rendered it, copies and page range included, so no copies
//! option is given. Programs are run directly with their arguments, never through a shell, and
//! with `LC_ALL=C` so their answers can be read. On Windows there is no such service to ask
//! ([`Spooler::system`] is `None`): the PDF is saved and printed from its viewer (PARITY-GAPS).

use std::io::Write as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// The print service this process uses instead of the system's, when one was set.
static CONFIGURED: std::sync::OnceLock<Option<Spooler>> = std::sync::OnceLock::new();

/// Makes every print job of this process use `spooler` (`None`: no print service) instead of
/// the system's. The capture tool sets stand-ins, so captures show fixed printer names and nothing
/// reaches a real printer. Only the first call counts; `false` when one was made before.
pub fn use_for_this_process(spooler: Option<Spooler>) -> bool {
    CONFIGURED.set(spooler).is_ok()
}

/// The print service print jobs use: the one set by [`use_for_this_process`], else the system's.
#[must_use]
pub fn configured() -> Option<Spooler> {
    CONFIGURED.get().cloned().unwrap_or_else(Spooler::system)
}

/// Why the print service gave no answer (round s50). Only [`PrintServiceError::Said`] holds
/// text that is not ours: the service's own words, when it ran and answered. The rest are put
/// into words by [`PrintServiceError::words`] in the language of the screen that shows them, on
/// its own thread (the service is asked on a file thread, which draws nothing).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrintServiceError {
    /// This system has no print service Ledgerly can ask (Windows).
    NoSystem,
    /// The service's program is not installed (not found on the search path).
    NotInstalled,
    /// The service's program was found but could not be started.
    NotStarted,
    /// The service stopped before it answered.
    Lost,
    /// The service ran and refused, in its own words.
    Said(String),
}

impl PrintServiceError {
    /// The words to show, in the current language ([`crate::i18n::current`]).
    #[must_use]
    pub fn words(&self) -> String {
        match self {
            Self::NoSystem => crate::i18n::t("print.device.no_system"),
            Self::NotInstalled => crate::i18n::t("print.device.not_installed"),
            Self::NotStarted => crate::i18n::t("print.device.not_started"),
            Self::Lost => crate::i18n::t("print.device.lost"),
            Self::Said(said) => said.clone(),
        }
    }
}

/// The printers a print service offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Printers {
    /// The queue names, the default first, then in the order the service listed them.
    pub names: Vec<String>,
    /// The default queue, when one is set.
    pub default: Option<String>,
}

/// The print service's programs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spooler {
    lp: PathBuf,
    lpstat: PathBuf,
}

impl Spooler {
    /// The system's print service: CUPS's `lp` and `lpstat` from the search path. `None` on
    /// Windows, which has no such programs.
    #[must_use]
    pub fn system() -> Option<Self> {
        if cfg!(windows) {
            return None;
        }
        Some(Self::with_commands(
            PathBuf::from("lp"),
            PathBuf::from("lpstat"),
        ))
    }

    /// A service whose programs are at `lp` and `lpstat` (tests and the capture tool give stand-ins
    /// so that nothing reaches a real printer).
    #[must_use]
    pub fn with_commands(lp: PathBuf, lpstat: PathBuf) -> Self {
        Self { lp, lpstat }
    }

    /// The printers the service offers, the default first.
    ///
    /// # Errors
    /// Why the service could not be asked (not installed, or not running).
    pub fn printers(&self) -> Result<Printers, PrintServiceError> {
        let listed = run(&self.lpstat, &["-e"], None)?;
        // `lpstat -d` answers "no system default destination" with success; a failure here
        // only means there is no default to put first.
        let default = run(&self.lpstat, &["-d"], None)
            .ok()
            .and_then(|out| parse_default(&out));
        Ok(order(parse_destinations(&listed), default))
    }

    /// Sends `pdf` to `printer` as one job named `title`. Returns the request the service gave,
    /// when it said one.
    ///
    /// # Errors
    /// The service's own words when it refused the job, or why it could not be asked.
    pub fn send(
        &self,
        printer: &str,
        title: &str,
        pdf: &[u8],
    ) -> Result<Option<String>, PrintServiceError> {
        let args = send_args(printer, title);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let out = run(&self.lp, &args, Some(pdf))?;
        Ok(parse_request_id(&out))
    }
}

/// The arguments of `lp` that send standard input to `printer` as the job `title`.
#[must_use]
pub fn send_args(printer: &str, title: &str) -> Vec<String> {
    vec![
        "-d".to_owned(),
        printer.to_owned(),
        "-t".to_owned(),
        title.to_owned(),
        "-".to_owned(),
    ]
}

/// The queue names in `lpstat -e`'s answer: the first word of each line that has one.
#[must_use]
pub fn parse_destinations(out: &str) -> Vec<String> {
    out.lines()
        .filter_map(|line| line.split_whitespace().next())
        .map(str::to_owned)
        .collect()
}

/// The default queue in `lpstat -d`'s answer ("system default destination: NAME"), or `None`
/// ("no system default destination", or anything else).
#[must_use]
pub fn parse_default(out: &str) -> Option<String> {
    out.lines().find_map(|line| {
        line.trim()
            .strip_prefix("system default destination:")
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
    })
}

/// The request in `lp`'s answer ("request id is NAME-12 (1 file(s))"), or `None`.
#[must_use]
pub fn parse_request_id(out: &str) -> Option<String> {
    out.lines().find_map(|line| {
        line.trim()
            .strip_prefix("request id is ")
            .and_then(|rest| rest.split_whitespace().next())
            .map(str::to_owned)
    })
}

/// `names` with `default` first; a default the list does not hold is left out.
fn order(mut names: Vec<String>, default: Option<String>) -> Printers {
    let default = default.filter(|d| names.contains(d));
    if let Some(d) = &default {
        names.retain(|n| n != d);
        names.insert(0, d.clone());
    }
    Printers { names, default }
}

/// Runs `program` with `args` (and `input` on its standard input) and returns what it wrote, or
/// its own words when it failed. The operating system's errors are never shown: they are in
/// English whatever the screen's language.
fn run(
    program: &PathBuf,
    args: &[&str],
    input: Option<&[u8]>,
) -> Result<String, PrintServiceError> {
    let mut child = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                PrintServiceError::NotInstalled
            } else {
                PrintServiceError::NotStarted
            }
        })?;
    if let Some(bytes) = input
        && let Some(mut stdin) = child.stdin.take()
    {
        stdin
            .write_all(bytes)
            .map_err(|_e| PrintServiceError::Lost)?;
    }
    let out = child
        .wait_with_output()
        .map_err(|_e| PrintServiceError::Lost)?;
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    if out.status.success() {
        Ok(stdout)
    } else {
        let said = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        Err(PrintServiceError::Said(if said.is_empty() {
            stdout.trim().to_owned()
        } else {
            said
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_job_goes_to_the_named_printer_from_standard_input_with_its_title() {
        // provenance: derived from lp(1): -d names the printer, -t the job name, "-" standard input.
        assert_eq!(
            send_args("Office_Laser", "Profit and loss"),
            vec!["-d", "Office_Laser", "-t", "Profit and loss", "-"]
        );
    }

    #[test]
    fn the_service_answers_are_read() {
        // provenance: derived from the lpstat(1) and lp(1) answers in the C locale.
        assert_eq!(
            parse_destinations("Accounts_Inkjet\nOffice_Laser\n\n"),
            vec!["Accounts_Inkjet", "Office_Laser"]
        );
        assert_eq!(
            parse_default("system default destination: Office_Laser\n"),
            Some("Office_Laser".to_owned())
        );
        assert_eq!(parse_default("no system default destination\n"), None);
        assert_eq!(
            parse_request_id("request id is Office_Laser-12 (1 file(s))\n"),
            Some("Office_Laser-12".to_owned())
        );
        let printers = order(
            vec!["Accounts_Inkjet".to_owned(), "Office_Laser".to_owned()],
            Some("Office_Laser".to_owned()),
        );
        assert_eq!(printers.names, vec!["Office_Laser", "Accounts_Inkjet"]);
    }

    // provenance: derived: a program that is not on the disk is a service not installed.
    #[test]
    fn a_program_that_is_not_there_is_a_service_not_installed() {
        let missing = Spooler::with_commands(
            PathBuf::from("/nonexistent-ledgerly/lp"),
            PathBuf::from("/nonexistent-ledgerly/lpstat"),
        );
        assert_eq!(missing.printers(), Err(PrintServiceError::NotInstalled));
        assert_eq!(
            missing.send("Office_Laser", "t", b"%PDF"),
            Err(PrintServiceError::NotInstalled)
        );
    }
}
