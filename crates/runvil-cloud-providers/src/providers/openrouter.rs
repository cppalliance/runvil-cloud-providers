//! OpenRouter provider: the public descriptor plus the private variance
//! of `GET /api/v1/models` under `https://openrouter.ai` - no auth on
//! the listing endpoint and the richest card of any surveyed provider:
//! `description`, `context_length`, `architecture` input/output
//! modalities, `pricing` (including cache read/write) in USD per token,
//! `top_provider.max_completion_tokens`, `supported_parameters`,
//! `default_parameters`, `supported_voices`, and `expiration_date`.
//! Tier: aggregator.
//!
//! Docs: <https://openrouter.ai/docs/api/api-reference/models/list-all-models-and-their-properties>

use crate::providers::openai_shape::{ListResponse, base_entry};
use crate::sheet_types::{Deprecation, ModelEntry, ModelKind, Pricing, Tier};
use crate::taxonomy::{collapse_variants, sku_suffix, vendor_prefix};
use crate::{FetchError, Provider};
use serde::Deserialize;
use time::{Date, Month};

/// The OpenRouter provider descriptor: the model-list endpoint is
/// keyless.
pub const PROVIDER: Provider = Provider {
    name: "openrouter",
    display_name: "OpenRouter",
    tier: Tier::Aggregator,
    key_env: None,
    base_url: "https://openrouter.ai",
    openai_base_url: Some("https://openrouter.ai/api/v1"),
    env_vars: &[],
};

/// The list path under the base URL.
const MODELS_PATH: &str = "/api/v1/models";

/// Fetches and normalizes OpenRouter's model list in a single request; the
/// endpoint is keyless, so no credential is read or sent.
pub(crate) async fn fetch(
    client: &reqwest::Client,
    base_url: &str,
    _key: Option<&str>,
) -> Result<Vec<ModelEntry>, FetchError> {
    let response: ListResponse<WireModel> = client
        .get(format!("{base_url}{MODELS_PATH}"))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let mut entries: Vec<ModelEntry> = response.data.iter().map(normalize_model).collect();
    apply_taxonomy(&mut entries);
    Ok(entries)
}

/// One model as the wire reports it. `canonical_slug`,
/// `per_request_limits`, and `links` are ignored.
#[derive(Debug, Deserialize)]
struct WireModel {
    id: String,
    name: Option<String>,
    description: Option<String>,
    created: Option<i64>,
    context_length: Option<u32>,
    architecture: Option<WireArchitecture>,
    pricing: Option<WirePricing>,
    top_provider: Option<WireTopProvider>,
    supported_parameters: Option<Vec<String>>,
    default_parameters: Option<WireDefaultParameters>,
    supported_voices: Option<Vec<String>>,
    expiration_date: Option<String>,
}

/// The modality object: the input/output modality lists.
#[derive(Debug, Deserialize)]
struct WireArchitecture {
    input_modalities: Option<Vec<String>>,
    output_modalities: Option<Vec<String>>,
}

/// The pricing object: prompt, completion, and cache prices in USD per
/// token, as strings.
#[derive(Debug, Deserialize)]
struct WirePricing {
    prompt: Option<String>,
    completion: Option<String>,
    input_cache_read: Option<String>,
    input_cache_write: Option<String>,
}

/// The top-provider object: the sheet reads only `max_completion_tokens`.
#[derive(Debug, Deserialize)]
struct WireTopProvider {
    max_completion_tokens: Option<u32>,
}

/// Default sampling parameters advertised by OpenRouter.
#[derive(Debug, Deserialize)]
struct WireDefaultParameters {
    temperature: Option<f64>,
}

/// One price in USD per million tokens: the wire reports USD per token
/// as a string, so the value scales by a million.
fn price_per_mtok(per_token: &str) -> Option<f64> {
    per_token
        .parse::<f64>()
        .ok()
        .map(|price| price * 1_000_000.0)
}

