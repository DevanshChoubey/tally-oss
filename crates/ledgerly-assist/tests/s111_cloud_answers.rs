//! Round s111: the cloud answer is read from every text block, and an answer that was cut off or
//! refused is said to be so and never used. No test opens a connection.
//!
//! Provenance (derived). In the Messages format `content` is a list of blocks of several types: a
//! model that thinks sends a `thinking` block before its `text`, and one reply can hold several
//! `text` blocks; `stop_reason` says why it ended (`end_turn`, `max_tokens`, `stop_sequence`,
//! `tool_use`, `pause_turn`, `refusal`, `model_context_window_exceeded`, `server_timeout`,
//! `schema_enforcement_failed`):
//! <https://platform.claude.com/docs/en/build-with-claude/handling-stop-reasons>, read 2026-12-25.
//! In the chat-completions format `finish_reason` is `stop`, `length`, `tool_calls`,
//! `content_filter` or `function_call`, and `message.refusal` holds the words of a refusal:
//! <https://github.com/openai/openai-python/blob/main/src/openai/types/chat/chat_completion.py>
//! and `chat_completion_message.py` beside it, read 2026-12-25.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_assist::cloud::{
    CloudClient, CloudConfig, CloudProvider, CloudRequest, CloudResponse, CloudTransport,
    MemoryVault,
};
use ledgerly_assist::{AssistError, DifferenceQuestion, Direction};
use ledgerly_core::CancelToken;
use ledgerly_gst::recon2b::DifferenceCause;
use serde_json::{Value, json};

const ANSWER: &str = r#"{"cause": "line_missing_from_voucher"}"#;

struct Fixed(String);

impl CloudTransport for Fixed {
    fn post(&self, _request: &CloudRequest) -> Result<CloudResponse, AssistError> {
        Ok(CloudResponse {
            status: 200,
            body: self.0.clone(),
        })
    }
}

/// What the client makes of the reply `body`.
fn read(provider: CloudProvider, body: &Value) -> Result<DifferenceCause, AssistError> {
    let config = CloudConfig {
        provider,
        endpoint: "https://llm.example.invalid/v1/answer".to_owned(),
        model: "model-s111".to_owned(),
        key_service: "ledgerly".to_owned(),
        key_account: "company-1".to_owned(),
        max_output_tokens: 256,
    };
    let question = DifferenceQuestion {
        taxable: Direction::Higher,
        tax: Direction::Higher,
        causes: vec![
            DifferenceCause::LineMissingFromVoucher,
            DifferenceCause::CannotTell,
        ],
    };
    CloudClient::new(
        config,
        Box::new(MemoryVault::with_key("ledgerly", "company-1", "fictional")),
        Box::new(Fixed(body.to_string())),
    )
    .explain_difference(&question, &CancelToken::new())
}

fn messages(content: &Value, stop_reason: &str) -> Result<DifferenceCause, AssistError> {
    read(
        CloudProvider::Anthropic,
        &json!({"content": content, "stop_reason": stop_reason}),
    )
}

fn chat(message: &Value, finish_reason: &str) -> Result<DifferenceCause, AssistError> {
    read(
        CloudProvider::OpenAiCompatible,
        &json!({"choices": [{"message": message, "finish_reason": finish_reason}]}),
    )
}

fn refused(out: Result<DifferenceCause, AssistError>) -> String {
    match out {
        Err(AssistError::Output { reason }) => reason,
        other => panic!("expected a refused answer, got {other:?}"),
    }
}

#[test]
fn an_answer_after_a_thinking_block_is_read() {
    for thinking in ["", "The {taxable} value is higher."] {
        let out = messages(
            &json!([
                {"type": "thinking", "thinking": thinking, "signature": "c2ln"},
                {"type": "text", "text": ANSWER},
            ]),
            "end_turn",
        );
        assert_eq!(out.unwrap(), DifferenceCause::LineMissingFromVoucher);
    }
}

#[test]
fn an_answer_split_over_several_text_blocks_is_joined() {
    let (head, tail) = ANSWER.split_at(12);
    let out = messages(
        &json!([
            {"type": "text", "text": head},
            {"type": "a_block_of_a_later_day", "text": "not the answer"},
            {"type": "text", "text": tail},
        ]),
        "end_turn",
    );
    assert_eq!(out.unwrap(), DifferenceCause::LineMissingFromVoucher);
}

#[test]
fn an_answer_with_no_text_block_is_refused() {
    let out = messages(&json!([{"type": "thinking", "thinking": "x"}]), "end_turn");
    assert!(refused(out).contains("no text"));
    assert!(refused(messages(&json!([]), "end_turn")).contains("no text"));
}

/// Even when the text that arrived reads as a whole answer.
#[test]
fn a_cut_off_answer_is_not_used() {
    for reason in [
        "max_tokens",
        "model_context_window_exceeded",
        "server_timeout",
    ] {
        let out = messages(&json!([{"type": "text", "text": ANSWER}]), reason);
        assert!(refused(out).contains("cut off"), "{reason}");
    }
    // All the room went on thinking: said as cut off, not as "no text".
    let out = messages(&json!([{"type": "thinking", "thinking": ""}]), "max_tokens");
    assert!(refused(out).contains("cut off"));
    let out = chat(&json!({"content": ANSWER}), "length");
    assert!(refused(out).contains("cut off"));
}

#[test]
fn a_refused_answer_says_the_provider_declined() {
    assert!(refused(messages(&json!([]), "refusal")).contains("declined"));
    let part = json!([{"type": "text", "text": ANSWER}]);
    assert!(refused(messages(&part, "refusal")).contains("declined"));
    let words = json!({"content": null, "refusal": "I cannot help with that."});
    assert!(refused(chat(&words, "stop")).contains("declined"));
    let filtered = json!({"content": ANSWER});
    assert!(refused(chat(&filtered, "content_filter")).contains("declined"));
}

/// A reason that does not mean the answer is complete is not taken for one.
#[test]
fn an_unfinished_answer_names_its_stop_reason() {
    for reason in ["tool_use", "pause_turn", "schema_enforcement_failed", "new"] {
        let out = messages(&json!([{"type": "text", "text": ANSWER}]), reason);
        assert!(refused(out).contains(reason));
    }
    let out = chat(&json!({"content": ANSWER}), "tool_calls");
    assert!(refused(out).contains("tool_calls"));
}

#[test]
fn a_complete_answer_is_still_read() {
    for reason in ["end_turn", "stop_sequence"] {
        let out = messages(&json!([{"type": "text", "text": ANSWER}]), reason);
        assert_eq!(out.unwrap(), DifferenceCause::LineMissingFromVoucher);
    }
    let out = chat(&json!({"content": ANSWER, "refusal": null}), "stop");
    assert_eq!(out.unwrap(), DifferenceCause::LineMissingFromVoucher);
}
