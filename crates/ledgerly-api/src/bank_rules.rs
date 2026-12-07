//! Saved bank rules (round s48, mock states `bank.rules` and `bank.rule-voucher`,
//! `bankRulesDialog()` and `bankVoucherDialog(l, rule)` in `design/mock-v2/index.html`).
//!
//! The accounting product's help makes vouchers from statement lines one at a time (F7, the
//! ledger chosen), several at once with a ledger each or a Common Ledger (saved as optional), or
//! one voucher for several lines (Alt+F7), and describes no saved rule
//! (<https://help.tallysolutions.com/auto-create-vouchers/>, read 2026-12-07). So the rules here
//! are Ledgerly's own design, and they never post by themselves:
//!
//! - a rule is the matcher's [`MatchRule`]: a pattern over the whole statement description (case
//!   ignored, `*` for any run of characters), deposits, withdrawals or both, and a ledger;
//! - the rules are kept with the company as one audited setting ([`BANK_RULES_KEY`]), in the order
//!   they are tried; the first that fits a line no voucher explains is the one suggested
//!   ([`Api::bank_suggestions_with_saved_rules`]);
//! - the person saves the voucher from the line ([`Api::voucher_from_bank_line`]); when its ledger
//!   is the one the saved rules suggest for that line now, the match is recorded as a
//!   [`MatchKind::Rule`] match and the day book's Origin says "Bank rule";
//! - a rule cannot name a cash or bank ledger (a transfer between accounts is a contra), a ledger
//!   that does not exist, or repeat a saved rule's pattern and direction.
//!
//! The review queue lists the matcher's exact suggestions only; a rule suggestion is taken from
//! the bank screen (Alt+C on the line).

use ledgerly_bank::matcher::{Candidate, LineDirection, MatchRule, line_flow, pattern_matches};
use ledgerly_core::{BankStatementId, LedgerId, Outcome};
use ledgerly_model::MatchKind;

use crate::bank_voucher::is_cash_or_bank;
use crate::error::ApiError;
use crate::facade::Api;

/// The setting key that holds the saved bank rules, one per line:
/// `<any|withdrawal|deposit>\t<ledger id>\t<pattern>`.
pub(crate) const BANK_RULES_KEY: &str = "bank.rules";

/// A saved rule's suggestion for one statement line, for the bank screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BankRuleSuggestion {
    /// The statement line, by its row in the file.
    pub row: u32,
    /// The rule's place in [`Api::bank_rules`] (0 is the first).
    pub rule: usize,
    /// The rule's narration pattern.
    pub pattern: String,
    /// The lines the rule is for; `None` for withdrawals and deposits alike.
    pub direction: Option<LineDirection>,
    /// The ledger the rule fills in.
    pub ledger: LedgerId,
    /// That ledger's name, or `None` when it no longer exists.
    pub ledger_name: Option<String>,
}

/// What the refusals made here say they were for.
const WHAT: &str = "a bank rule";

impl Api {
    /// The saved bank rules, in the order they are tried. A ledger deleted after its rule was
    /// saved is still listed; a voucher to it is refused when it is saved.
    ///
    /// # Errors
    /// - [`ApiError::Store`] when the log cannot be read.
    /// - [`ApiError::RuleSetting`] when the stored text is not a list of rules.
    pub fn bank_rules(&self) -> Result<Vec<MatchRule>, ApiError> {
        match self.setting(BANK_RULES_KEY)? {
            Some(text) => parse_rules(&text),
            None => Ok(Vec::new()),
        }
    }

