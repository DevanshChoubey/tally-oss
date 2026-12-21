//! Group companies (round s108): the screens of a group of two or more companies. A group has no
//! books; its Trial Balance, Balance Sheet and Profit & Loss A/c add up the reports of its member
//! companies, which are opened for reading only. Every figure is `ledgerly_api::GroupCompany`'s;
//! nothing is added up here, and every report runs on a file job, off the UI thread.
//!
//! The mock states are `start.groups`, `start.group-delete-ask` and the `group.*` states of
//! `design/mock-v2/index.html`.

mod form;
mod period;
mod report;
mod words;

pub use form::{GroupFormScreen, companies_for_group};
pub use report::{GroupReportScreen, Shown};
pub(crate) use words::error_text;
