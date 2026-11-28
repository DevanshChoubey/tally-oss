//! Round s21: a bill read by the user's cloud provider after the per-document confirmation
//! (coordinator decision of 2026-11-27). The requests go over real HTTP to a mock server on
//! 127.0.0.1 started by each test; nothing reaches a real provider. The client still sees an
//! https endpoint: the test transport alone sends to the loopback server instead.
//!
//! Provenance (derived):
//! - Request shapes: the Messages image block `{"type":"image","source":{"type":"base64",
//!   "media_type":"image/png","data":...}}` before the text block, the PDF `document` block, and
//!   the chat-completions `image_url` part whose url is a base64 data URL; read 2026-11-28 at
//!   platform.claude.com/docs/en/build-with-claude/vision, .../pdf-support and
//!   developers.openai.com/api/reference/resources/chat/subresources/completions/methods/create.
//! - The bill lines are `fixtures/ocrs/bill-right.ocrs.json`, observed from ocrs 0.14.0 on
//!   2026-11-27: the right-aligned bill whose labels and amounts ocrs returns as separate lines.
//! - The GSTIN 29ABCDE1234F1ZW is `ledgerly-core`'s hand-derived vector; the redactor numbers it
//!   `[GSTIN_1]`.
//! - The joined boxes: "Taxable Value" is [38, 240, 179, 24] and "15,000.00" is
//!   [729, 238, 129, 28]; the union runs x 38..858, y 238..266, so [38, 238, 820, 28].
//! - base64: RFC 4648 section 10 test vectors.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap, panic and index"
)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ledgerly_assist::AssistError;
use ledgerly_assist::cloud::{
    BillToSend, CloudClient, CloudConfig, CloudProvider, CloudRequest, CloudResponse,
    CloudTransport, MemoryVault, base64_encode,
};
use ledgerly_assist::ocr::OcrOutput;
use ledgerly_assist::review::NEEDS_REVIEW_PERMILLE;
use ledgerly_core::CancelToken;
use serde_json::{Value, json};

const KEY: &str = "fictional-key-bill-s21";
const HASH: &str = "83642c6010b80407adda0e2e9dd9af3a87be482c71b5623e2b2f946b6c6f104e";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\nfictional pixels";

/// One request as the mock server received it.
#[derive(Debug, Clone)]
struct Received {
    path: String,
    headers: Vec<(String, String)>,
    body: String,
}

/// An HTTP server on 127.0.0.1 that records each request and answers every one with `reply`.
struct MockServer {
    port: u16,
    received: Arc<Mutex<Vec<Received>>>,
}

impl MockServer {
    fn start(reply: String) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let received = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&received);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                stream
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut first = String::new();
                reader.read_line(&mut first).unwrap();
                let path = first.split_whitespace().nth(1).unwrap_or("").to_owned();
                let mut headers = Vec::new();
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    let line = line.trim_end();
                    if line.is_empty() {
                        break;
                    }
                    let (name, value) = line.split_once(':').unwrap();
                    headers.push((name.trim().to_ascii_lowercase(), value.trim().to_owned()));
                }
                let length: usize = headers
                    .iter()
                    .find(|(n, _)| n == "content-length")
                    .map_or(0, |(_, v)| v.parse().unwrap());
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                log.lock().unwrap().push(Received {
                    path,
                    headers,
                    body: String::from_utf8(body).unwrap(),
                });
                let answer = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    reply.len(),
                    reply
                );
                stream.write_all(answer.as_bytes()).unwrap();
            }
        });
        MockServer { port, received }
    }

    fn received(&self) -> Vec<Received> {
        self.received.lock().unwrap().clone()
    }
}

/// Sends each request, as built, to the mock server: same path, headers and body over plain
/// HTTP on the loopback interface.
struct Loopback {
    port: u16,
    agent: ureq::Agent,
}

impl Loopback {
    fn new(port: u16) -> Self {
        let config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(20)))
            .build();
        Loopback {
            port,
            agent: ureq::Agent::new_with_config(config),
        }
    }
}

