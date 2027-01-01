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

use crate::sheet_types::{Deprecation, ModelEntry, Pricing, Tier};
use serde::Deserialize;
use time::{Date, Month};

use crate::providers::openai_shape::{ListResponse, base_entry};
use crate::{FetchError, Provider};

#[path = "openrouter-taxonomy.rs"]
pub(crate) mod taxonomy;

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
    taxonomy::apply(&mut entries);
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

/// The modality object: the input/output modality lists. `modality`,
/// `instruct_type`, and `tokenizer` duplicate the lists and are not
/// parsed.
#[derive(Debug, Deserialize)]
struct WireArchitecture {
    input_modalities: Option<Vec<String>>,
    output_modalities: Option<Vec<String>>,
}

/// The pricing object: prompt, completion, and cache prices in USD per
/// token, as strings. The image, audio, and request price variants are
/// ignored.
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
/// as a string, so the value scales by a million. An unparseable price
/// returns `None` rather than publishing a wrong number.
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
            entry.kind = taxonomy::model_kind(outputs);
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
        // The endpoint reports no completion price for models without
        // completions (embeddings); that absence is zero, not a reason
        // to drop the prompt price.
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
#[path = "openrouter-tests.rs"]
mod tests;
