//! The refusals of a group company in the words of the language on screen.
//!
//! The API gives each refusal as a kind that names the group or the member (`GroupRefusal`,
//! `GroupFault`, `MemberFault`, `MemberRefusal`); nothing here reads English text. A reason that
//! comes from a member's own report (the engine's words) is kept as it was given and is shown
//! after the sentence that names the member.

use ledgerly_api::{GroupError, GroupFault, GroupRefusal, MemberFault, MemberRefusal};

use crate::i18n::{t, tf};
use crate::ui::format;

/// Why a member cannot be read, as a clause that follows the member's name.
fn member_fault(fault: &MemberFault) -> String {
    match fault {
        MemberFault::Missing => t("s109.group.fault.missing"),
        MemberFault::Unreadable => t("s109.group.fault.unreadable"),
        MemberFault::InUse => t("s109.group.fault.in_use"),
        MemberFault::Protected => t("s109.group.fault.protected"),
        MemberFault::Newer => t("s109.group.fault.newer"),
        MemberFault::Damaged => t("s109.group.fault.damaged"),
        MemberFault::BadEncoding(text) => tf("s109.group.fault.encoding", &[("text", text)]),
        MemberFault::SecurityControl => t("s109.group.fault.security"),
        MemberFault::Other(text) => text.trim_end_matches('.').to_owned(),
    }
}

/// A refusal of the members' reports being added up.
fn add_refusal(refusal: &MemberRefusal) -> String {
    match refusal {
        MemberRefusal::OtherColumns { member } => {
            tf("s109.group.add.other_columns", &[("member", member)])
        }
        MemberRefusal::NoRowAbove { member, row } => tf(
            "s109.group.add.no_row_above",
            &[("member", member), ("row", row)],
        ),
        MemberRefusal::TwoRows { member, row } => tf(
            "s109.group.add.two_rows",
            &[("member", member), ("row", row)],
        ),
        MemberRefusal::NotAddable { member, row } => tf(
            "s109.group.add.not_addable",
            &[("member", member), ("row", row)],
        ),
        MemberRefusal::CannotWorkOut { member, reason, .. } => tf(
            "s109.group.add.cannot_work_out",
            &[("member", member), ("reason", reason)],
        ),
        MemberRefusal::NoRow { member, row } => {
            tf("s109.group.add.no_row", &[("member", member), ("row", row)])
        }
        MemberRefusal::NoFigure { member, row } => tf(
            "s109.group.add.no_figure",
            &[("member", member), ("row", row)],
        ),
    }
}

/// A refusal of a group company's report or export, in the language on screen.
pub(super) fn refusal_text(refusal: &GroupRefusal) -> String {
    match refusal {
        GroupRefusal::NotThisReport { .. } => t("s109.group.not_this_report"),
        GroupRefusal::ManyColumns { .. } => t("s109.group.many_columns"),
        GroupRefusal::BeforeStart { group, from } => tf(
            "s109.group.before_start",
            &[("group", group), ("from", &format::date(*from))],
        ),
        GroupRefusal::Member { member, fault } => tf(
            "s109.group.member_fault",
            &[("member", member), ("fault", &member_fault(fault))],
        ),
        GroupRefusal::BooksBegin {
            member,
            begins,
            day,
        } => tf(
            "s109.group.books_begin",
            &[
                ("member", member),
                ("begins", &format::date(*begins)),
                ("day", &format::date(*day)),
            ],
        ),
        GroupRefusal::NeedsUpgrade { member } => {
            tf("s109.group.needs_upgrade", &[("member", member)])
        }
        GroupRefusal::MemberRefused { member, reason, .. } => tf(
            "s109.group.member_refused",
            &[("member", member), ("reason", reason)],
        ),
        GroupRefusal::Add(add) => add_refusal(add),
        GroupRefusal::NotPrinted => t("s109.group.not_printed"),
    }
}

/// What to change for a group company that cannot be made, in the language on screen.
fn group_fault(fault: &GroupFault) -> String {
    match fault {
        GroupFault::NoName => t("s109.group.form.no_name"),
        GroupFault::TooFewMembers => t("s109.group.form.too_few"),
        GroupFault::ChosenTwice => t("s109.group.form.twice"),
        GroupFault::CannotBeMember { path, fault } => tf(
            "s109.group.form.cannot_member",
            &[
                ("path", &path.display().to_string()),
                ("fault", &member_fault(fault)),
            ],
        ),
        GroupFault::SameName { name } => tf("s109.group.form.same_name", &[("name", name)]),
        GroupFault::StartsBeforeBooks { name, begins } => tf(
            "s109.group.form.starts_before",
            &[("name", name), ("date", &format::date(*begins))],
        ),
    }
}

/// A group company that could not be made, changed, saved or read, in the language on screen.
pub(crate) fn error_text(error: &GroupError) -> String {
    match error {
        GroupError::Invalid(what) => group_fault(what),
        GroupError::File { path, reason } => tf(
            "s109.group.form.file",
            &[("path", &path.display().to_string()), ("reason", reason)],
        ),
    }
}