    /// Saves `rule` after the others, as one audited setting change.
    ///
    /// `Unsupported`, with nothing written, when the pattern is blank or holds a tab or line
    /// break, the ledger does not exist or is a cash or bank ledger, or a saved rule already has
    /// the same pattern (any case) and direction.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read or the change cannot be written;
    /// [`ApiError::RuleSetting`] when the stored rules cannot be read.
    pub fn add_bank_rule(&mut self, rule: &MatchRule) -> Result<Outcome<()>, ApiError> {
        let pattern = rule.pattern.trim();
        if pattern.is_empty() {
            return Ok(Outcome::unsupported(WHAT, "the narration pattern is blank"));
        }
        if pattern.contains(['\t', '\n', '\r']) {
            return Ok(Outcome::unsupported(
                WHAT,
                "the narration pattern holds a tab or line break, which no statement line has",
            ));
        }
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let Some(ledger) = books.masters.ledgers.get(&rule.ledger) else {
            return Ok(Outcome::unsupported(
                WHAT,
                format!("ledger {} does not exist", rule.ledger.0),
            ));
        };
        if is_cash_or_bank(books, rule.ledger) {
            return Ok(Outcome::unsupported(
                WHAT,
                format!(
                    "'{}' is a cash or bank ledger: a transfer between accounts is a contra \
                     voucher; enter it on the contra screen",
                    ledger.name
                ),
            ));
        }
        let mut rules = self.bank_rules()?;
        if let Some(at) = rules
            .iter()
            .position(|r| r.direction == rule.direction && r.pattern.eq_ignore_ascii_case(pattern))
        {
            return Ok(Outcome::unsupported(
                WHAT,
                format!(
                    "rule {} already has this narration pattern for the same lines",
                    at + 1
                ),
            ));
        }
        rules.push(MatchRule {
            pattern: pattern.to_owned(),
            ledger: rule.ledger,
            direction: rule.direction,
        });
        self.change_setting(BANK_RULES_KEY, &rules_text(&rules))?;
        Ok(Outcome::Value(()))
    }

    /// Removes the rule at `index` (0 is the first), as one audited setting change. Vouchers it
    /// filled keep their ledger and their match.
    ///
    /// `Unsupported`, with nothing written, when there is no such rule.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read or the change cannot be written;
    /// [`ApiError::RuleSetting`] when the stored rules cannot be read.
    pub fn remove_bank_rule(&mut self, index: usize) -> Result<Outcome<()>, ApiError> {
        let mut rules = self.bank_rules()?;
        if index >= rules.len() {
            return Ok(Outcome::unsupported(
                WHAT,
                format!(
                    "there is no rule {}: {} saved",
                    index.saturating_add(1),
                    rules.len()
                ),
            ));
        }
        rules.remove(index);
        self.change_setting(BANK_RULES_KEY, &rules_text(&rules))?;
        Ok(Outcome::Value(()))
    }

    /// [`Api::bank_suggestions`] with the saved rules ([`Api::bank_rules`]), less the rule
    /// suggestions for lines already matched (the matcher sees the books' bank dates, not the
    /// statement's matches). Nothing is confirmed.
    ///
    /// # Errors
    /// As [`Api::bank_suggestions`] and [`Api::bank_rules`].
    pub fn bank_suggestions_with_saved_rules(
        &self,
        statement: BankStatementId,
    ) -> Result<Outcome<Vec<Candidate>>, ApiError> {
        let rules = self.bank_rules()?;
        let matched: Vec<u32> = self
            .bank_matches(statement)?
            .into_iter()
            .flat_map(|m| m.statement_lines)
            .collect();
        Ok(match self.bank_suggestions(statement, &rules)? {
            Outcome::Value(mut candidates) => {
                candidates.retain(|c| {
                    c.kind != MatchKind::Rule
                        || !c.statement_lines.iter().any(|row| matched.contains(row))
                });
                Outcome::Value(candidates)
            }
            Outcome::Unsupported(u) => Outcome::Unsupported(u),
        })
    }

