//! The one ranking every pick-from-a-list uses (UX review F-06, F-16 and section 3,
//! "Typeahead"): ledgers, stock items, groups, states and company types in the type-ahead, and the
//! palette's rows.
//!
//! The rule, best first: the whole text equals the query; the text starts with it; a word starts
//! with it; it appears inside a word; its letters appear in order. Within one of those, the
//! shorter text comes first, so "sal" lists "Sales" before "Salaries": the shorter one leaves
//! fewer letters untyped, and an exact match is the shortest of all. The ranking is presentation:
//! it orders what a field lists and never decides which entries a field may list.

/// How well a lower-case `candidate` matches a lower-case `query`, best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MatchRank {
    /// The candidate is the query.
    Exact,
    /// The candidate starts with the query.
    Prefix,
    /// A word of the candidate (after a space or punctuation) starts with the query.
    WordStart,
    /// The query appears inside the candidate.
    Contains,
    /// The query's letters appear in the candidate in order.
    Scattered,
}

impl MatchRank {
    /// The rank as a number, 0 for [`MatchRank::Exact`] to 4 for [`MatchRank::Scattered`].
    #[must_use]
    pub fn number(self) -> u8 {
        match self {
            MatchRank::Exact => 0,
            MatchRank::Prefix => 1,
            MatchRank::WordStart => 2,
            MatchRank::Contains => 3,
            MatchRank::Scattered => 4,
        }
    }
}

/// How the lower-case `candidate` matches the lower-case `query`, or `None` for no match. An
/// empty query matches nothing here; a caller that lists everything for an empty query says so.
#[must_use]
pub fn match_rank(candidate: &str, query: &str) -> Option<MatchRank> {
    if query.is_empty() {
        return None;
    }
    if candidate == query {
        Some(MatchRank::Exact)
    } else if candidate.starts_with(query) {
        Some(MatchRank::Prefix)
    } else if candidate
        .split(|c: char| !c.is_alphanumeric())
        .any(|word| !word.is_empty() && word.starts_with(query))
    {
        Some(MatchRank::WordStart)
    } else if candidate.contains(query) {
        Some(MatchRank::Contains)
    } else {
        let mut rest = candidate.chars();
        query
            .chars()
            .all(|q| rest.any(|c| c == q))
            .then_some(MatchRank::Scattered)
    }
}

/// [`match_rank`] without the scattered-letters rung: for lists where letters in order would
/// list nearly everything (stock items, states).
#[must_use]
pub fn match_rank_close(candidate: &str, query: &str) -> Option<MatchRank> {
    match_rank(candidate, query).filter(|r| *r != MatchRank::Scattered)
}

/// The tie-break inside one rank: the candidate's length in characters (shorter first).
#[must_use]
pub fn length_key(candidate: &str) -> usize {
    candidate.chars().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    // provenance: derived from the rule in the module header (UX review F-06: "sal" must list
    // "Sales" before "Salaries"; both start with "sal", and "sales" is the shorter).
    #[test]
    fn a_prefix_ties_break_on_the_shorter_name() {
        let sales = (match_rank("sales", "sal"), length_key("sales"));
        let salaries = (match_rank("salaries", "sal"), length_key("salaries"));
        assert_eq!(sales.0, Some(MatchRank::Prefix));
        assert_eq!(salaries.0, Some(MatchRank::Prefix));
        assert!(sales < salaries);
    }

    // provenance: derived from the rule in the module header.
    #[test]
    fn the_rungs_are_in_order() {
        assert_eq!(
            match_rank("trial balance", "trial balance"),
            Some(MatchRank::Exact)
        );
        assert_eq!(
            match_rank("trial balance", "trial"),
            Some(MatchRank::Prefix)
        );
        assert_eq!(
            match_rank("27 maharashtra", "mah"),
            Some(MatchRank::WordStart)
        );
        assert_eq!(
            match_rank("bill of materials", "terial"),
            Some(MatchRank::Contains)
        );
        assert_eq!(
            match_rank("bill of materials", "trial"),
            Some(MatchRank::Scattered)
        );
        assert_eq!(match_rank_close("bill of materials", "trial"), None);
        assert_eq!(match_rank("cash", ""), None);
    }
}
