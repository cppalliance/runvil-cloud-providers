//! Unit tests for the OpenRouter provider normalizer and keyless fetch.

use crate::sheet_types::ModelKind;
use time::{Date, Month};

use super::*;

/// A trimmed excerpt of the verified live payload: a multimodal chat model
/// with pricing, cache read/write rates, supported parameters, default
/// parameters, and voices; an embedding model; and an expiring model with
/// video and audio inputs.
const LIST: &str = r#"{
  "data": [
    {
      "id": "openai/gpt-5.2",
      "canonical_slug": "openai/gpt-5.2",
      "name": "OpenAI: GPT-5.2",
      "created": 1767225600,
      "description": "Flagship multimodal model.",
      "context_length": 400000,
      "architecture": {
        "modality": "text+image->text",
        "input_modalities": ["text", "image", "file"],
        "output_modalities": ["text"],
        "instruct_type": null,
        "tokenizer": "GPT"
      },
      "pricing": {
        "prompt": "0.0000025",
        "completion": "0.00001",
        "input_cache_read": "0.00000025",
        "input_cache_write": "0.000003"
      },
      "top_provider": {
        "context_length": 400000,
        "max_completion_tokens": 128000,
        "is_moderated": false
      },
      "per_request_limits": null,
      "supported_parameters": ["tools", "structured_outputs", "reasoning", "max_tokens"],
      "default_parameters": { "temperature": 0.7 },
      "supported_voices": ["alloy", "nova"],
      "expiration_date": null
    },
    {
      "id": "qwen/qwen3-embedding-8b",
      "canonical_slug": "qwen/qwen3-embedding-8b",
      "name": "Qwen: Qwen3 Embedding 8B",
      "created": 1751500800,
      "description": "Embedding model.",
      "context_length": 32768,
      "architecture": {
        "modality": "text->embeddings",
        "input_modalities": ["text"],
        "output_modalities": ["embeddings"],
        "instruct_type": null,
        "tokenizer": "Qwen"
      },
      "pricing": {
        "prompt": "0.0000005",
        "completion": "0"
      },
      "top_provider": {
        "context_length": 32768,
        "max_completion_tokens": null,
        "is_moderated": false
      },
      "per_request_limits": null,
      "supported_parameters": [],
      "expiration_date": null
    },
    {
      "id": "google/gemini-2.0-flash-001",
      "canonical_slug": "google/gemini-2.0-flash-001",
      "name": "Google: Gemini 2.0 Flash",
      "created": 1735689600,
      "description": "Expiring multimodal model.",
      "context_length": 1048576,
      "architecture": {
        "modality": "text+image+video+audio->text",
        "input_modalities": ["text", "image", "video", "audio"],
        "output_modalities": ["text"],
        "instruct_type": "gemini",
        "tokenizer": "Gemini"
      },
      "pricing": {
        "prompt": "0.000001",
        "completion": "0.000002"
      },
      "top_provider": {
        "context_length": 1048576,
        "max_completion_tokens": 8192,
        "is_moderated": true
      },
      "per_request_limits": null,
      "supported_parameters": ["tools"],
      "expiration_date": "2026-12-31"
    }
  ],
  "total_count": 3,
  "links": { "next": null }
}"#;

fn entries() -> Vec<ModelEntry> {
    let page = serde_json::from_str::<ListResponse<WireModel>>(LIST).expect("fixture must parse");
    page.data.iter().map(normalize_model).collect()
}

#[test]
fn chat_model_maps_limits_modalities_parameters_and_usd_pricing() {
    let entry = &entries()[0];
    assert_eq!(entry.id, "openai/gpt-5.2");
    assert_eq!(entry.display_name, "OpenAI: GPT-5.2");
    assert_eq!(
        entry.description.as_deref(),
        Some("Flagship multimodal model.")
    );
    assert_eq!(entry.kind, ModelKind::Chat);
    assert_eq!(
        entry.released_at,
        Date::from_calendar_date(2026, Month::January, 1).ok()
    );
    assert_eq!(entry.context_window, Some(400_000));
    assert_eq!(entry.max_output, Some(128_000));
    assert_eq!(entry.images, Some(true));
    assert_eq!(entry.pdf_input, Some(true));
    assert_eq!(entry.video_input, Some(false));
    assert_eq!(entry.audio_input, Some(false));
    assert_eq!(entry.output_modalities, ["text"]);
    assert_eq!(entry.tool_calling, Some(true));
    assert_eq!(entry.structured_outputs, Some(true));
    assert_eq!(entry.thinking.supported, Some(true));
    assert_eq!(entry.thinking.enabled, None);
    assert_eq!(entry.thinking.adaptive, None);
    assert_eq!(
        entry.supported_parameters,
        ["tools", "structured_outputs", "reasoning", "max_tokens"]
    );
    assert_eq!(
        entry.default_temperature.map(f64::to_bits),
        Some(0.7f64.to_bits())
    );
    assert_eq!(entry.voices, ["alloy", "nova"]);
    let pricing = entry.pricing.as_ref().expect("pricing must map");
    assert_eq!(pricing.currency, "USD");
    assert_eq!(pricing.prompt_per_mtok.to_bits(), 2.5f64.to_bits());
    assert_eq!(pricing.completion_per_mtok.to_bits(), 10.0f64.to_bits());
    assert_eq!(
        pricing.cache_read_per_mtok.map(f64::to_bits),
        Some(0.25f64.to_bits())
    );
    assert_eq!(
        pricing.cache_write_per_mtok.map(f64::to_bits),
        Some(3.0f64.to_bits())
    );
    assert!(entry.deprecation.is_none());
}