/// Parses the `YYYY-MM-DD` expiration date; an unparseable value keeps
/// the status with no date.
fn parse_expiration_date(value: &str) -> Option<Date> {
    let mut parts = value.split('-');
    let (Ok(year), Ok(month), Ok(day)) = (
        parts.next().unwrap_or_default().parse::<i32>(),
        parts.next().unwrap_or_default().parse::<u8>(),
        parts.next().unwrap_or_default().parse::<u8>(),
    ) else {
        return None;
    };
    Date::from_calendar_date(year, Month::try_from(month).ok()?, day).ok()
}

/// The entry's family: the vendor segment before the slash (`openai`,
/// `anthropic`, `z-ai`, ...), and the whole id otherwise.
fn family_of(id: &str) -> String {
    vendor_prefix(id).map_or_else(|| id.to_owned(), |(vendor, _)| vendor.to_owned())
}

/// The workload, from the output modalities: the first non-text output
/// is the model's product; a text-only model is chat.
fn model_kind(output_modalities: &[String]) -> ModelKind {
    for modality in output_modalities {
        match modality.as_str() {
            "embeddings" => return ModelKind::Embedding,
            "image" => return ModelKind::Image,
            "video" => return ModelKind::Video,
            "audio" | "speech" => return ModelKind::Speech,
            "transcription" => return ModelKind::Transcription,
            "rerank" => return ModelKind::Classifier,
            _ => {}
        }
    }
    ModelKind::Chat
}

/// Sets every entry's family, then collapses `:free`/`:batch` SKU
/// suffixes onto their canonical entries.
pub(crate) fn apply_taxonomy(entries: &mut [ModelEntry]) {
    for entry in entries.iter_mut() {
        entry.family = family_of(&entry.id);
    }
    collapse_variants(entries, sku_suffix);
}