    /// The rule suggestions of [`Api::bank_suggestions_with_saved_rules`], each with the saved
    /// rule that made it (the first in order that fits the line) and its ledger's name.
    ///
    /// # Errors
    /// As [`Api::bank_suggestions_with_saved_rules`].
    pub fn bank_rule_suggestions(
        &self,
        statement: BankStatementId,
    ) -> Result<Outcome<Vec<BankRuleSuggestion>>, ApiError> {
        let candidates = match self.bank_suggestions_with_saved_rules(statement)? {
            Outcome::Value(candidates) => candidates,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let rules = self.bank_rules()?;
        let held = self.held_statement(statement)?;
        let mut out = Vec::new();
        for candidate in candidates.iter().filter(|c| c.kind == MatchKind::Rule) {
            let [row] = candidate.statement_lines.as_slice() else {
                continue;
            };
            let Some(line) = held.lines().iter().find(|l| l.row == *row) else {
                continue;
            };
            let Some((direction, _)) = line_flow(line) else {
                continue;
            };
            let fits = rules.iter().position(|r| {
                r.direction.is_none_or(|d| d == direction)
                    && pattern_matches(&r.pattern, &line.description)
            });
            if let (Some(at), Some(r)) = (fits, fits.and_then(|at| rules.get(at))) {
                out.push(BankRuleSuggestion {
                    row: *row,
                    rule: at,
                    pattern: r.pattern.clone(),
                    direction: r.direction,
                    ledger: r.ledger,
                    ledger_name: books.masters.ledgers.get(&r.ledger).map(|l| l.name.clone()),
                });
            }
        }
        Ok(Outcome::Value(out))
    }

    /// The kind of match a voucher saved from statement line `row` to `ledger` gets: a Rule
    /// match when the saved rules suggest that ledger for the line now, otherwise a manual one.
    pub(crate) fn bank_line_match_kind(
        &self,
        statement: BankStatementId,
        row: u32,
        ledger: LedgerId,
    ) -> Result<MatchKind, ApiError> {
        let suggested = match self.bank_suggestions_with_saved_rules(statement)? {
            Outcome::Value(candidates) => candidates.into_iter().any(|c| {
                c.kind == MatchKind::Rule
                    && c.statement_lines == [row]
                    && c.suggested_ledger == Some(ledger)
            }),
            Outcome::Unsupported(_) => false,
        };
        Ok(if suggested {
            MatchKind::Rule
        } else {
            MatchKind::Manual
        })
    }
}

/// The stored word of a direction.
fn direction_word(direction: Option<LineDirection>) -> &'static str {
    match direction {
        None => "any",
        Some(LineDirection::Withdrawal) => "withdrawal",
        Some(LineDirection::Deposit) => "deposit",
    }
}

/// The stored text of `rules`.
fn rules_text(rules: &[MatchRule]) -> String {
    rules
        .iter()
        .map(|r| {
            format!(
                "{}\t{}\t{}",
                direction_word(r.direction),
                r.ledger.0,
                r.pattern
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The rules in `text`, or why it is not a list of rules.
fn parse_rules(text: &str) -> Result<Vec<MatchRule>, ApiError> {
    let refused = |reason: String| ApiError::RuleSetting {
        key: BANK_RULES_KEY,
        value: text.to_owned(),
        reason,
    };
    let mut rules = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if line.is_empty() {
            continue;
        }
        let mut parts = line.splitn(3, '\t');
        let (Some(direction), Some(ledger), Some(pattern)) =
            (parts.next(), parts.next(), parts.next())
        else {
            return Err(refused(format!(
                "line {} is not a direction, a ledger and a pattern",
                n + 1
            )));
        };
        let direction = match direction {
            "any" => None,
            "withdrawal" => Some(LineDirection::Withdrawal),
            "deposit" => Some(LineDirection::Deposit),
            other => {
                return Err(refused(format!(
                    "line {} has '{other}' where any, withdrawal or deposit goes",
                    n + 1
                )));
            }
        };
        let ledger = ledger.parse::<u64>().map_err(|_| {
            refused(format!(
                "line {} has '{ledger}' where a ledger id goes",
                n + 1
            ))
        })?;
        rules.push(MatchRule {
            pattern: pattern.to_owned(),
            ledger: LedgerId(ledger),
            direction,
        });
    }
    Ok(rules)
}