impl CloudTransport for Loopback {
    fn post(&self, request: &CloudRequest) -> Result<CloudResponse, AssistError> {
        let path = request
            .url
            .strip_prefix("https://")
            .and_then(|rest| rest.find('/').map(|i| rest[i..].to_owned()))
            .unwrap();
        let mut builder = self
            .agent
            .post(format!("http://127.0.0.1:{}{path}", self.port));
        for (name, value) in &request.headers {
            builder = builder.header(name.as_str(), value.as_str());
        }
        let mut response =
            builder
                .send(request.body.as_str())
                .map_err(|e| AssistError::Network {
                    reason: e.to_string(),
                })?;
        Ok(CloudResponse {
            status: response.status().as_u16(),
            body: response.body_mut().read_to_string().unwrap(),
        })
    }
}

fn config(provider: CloudProvider) -> CloudConfig {
    CloudConfig {
        provider,
        endpoint: match provider {
            CloudProvider::Anthropic => "https://api.anthropic.com/v1/messages".to_owned(),
            CloudProvider::OpenAiCompatible => {
                "https://llm.example.invalid/v1/chat/completions".to_owned()
            }
        },
        model: "model-bills".to_owned(),
        key_service: "ledgerly".to_owned(),
        key_account: "company-1".to_owned(),
        max_output_tokens: 1024,
    }
}

/// The provider's envelope around `text`, in `provider`'s format.
fn envelope(provider: CloudProvider, text: &str) -> String {
    match provider {
        CloudProvider::Anthropic => json!({"content": [{"type": "text", "text": text}]}),
        CloudProvider::OpenAiCompatible => {
            json!({"choices": [{"message": {"role": "assistant", "content": text}}]})
        }
    }
    .to_string()
}

fn client(provider: CloudProvider, server: &MockServer) -> CloudClient {
    CloudClient::new(
        config(provider),
        Box::new(MemoryVault::with_key("ledgerly", "company-1", KEY)),
        Box::new(Loopback::new(server.port)),
    )
}

fn right_bill() -> OcrOutput {
    serde_json::from_str(include_str!("fixtures/ocrs/bill-right.ocrs.json")).unwrap()
}

/// The answer a provider gives for the right-aligned bill: labels joined to their amounts,
/// citing the numbered lines (L5 "Taxable Value" with L10 "15,000.00", and so on).
const JOINED: &str = r#"{"BillLines": [
 {"text": "Supplier Kaveri Stationers", "from": [1]},
 {"text": "GSTIN [GSTIN_1]", "from": [2]},
 {"text": "Invoice No KS/2026/0042", "from": [3]},
 {"text": "Date 15/03/2026", "from": [4]},
 {"text": "Taxable Value 15,000.00", "from": [5, 10]},
 {"text": "CGST @ 9% 1,350.00", "from": [6, 11]},
 {"text": "SGST @ 9% 1,350.00", "from": [7, 12]},
 {"text": "Total Tax 2,700.00", "from": [8, 13]},
 {"text": "Total 17,700.00", "from": [9, 14]}]}"#;

fn header<'a>(r: &'a Received, name: &str) -> Option<&'a str> {
    r.headers
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v.as_str())
}

#[test]
fn the_text_path_sends_the_redacted_lines_and_no_image_and_reads_back_lines_to_review() {
    let server = MockServer::start(envelope(CloudProvider::Anthropic, JOINED));
    let bill = right_bill();
    let outcome = client(CloudProvider::Anthropic, &server)
        .read_bill(
            &BillToSend::Text { lines: &bill },
            HASH,
            &CancelToken::new(),
        )
        .unwrap();
    let got = server.received();
    assert_eq!(got.len(), 1);
    let r = &got[0];
    assert_eq!(r.path, "/v1/messages");
    assert_eq!(header(r, "x-api-key"), Some(KEY));
    assert!(!r.body.contains(KEY), "the key is never in the body");
    assert!(
        !r.body.contains("29ABCDE1234F1ZW"),
        "the GSTIN left redacted"
    );
    assert!(!r.body.contains("base64"), "no file on the text path");
    assert!(
        !r.body.contains("\"image\""),
        "no image block on the text path"
    );
    let body: Value = serde_json::from_str(&r.body).unwrap();
    assert_eq!(body["model"], "model-bills");
    let message = body["messages"][0]["content"].as_str().unwrap();
    assert!(message.contains("\nL2: GSTIN: [GSTIN_1]\n"), "{message}");
    assert!(message.contains("\nL10: 15,000.00\n"), "{message}");
    assert_eq!(outcome.sent, message);

    assert_eq!(outcome.ocr.doc_hash, HASH);
    assert_eq!(outcome.ocr.lines.len(), 9);
    assert!(
        outcome
            .ocr
            .lines
            .iter()
            .all(|l| l.confidence_permille == NEEDS_REVIEW_PERMILLE)
    );
    // The placeholder is restored on this computer.
    assert_eq!(outcome.ocr.lines[1].text, "GSTIN 29ABCDE1234F1ZW");
    let taxable = &outcome.ocr.lines[4];
    assert_eq!(taxable.text, "Taxable Value 15,000.00");
    assert_eq!(taxable.bbox, [38, 238, 820, 28]);
}

