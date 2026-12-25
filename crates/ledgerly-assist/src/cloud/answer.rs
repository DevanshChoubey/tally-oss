//! The model's text out of the provider's envelope, and whether the answer is whole.
//!
//! In the Messages format `content` is a list of blocks: a thinking block can stand before the
//! text, and the text can be in several blocks, so every `text` block is read and the others are
//! passed over. `stop_reason` says why the answer ended
//! (<https://platform.claude.com/docs/en/build-with-claude/handling-stop-reasons>, read
//! 2026-12-25). In the chat-completions format `finish_reason` and `message.refusal` say it
//! (<https://github.com/openai/openai-python/blob/main/src/openai/types/chat/chat_completion.py>,
//! read 2026-12-25). An answer that was cut off or declined is never used, even when the part that
//! came reads as a whole one.

use serde_json::Value;

use super::{CloudProvider, output_error};
use crate::AssistError;

/// Why the answer ended, as far as using it goes.
enum Ending<'a> {
    Whole,
    CutOff,
    Declined,
    /// Any other reason: the answer is not known to be finished.
    Other(&'a str),
}

impl Ending<'_> {
    fn check(&self) -> Result<(), AssistError> {
        match self {
            Ending::Whole => Ok(()),
            Ending::CutOff => Err(output_error(
                "the answer was cut off at the length limit, so it is not used; ask for less at a time",
            )),
            Ending::Declined => Err(output_error("the provider declined to answer this request")),
            Ending::Other(reason) => Err(output_error(&format!(
                "the provider stopped before finishing the answer ({reason}), so it is not used"
            ))),
        }
    }
}

/// The model's text of a complete answer.
///
/// # Errors
/// [`AssistError::Output`] when the body is not JSON, the answer was cut off, declined or not
/// finished, or it holds no text.
pub(super) fn answer_text(provider: CloudProvider, body: &str) -> Result<String, AssistError> {
    let value: Value = serde_json::from_str(body)
        .map_err(|_| output_error("the provider's answer is not JSON"))?;
    let text = match provider {
        CloudProvider::OpenAiCompatible => chat_text(&value)?,
        CloudProvider::Anthropic => messages_text(&value)?,
    };
    if text.trim().is_empty() {
        return Err(output_error("the provider's answer has no text"));
    }
    Ok(text)
}

/// The Messages format. A reply always carries `stop_reason`; one without it is judged by its
/// text alone.
fn messages_text(value: &Value) -> Result<String, AssistError> {
    match value.get("stop_reason").and_then(Value::as_str) {
        None | Some("end_turn" | "stop_sequence") => Ending::Whole,
        Some("max_tokens" | "model_context_window_exceeded" | "server_timeout") => Ending::CutOff,
        Some("refusal") => Ending::Declined,
        Some(other) => Ending::Other(other),
    }
    .check()?;
    let blocks = value.get("content").and_then(Value::as_array);
    Ok(blocks
        .into_iter()
        .flatten()
        .filter(|block| block.get("type").and_then(Value::as_str) == Some("text"))
        .filter_map(|block| block.get("text").and_then(Value::as_str))
        .collect())
}

/// The chat-completions format. Many servers speak it and some have finish reasons of their own,
/// so only the reasons the format defines as unfinished are refused.
fn chat_text(value: &Value) -> Result<String, AssistError> {
    let choice = value.get("choices").and_then(|c| c.get(0));
    let message = choice.and_then(|c| c.get("message"));
    let field = |name: &str| message.and_then(|m| m.get(name)).and_then(Value::as_str);
    if field("refusal").is_some_and(|words| !words.trim().is_empty()) {
        Ending::Declined.check()?;
    }
    match choice
        .and_then(|c| c.get("finish_reason"))
        .and_then(Value::as_str)
    {
        Some("length") => Ending::CutOff,
        Some("content_filter") => Ending::Declined,
        Some(other @ ("tool_calls" | "function_call")) => Ending::Other(other),
        None | Some(_) => Ending::Whole,
    }
    .check()?;
    Ok(field("content").unwrap_or_default().to_owned())
}