/// Normalizes one wire model into a sheet entry.
fn normalize_model(model: &WireModel) -> ModelEntry {
    let mut entry = base_entry(&model.id, model.created);
    if let Some(name) = &model.name {
        entry.display_name.clone_from(name);
    }
    entry.description = model
        .description
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned);
    if let Some(arch) = &model.architecture {
        if let Some(inputs) = arch.input_modalities.as_deref() {
            entry.images = Some(inputs.iter().any(|m| m == "image"));
            entry.pdf_input = Some(inputs.iter().any(|m| m == "file" || m == "pdf"));
            entry.video_input = Some(inputs.iter().any(|m| m == "video"));
            entry.audio_input = Some(inputs.iter().any(|m| m == "audio"));
        }
        if let Some(outputs) = arch.output_modalities.as_deref() {
            entry.kind = model_kind(outputs);
            entry.output_modalities = outputs.to_vec();
        }
    }
    entry.context_window = model.context_length;
    entry.max_output = model
        .top_provider
        .as_ref()
        .and_then(|provider| provider.max_completion_tokens);
    if let Some(params) = model.supported_parameters.as_deref() {
        entry.supported_parameters = params.to_vec();
        entry.tool_calling = Some(params.iter().any(|p| p == "tools"));
        entry.structured_outputs = Some(params.iter().any(|p| p == "structured_outputs"));
        if params
            .iter()
            .any(|p| p == "reasoning" || p == "include_reasoning")
        {
            entry.thinking.supported = Some(true);
        }
    }
    entry.default_temperature = model
        .default_parameters
        .as_ref()
        .and_then(|d| d.temperature);
    if let Some(voices) = &model.supported_voices {
        entry.voices.clone_from(voices);
    }
    if let Some(pricing) = &model.pricing {
        entry.pricing = pricing
            .prompt
            .as_deref()
            .and_then(price_per_mtok)
            .map(|prompt_per_mtok| Pricing {
                currency: "USD".to_owned(),
                prompt_per_mtok,
                completion_per_mtok: pricing
                    .completion
                    .as_deref()
                    .and_then(price_per_mtok)
                    .unwrap_or(0.0),
                cache_read_per_mtok: pricing.input_cache_read.as_deref().and_then(price_per_mtok),
                cache_write_per_mtok: pricing
                    .input_cache_write
                    .as_deref()
                    .and_then(price_per_mtok),
            });
    }
    entry.deprecation = model.expiration_date.as_ref().map(|date| Deprecation {
        status: "expires".to_owned(),
        date: parse_expiration_date(date),
        replacement: None,
    });
    entry
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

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
        let page =
            serde_json::from_str::<ListResponse<WireModel>>(LIST).expect("fixture must parse");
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

    const FIXTURE: &str = include_str!("../../tests/fixtures/2026-09-14-openrouter.json");

    fn classified() -> BTreeMap<String, ModelEntry> {
        let mut entries = crate::taxonomy::fixture::entries(FIXTURE);
        apply_taxonomy(&mut entries);
        entries
            .into_iter()
            .map(|entry| (entry.id.clone(), entry))
            .collect()
    }

    #[test]
    fn fixture_ids_classify_into_vendor_families() {
        let by_id = classified();
        let table: &[(&str, &str)] = &[
            ("openai/gpt-5.2", "openai"),
            ("openai/gpt-6-astra", "openai"),
            ("anthropic/claude-fable-5.1", "anthropic"),
            ("google/gemini-2.5-flash", "google"),
            ("deepseek/deepseek-v4-flash-0731", "deepseek"),
            ("qwen/qwen3-235b-a22b", "qwen"),
            ("x-ai/grok-4.3", "x-ai"),
            ("z-ai/glm-5.3", "z-ai"),
        ];
        for &(id, family) in table {
            assert_eq!(by_id[id].family, family, "{id}");
        }
    }

    #[test]
    fn sku_variants_collapse_onto_present_aliases() {
        let by_id = classified();
        let table: &[(&str, &str, &str)] = &[
            ("openai/gpt-6-astra:batch", "openai/gpt-6-astra", "batch"),
            (
                "anthropic/claude-fable-5.1:batch",
                "anthropic/claude-fable-5.1",
                "batch",
            ),
            (
                "google/gemini-2.5-flash:batch",
                "google/gemini-2.5-flash",
                "batch",
            ),
            (
                "deepseek/deepseek-v4-flash-0731:batch",
                "deepseek/deepseek-v4-flash-0731",
                "batch",
            ),
            ("x-ai/grok-4.3:batch", "x-ai/grok-4.3", "batch"),
        ];
        for &(id, base, suffix) in table {
            let entry = &by_id[id];
            assert_eq!(entry.variant_of.as_deref(), Some(base), "{id}");
            assert_eq!(entry.variant.as_deref(), Some(suffix), "{id}");
            assert_eq!(entry.family, by_id[base].family);
        }
    }

    #[test]
    fn every_output_modality_maps_to_its_kind() {
        let cases: &[(&[&str], ModelKind)] = &[
            (&["embeddings"], ModelKind::Embedding),
            (&["image"], ModelKind::Image),
            (&["video"], ModelKind::Video),
            (&["audio"], ModelKind::Speech),
            (&["speech"], ModelKind::Speech),
            (&["transcription"], ModelKind::Transcription),
            (&["rerank"], ModelKind::Classifier),
            (&["text"], ModelKind::Chat),
        ];
        for (modalities, kind) in cases {
            let owned: Vec<String> = modalities.iter().map(|m| (*m).to_owned()).collect();
            assert_eq!(model_kind(&owned), *kind, "{modalities:?}");
        }
    }

    #[test]
    fn a_sku_without_a_canonical_stays_canonical() {
        let by_id = classified();
        let entry = &by_id["cohere/north-mini-code:free"];
        assert!(entry.variant_of.is_none());
        assert_eq!(entry.family, "cohere");
        for entry in by_id.values() {
            assert!(!entry.family.is_empty(), "{} has an empty family", entry.id);
        }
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
}