#[test]
fn the_text_path_in_the_chat_format_sends_a_plain_message_with_a_bearer_key() {
    let server = MockServer::start(envelope(CloudProvider::OpenAiCompatible, JOINED));
    let bill = right_bill();
    let outcome = client(CloudProvider::OpenAiCompatible, &server)
        .read_bill(
            &BillToSend::Text { lines: &bill },
            HASH,
            &CancelToken::new(),
        )
        .unwrap();
    let r = &server.received()[0];
    assert_eq!(r.path, "/v1/chat/completions");
    assert_eq!(
        header(r, "authorization"),
        Some(format!("Bearer {KEY}").as_str())
    );
    let body: Value = serde_json::from_str(&r.body).unwrap();
    assert_eq!(body["messages"][0]["role"], "system");
    assert!(
        body["messages"][1]["content"]
            .as_str()
            .unwrap()
            .contains("L14: 17,700.00")
    );
    assert!(!r.body.contains("image_url"));
    assert_eq!(outcome.ocr.lines[8].text, "Total 17,700.00");
}

#[test]
fn the_image_path_sends_the_image_block_in_the_messages_format() {
    let answer = r#"{"BillLines": [{"text": "Total 17,700.00", "from": []}]}"#;
    let server = MockServer::start(envelope(CloudProvider::Anthropic, answer));
    let outcome = client(CloudProvider::Anthropic, &server)
        .read_bill(
            &BillToSend::File {
                bytes: PNG,
                media_type: "image/png",
            },
            HASH,
            &CancelToken::new(),
        )
        .unwrap();
    let r = &server.received()[0];
    let body: Value = serde_json::from_str(&r.body).unwrap();
    let content = &body["messages"][0]["content"];
    assert_eq!(content[0]["type"], "image");
    assert_eq!(content[0]["source"]["type"], "base64");
    assert_eq!(content[0]["source"]["media_type"], "image/png");
    assert_eq!(content[0]["source"]["data"], base64_encode(PNG));
    assert_eq!(content[1]["type"], "text");
    // No box comes from a provider: a line read from the image has none.
    assert_eq!(outcome.ocr.lines[0].bbox, [0; 4]);
    assert_eq!(
        outcome.ocr.lines[0].confidence_permille,
        NEEDS_REVIEW_PERMILLE
    );
    assert_eq!(outcome.ocr.doc_hash, HASH);
}

#[test]
fn a_pdf_goes_as_a_document_block_to_the_messages_format_only() {
    let answer = r#"{"BillLines": [{"text": "Total 17,700.00", "from": []}]}"#;
    let server = MockServer::start(envelope(CloudProvider::Anthropic, answer));
    let pdf = BillToSend::File {
        bytes: b"%PDF-1.7 fictional",
        media_type: "application/pdf",
    };
    client(CloudProvider::Anthropic, &server)
        .read_bill(&pdf, HASH, &CancelToken::new())
        .unwrap();
    let body: Value = serde_json::from_str(&server.received()[0].body).unwrap();
    let block = &body["messages"][0]["content"][0];
    assert_eq!(block["type"], "document");
    assert_eq!(block["source"]["media_type"], "application/pdf");

    let chat = MockServer::start(envelope(CloudProvider::OpenAiCompatible, answer));
    let Err(AssistError::Unsupported(u)) =
        client(CloudProvider::OpenAiCompatible, &chat).read_bill(&pdf, HASH, &CancelToken::new())
    else {
        panic!("a chat endpoint takes no PDF");
    };
    assert!(u.reason.contains("PNG"), "{}", u.reason);
    assert!(chat.received().is_empty(), "nothing was sent");
}

