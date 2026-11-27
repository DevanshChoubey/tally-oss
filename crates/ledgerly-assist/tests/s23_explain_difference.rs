//! Round s23: the cloud provider explains a 2B value difference by naming one cause from a fixed
//! list, and nothing else (coordinator decision 2026-11-27). The request carries only which way
//! each figure differs and the causes the engine found consistent: no amount, GSTIN or invoice
//! number, so the provider has no figure to echo. The answer is one cause name; anything more is
//! refused, and prose around the JSON is dropped, so no number the provider writes can come back.
//! No test opens a connection: the transport is a recording double.
//!
//! Provenance (derived). Envelopes: the Messages reply `{"content":[{"type":"text","text":...}]}`
//! (platform.claude.com/docs/en/api/messages, read 2026-11-28) and the chat-completions reply
//! `{"choices":[{"message":{"content":...}}]}` (developers.openai.com/api/reference/resources/
//! chat/subresources/completions/methods/create, read 2026-11-28). The cause names are
//! `ledgerly-gst`'s `DifferenceCause::name`.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap, panic and index"
)]

use std::sync::{Arc, Mutex};

use ledgerly_assist::cloud::{
    CloudClient, CloudConfig, CloudProvider, CloudRequest, CloudResponse, CloudTransport,
    MemoryVault,
};
use ledgerly_assist::{AssistError, DifferenceQuestion, Direction};
use ledgerly_core::CancelToken;
use ledgerly_gst::recon2b::DifferenceCause;
use serde_json::{Value, json};

/// Records each request and answers with the model text `text` in the format's envelope.
#[derive(Clone)]
struct Recording {
    provider: CloudProvider,
    text: String,
    sent: Arc<Mutex<Vec<CloudRequest>>>,
}

impl CloudTransport for Recording {
    fn post(&self, request: &CloudRequest) -> Result<CloudResponse, AssistError> {
        self.sent.lock().unwrap().push(request.clone());
        let body = match self.provider {
            CloudProvider::Anthropic => json!({"content": [{"type": "text", "text": self.text}]}),
            CloudProvider::OpenAiCompatible => {
                json!({"choices": [{"message": {"content": self.text}}]})
            }
        };
        Ok(CloudResponse {
            status: 200,
            body: body.to_string(),
        })
    }
}

fn client(provider: CloudProvider, text: &str) -> (CloudClient, Arc<Mutex<Vec<CloudRequest>>>) {
    let sent = Arc::new(Mutex::new(Vec::new()));
    let config = CloudConfig {
        provider,
        endpoint: match provider {
            CloudProvider::Anthropic => "https://api.anthropic.com/v1/messages".to_owned(),
            CloudProvider::OpenAiCompatible => {
                "https://llm.example.invalid/v1/chat/completions".to_owned()
            }
        },
        model: "model-explain".to_owned(),
        key_service: "ledgerly".to_owned(),
        key_account: "company-1".to_owned(),
        max_output_tokens: 256,
    };
    let client = CloudClient::new(
        config,
        Box::new(MemoryVault::with_key(
            "ledgerly",
            "company-1",
            "fictional-key-explain-s23",
        )),
        Box::new(Recording {
            provider,
            text: text.to_owned(),
            sent: Arc::clone(&sent),
        }),
    );
    (client, sent)
}

/// Nilgiri's question: 2B higher on both figures, so the engine allows two causes.
fn nilgiri() -> DifferenceQuestion {
    DifferenceQuestion {
        taxable: Direction::Higher,
        tax: Direction::Higher,
        causes: vec![
            DifferenceCause::LineMissingFromVoucher,
            DifferenceCause::CannotTell,
        ],
    }
}