#[test]
fn output_modalities_map_the_kind() {
    let entry = &entries()[1];
    assert_eq!(entry.kind, ModelKind::Embedding);
    assert_eq!(entry.output_modalities, ["embeddings"]);
    assert_eq!(entry.images, Some(false));
    assert_eq!(entry.tool_calling, Some(false));
    assert_eq!(entry.structured_outputs, Some(false));
    assert_eq!(entry.thinking.supported, None);
    assert_eq!(entry.max_output, None);
    let pricing = entry.pricing.as_ref().expect("pricing must map");
    assert_eq!(pricing.prompt_per_mtok.to_bits(), 0.5f64.to_bits());
    assert_eq!(pricing.completion_per_mtok.to_bits(), 0.0f64.to_bits());
    assert_eq!(pricing.cache_read_per_mtok, None);
    assert_eq!(pricing.cache_write_per_mtok, None);
}

#[test]
fn expiration_date_maps_to_deprecation() {
    let entry = &entries()[2];
    assert_eq!(entry.video_input, Some(true));
    assert_eq!(entry.audio_input, Some(true));
    assert_eq!(entry.tool_calling, Some(true));
    assert_eq!(entry.structured_outputs, Some(false));
    let deprecation = entry
        .deprecation
        .as_ref()
        .expect("expiration_date must map");
    assert_eq!(deprecation.status, "expires");
    assert_eq!(
        deprecation.date,
        Date::from_calendar_date(2026, Month::December, 31).ok()
    );
    assert_eq!(deprecation.replacement, None);
}

#[test]
fn absent_fields_stay_unknown() {
    let page: ListResponse<WireModel> = serde_json::from_str(
        r#"{
          "data": [
            {
              "id": "acme/legacy-model",
              "name": null, "created": null, "context_length": null,
              "architecture": null, "pricing": null,
              "top_provider": null, "expiration_date": null
            }
          ]
        }"#,
    )
    .expect("fixture must parse");
    let entry = normalize_model(&page.data[0]);
    assert_eq!(entry.display_name, "acme/legacy-model");
    assert_eq!(entry.description, None);
    assert_eq!(entry.kind, ModelKind::Chat);
    assert_eq!(entry.context_window, None);
    assert_eq!(entry.max_output, None);
    assert_eq!(entry.released_at, None);
    assert_eq!(entry.images, None);
    assert_eq!(entry.pdf_input, None);
    assert_eq!(entry.video_input, None);
    assert_eq!(entry.audio_input, None);
    assert_eq!(entry.tool_calling, None);
    assert_eq!(entry.structured_outputs, None);
    assert_eq!(entry.thinking.supported, None);
    assert!(entry.pricing.is_none());
    assert!(entry.deprecation.is_none());
}

#[test]
fn unparseable_price_drops_the_pricing_object() {
    let model: WireModel = serde_json::from_str(
        r#"{
          "id": "acme/weird-model",
          "pricing": { "prompt": "contact-sales", "completion": "0.000001" }
        }"#,
    )
    .expect("fixture must parse");
    let entry = normalize_model(&model);
    assert!(entry.pricing.is_none());
}

#[test]
fn unparseable_expiration_date_keeps_status_without_a_date() {
    assert_eq!(
        parse_expiration_date("2027-06-30"),
        Date::from_calendar_date(2027, Month::June, 30).ok()
    );
    assert_eq!(parse_expiration_date("eventually"), None);
}

#[test]
fn descriptor_publishes_the_chat_base_and_stays_keyless() {
    assert_eq!(
        PROVIDER.openai_base_url,
        Some("https://openrouter.ai/api/v1")
    );
    assert!(PROVIDER.env_vars.is_empty());
}

#[tokio::test]
async fn fetch_sends_no_credential() {
    use std::io::{Read as _, Write as _};

    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind fixture server");
    let addr = listener.local_addr().expect("fixture server addr");
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept fixture client");
        let _ = stream.set_read_timeout(Some(std::time::Duration::from_millis(200)));
        let mut request = Vec::new();
        let mut buf = [0_u8; 4096];
        loop {
            match stream.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => request.extend_from_slice(&buf[..n]),
            }
        }
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{LIST}",
            LIST.len()
        );
        stream
            .write_all(response.as_bytes())
            .expect("write fixture response");
        request
    });
    let client = reqwest::Client::new();
    let entries = fetch(&client, &format!("http://{addr}"), None)
        .await
        .expect("a keyless fetch with no credential must succeed");
    let request = String::from_utf8(server.join().expect("fixture server must finish"))
        .expect("the request is ASCII");
    assert!(!request.to_lowercase().contains("authorization"));
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0].id, "openai/gpt-5.2");
}