#[test]
fn the_image_path_in_the_chat_format_sends_a_data_url() {
    let answer = r#"{"BillLines": [{"text": "Total 17,700.00", "from": []}]}"#;
    let server = MockServer::start(envelope(CloudProvider::OpenAiCompatible, answer));
    client(CloudProvider::OpenAiCompatible, &server)
        .read_bill(
            &BillToSend::File {
                bytes: PNG,
                media_type: "image/png",
            },
            HASH,
            &CancelToken::new(),
        )
        .unwrap();
    let body: Value = serde_json::from_str(&server.received()[0].body).unwrap();
    let parts = &body["messages"][1]["content"];
    assert_eq!(parts[0]["type"], "text");
    assert_eq!(parts[1]["type"], "image_url");
    assert_eq!(
        parts[1]["image_url"]["url"],
        format!("data:image/png;base64,{}", base64_encode(PNG))
    );
}

#[test]
fn a_number_the_provider_writes_that_is_not_printed_is_refused() {
    let answer = r#"{"BillLines": [{"text": "Total 18,700.00", "from": [9, 14]}]}"#;
    let server = MockServer::start(envelope(CloudProvider::Anthropic, answer));
    let bill = right_bill();
    let Err(AssistError::Output { reason }) = client(CloudProvider::Anthropic, &server).read_bill(
        &BillToSend::Text { lines: &bill },
        HASH,
        &CancelToken::new(),
    ) else {
        panic!("an amount not on the bill is refused");
    };
    assert!(reason.contains("18,700.00"), "{reason}");
}

#[test]
fn a_line_cited_that_was_not_sent_or_a_payload_beyond_the_lines_is_refused() {
    let bill = right_bill();
    for answer in [
        r#"{"BillLines": [{"text": "Total 17,700.00", "from": [15]}]}"#,
        r#"{"BillLines": [{"text": "Total 17,700.00", "from": []}]}"#,
        r#"{"BillLines": [{"text": "Total 17,700.00", "from": [14], "total": 99}]}"#,
        r#"{"BillLines": [], "Note": "the total is 99"}"#,
    ] {
        let server = MockServer::start(envelope(CloudProvider::Anthropic, answer));
        let read = client(CloudProvider::Anthropic, &server).read_bill(
            &BillToSend::Text { lines: &bill },
            HASH,
            &CancelToken::new(),
        );
        assert!(
            matches!(read, Err(AssistError::Output { .. })),
            "{answer}: {read:?}"
        );
    }
}

#[test]
fn a_preview_reads_no_key_and_sends_nothing() {
    let server = MockServer::start(envelope(CloudProvider::Anthropic, JOINED));
    let bill = right_bill();
    let c = client(CloudProvider::Anthropic, &server);
    let text = c.preview_bill(&BillToSend::Text { lines: &bill }).unwrap();
    assert!(text.message.contains("L2: GSTIN: [GSTIN_1]"));
    assert_eq!(text.redactions.len(), 1);
    assert_eq!(text.file_bytes, None);
    let file = c
        .preview_bill(&BillToSend::File {
            bytes: PNG,
            media_type: "image/png",
        })
        .unwrap();
    assert_eq!(file.file_bytes, Some(PNG.len()));
    std::thread::sleep(Duration::from_millis(50));
    assert!(server.received().is_empty());
}

#[test]
fn base64_follows_the_rfc_4648_vectors() {
    for (plain, coded) in [
        ("", ""),
        ("f", "Zg=="),
        ("fo", "Zm8="),
        ("foo", "Zm9v"),
        ("foob", "Zm9vYg=="),
        ("fooba", "Zm9vYmE="),
        ("foobar", "Zm9vYmFy"),
    ] {
        assert_eq!(base64_encode(plain.as_bytes()), coded, "{plain}");
    }
}

#[test]
fn an_answer_for_an_image_that_cites_numbered_lines_is_refused() {
    // No numbered lines were sent with the image, so a citation of one cannot be true.
    let answer = r#"{"BillLines": [{"text": "Total 17,700.00", "from": [14]}]}"#;
    let server = MockServer::start(envelope(CloudProvider::Anthropic, answer));
    let read = client(CloudProvider::Anthropic, &server).read_bill(
        &BillToSend::File {
            bytes: PNG,
            media_type: "image/png",
        },
        HASH,
        &CancelToken::new(),
    );
    let Err(AssistError::Output { reason }) = read else {
        panic!("a citation of lines that were not sent is refused: {read:?}");
    };
    assert!(reason.contains("cites"), "{reason}");
}
