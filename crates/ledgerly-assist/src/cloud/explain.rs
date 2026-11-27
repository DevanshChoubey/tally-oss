//! A GSTR-2B value difference explained by the user's cloud provider (round s23; coordinator
//! decision of 2026-11-27).
//!
//! The request carries only which way each figure differs (higher, lower or the same) and the
//! causes the engine found consistent with the figures, each with its meaning in words. No amount,
//! date, GSTIN, name or document number is sent, so nothing needs redacting and the provider has
//! no figure to repeat. The answer must be the JSON object `{"cause": "<name>"}` with one of the
//! offered names and nothing else; prose around the object is dropped unread. What comes back is
//! a [`DifferenceCause`], which carries no value, so no number the provider writes can reach the
//! screen: the explanation is a template the engine fills.

use ledgerly_core::{CancelToken, Unsupported};
use ledgerly_gst::recon2b::DifferenceCause;
use serde::Deserialize;

use super::{
    CloudClient, answer_text, build_request, check_cancel, check_status, is_https, json_object,
    output_error,
};
use crate::AssistError;
use crate::proposal::DifferenceQuestion;

/// The version of the 2B explanation prompt, kept with each answer in the log.
pub const EXPLAIN_PROMPT_TEMPLATE_VERSION: &str = "cloud-2b-explain-v1";

/// The answer's only shape.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    cause: String,
}

/// What a cause means, as the prompt explains it.
fn meaning(cause: DifferenceCause) -> &'static str {
    match cause {
        DifferenceCause::LineMissingFromVoucher => {
            "the supplier's invoice has a line, such as freight, that the purchase voucher lacks"
        }
        DifferenceCause::LineMissingFromInvoice => {
            "the purchase voucher has a line that the supplier did not bill"
        }
        DifferenceCause::TaxEnteredDifferently => {
            "the tax rate or the tax head is entered differently on one side"
        }
        DifferenceCause::TaxableEnteredDifferently => {
            "the taxable value is entered differently on one side"
        }
        DifferenceCause::CannotTell => "the figures do not point to one cause",
    }
}

/// The user message for `question`: directions and causes only.
fn explain_message(question: &DifferenceQuestion) -> String {
    let mut message = format!(
        "TASK: A purchase record in the supplier's GSTR-2B statement differs from the purchase \
         voucher in the books. Compared with the books, the 2B taxable value is {} and the 2B \
         tax is {}. Choose the most likely cause from this list:",
        question.taxable.word(),
        question.tax.word()
    );
    for cause in &question.causes {
        message.push_str("\n- ");
        message.push_str(cause.name());
        message.push_str(": ");
        message.push_str(meaning(*cause));
    }
    message.push_str(
        "\nANSWER: only the JSON object {\"cause\": \"<one name from the list>\"}, with no other \
         field and no text.",
    );
    message
}

/// The cause in `text`, refused unless it is exactly one of `allowed`.
fn read_cause(text: &str, allowed: &[DifferenceCause]) -> Result<DifferenceCause, AssistError> {
    let json = json_object(text).ok_or_else(|| output_error("the answer has no JSON object"))?;
    let answer: Answer = serde_json::from_str(json).map_err(|_| {
        output_error("the answer is not one cause name: {\"cause\": \"<name>\"} and nothing else")
    })?;
    let cause = DifferenceCause::from_name(&answer.cause)
        .ok_or_else(|| output_error("the answer names no cause from the list"))?;
    if allowed.contains(&cause) {
        Ok(cause)
    } else {
        Err(output_error(&format!(
            "the cause \"{}\" does not fit the figures the engine compared",
            cause.name()
        )))
    }
}

impl CloudClient {
    /// Asks the provider which of `question`'s causes most likely explains a 2B value difference.
    ///
    /// # Errors
    /// [`AssistError::Cancelled`], [`AssistError::Unsupported`] (an endpoint that is not https, or
    /// no cause offered), [`AssistError::Key`], [`AssistError::Network`], or
    /// [`AssistError::Output`] when the answer is anything but one offered cause name.
    pub fn explain_difference(
        &self,
        question: &DifferenceQuestion,
        cancel: &CancelToken,
    ) -> Result<DifferenceCause, AssistError> {
        check_cancel(cancel)?;
        let unsupported = |reason: &str| {
            AssistError::Unsupported(Unsupported {
                what: "explaining a 2B difference in the cloud".to_owned(),
                reason: reason.to_owned(),
            })
        };
        if !is_https(&self.config.endpoint) {
            return Err(unsupported(
                "the endpoint must start with https://; change it in the assistant settings",
            ));
        }
        if question.causes.is_empty() {
            return Err(unsupported("the engine found no cause to offer"));
        }
        let key = self
            .keys
            .api_key(&self.config.key_service, &self.config.key_account)?;
        let key = key.trim();
        if key.is_empty() {
            return Err(AssistError::Key {
                reason: "the saved API key is empty; save it again in the assistant settings"
                    .to_owned(),
            });
        }
        check_cancel(cancel)?;
        let request = build_request(&self.config, key, &explain_message(question));
        let response = self.transport.post(&request)?;
        check_cancel(cancel)?;
        check_status(response.status)?;
        let text = answer_text(self.config.provider, &response.body)?;
        read_cause(&text, &question.causes)
    }
}