/// The user message of a request, in either format.
fn user_message(request: &CloudRequest) -> String {
    let body: Value = serde_json::from_str(&request.body).unwrap();
    body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["role"] == "user")
        .unwrap()["content"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn the_request_names_the_directions_and_the_allowed_causes_and_no_figure() {
    for provider in [CloudProvider::Anthropic, CloudProvider::OpenAiCompatible] {
        let (client, sent) = client(provider, r#"{"cause": "line_missing_from_voucher"}"#);
        let cause = client
            .explain_difference(&nilgiri(), &CancelToken::new())
            .unwrap();
        assert_eq!(cause, DifferenceCause::LineMissingFromVoucher);
        let sent = sent.lock().unwrap().clone();
        assert_eq!(sent.len(), 1);
        let message = user_message(&sent[0]);
        assert!(message.contains("taxable value is higher"), "{message}");
        assert!(message.contains("tax is higher"), "{message}");
        assert!(message.contains("line_missing_from_voucher"), "{message}");
        assert!(message.contains("cannot_tell"), "{message}");
        assert!(
            !message.contains("tax_entered_differently"),
            "a cause the engine ruled out is not offered: {message}"
        );
        // The statement's own name ("GSTR-2B", "2B") is the only digit allowed.
        let words = message.replace("GSTR-2B", "").replace("2B", "");
        assert!(
            !words.chars().any(|c| c.is_ascii_digit()),
            "no figure, date or number is sent: {message}"
        );
    }
}

#[test]
fn an_answer_with_anything_beside_the_cause_is_refused() {
    for text in [
        r#"{"cause": "line_missing_from_voucher", "amount": "2950.00"}"#,
        r#"{"cause": "line_missing_from_voucher 2950"}"#,
        r#"{"cause": "Line_Missing_From_Voucher"}"#,
        r#"{"cause": 2950}"#,
        r#"{"cause": ["line_missing_from_voucher"]}"#,
        r#"{"reason": "freight of 2,500.00"}"#,
        "freight of 2,500.00 is missing",
    ] {
        let (client, _sent) = client(CloudProvider::Anthropic, text);
        let read = client.explain_difference(&nilgiri(), &CancelToken::new());
        assert!(
            matches!(read, Err(AssistError::Output { .. })),
            "{text}: {read:?}"
        );
    }
}

#[test]
fn a_cause_the_engine_ruled_out_is_refused() {
    let (client, _sent) = client(
        CloudProvider::Anthropic,
        r#"{"cause": "tax_entered_differently"}"#,
    );
    let read = client.explain_difference(&nilgiri(), &CancelToken::new());
    let Err(AssistError::Output { reason }) = read else {
        panic!("refused: {read:?}");
    };
    assert!(reason.contains("does not fit"), "{reason}");
}

#[test]
fn prose_around_the_answer_is_dropped_with_every_number_in_it() {
    let (client, _sent) = client(
        CloudProvider::OpenAiCompatible,
        "The 2B value is higher by 31,337.00 because of freight.\n{\"cause\": \"cannot_tell\"}\nTotal 31,337.00",
    );
    let cause = client
        .explain_difference(&nilgiri(), &CancelToken::new())
        .unwrap();
    // The answer is the bare cause: there is no field a number could be carried in.
    assert_eq!(cause, DifferenceCause::CannotTell);
    assert!(!format!("{cause:?}").contains("31"));
}

#[test]
fn a_cancel_or_a_plain_http_endpoint_sends_nothing() {
    let (client, sent) = client(CloudProvider::Anthropic, r#"{"cause": "cannot_tell"}"#);
    let cancel = CancelToken::new();
    cancel.cancel();
    assert!(matches!(
        client.explain_difference(&nilgiri(), &cancel),
        Err(AssistError::Cancelled)
    ));
    let mut config = client.config().clone();
    config.endpoint = "http://llm.example.invalid/v1/messages".to_owned();
    let plain = CloudClient::new(
        config,
        Box::new(MemoryVault::with_key("ledgerly", "company-1", "k")),
        Box::new(Recording {
            provider: CloudProvider::Anthropic,
            text: String::new(),
            sent: Arc::clone(&sent),
        }),
    );
    assert!(matches!(
        plain.explain_difference(&nilgiri(), &CancelToken::new()),
        Err(AssistError::Unsupported(_))
    ));
    assert!(sent.lock().unwrap().is_empty());
}

#[test]
fn a_question_with_no_allowed_cause_is_refused_before_sending() {
    let (client, sent) = client(CloudProvider::Anthropic, r#"{"cause": "cannot_tell"}"#);
    let question = DifferenceQuestion {
        taxable: Direction::Same,
        tax: Direction::Same,
        causes: Vec::new(),
    };
    assert!(matches!(
        client.explain_difference(&question, &CancelToken::new()),
        Err(AssistError::Unsupported(_))
    ));
    assert!(sent.lock().unwrap().is_empty());
}
