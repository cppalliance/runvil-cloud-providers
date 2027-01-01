//! Mistral provider: the public descriptor plus the private variance of
//! `GET /v1/models` under `https://api.mistral.ai` - Bearer auth and the
//! OpenAI list envelope around Mistral's `BaseModelCard`: a
//! `capabilities` object (`completion_chat`, `completion_fim`,
//! `function_calling`, `vision`, and more), `max_context_length`,
//! `description`, `aliases`, `default_model_temperature`, and
//! `deprecation` with `deprecation_replacement_model`. No pagination,
//! no pricing, no max-output field.
//!
//! Docs: <https://docs.mistral.ai/api/endpoint/models>

use crate::providers::openai_shape::{base_entry, fetch_list};
use crate::sheet_types::{Deprecation, EnvRole, ModelEntry, ModelKind, Tier};
use crate::taxonomy::{SnapshotStyle, collapse_variants, strip_snapshot};
use crate::{EnvVarSpec, FetchError, Provider};
use serde::Deserialize;
use time::format_description::well_known::Rfc3339;
use time::{Date, Month, OffsetDateTime};

/// Environment variable the API key arrives under; matches the GitHub
/// secret name.
const KEY_ENV: &str = "MISTRAL_API_KEY";

/// The Mistral provider descriptor.
pub const PROVIDER: Provider = Provider {
    name: "mistral",
    display_name: "Mistral AI",
    tier: Tier::Subprime,
    key_env: Some(KEY_ENV),
    base_url: "https://api.mistral.ai",
    openai_base_url: Some("https://api.mistral.ai/v1"),
    env_vars: &[EnvVarSpec {
        name: KEY_ENV,
        role: EnvRole::Key,
        default: None,
    }],
};

/// The list path under the base URL.
const MODELS_PATH: &str = "/v1/models";

/// Fetches and normalizes Mistral's model list in a single request.
pub(crate) async fn fetch(
    client: &reqwest::Client,
    base_url: &str,
    key: Option<&str>,
) -> Result<Vec<ModelEntry>, FetchError> {
    let Some(key) = key else {
        return Err(FetchError::MissingKey {
            name: PROVIDER.name.to_owned(),
            key_env: KEY_ENV,
        });
    };
    let models: Vec<WireModel> =
        fetch_list(client, &format!("{base_url}{MODELS_PATH}"), key).await?;
    let mut entries: Vec<ModelEntry> = models.iter().map(normalize_model).collect();
    apply_taxonomy(&mut entries);
    Ok(entries)
}

/// One model as the wire reports it. `owned_by` and the fine-tuning
/// card fields are ignored.
#[derive(Debug, Deserialize)]
struct WireModel {
    id: String,
    created: Option<i64>,
    name: Option<String>,
    description: Option<String>,
    capabilities: Option<WireCapabilities>,
    max_context_length: Option<u32>,
    aliases: Option<Vec<String>>,
    default_model_temperature: Option<f64>,
    deprecation: Option<String>,
    deprecation_replacement_model: Option<String>,
}

/// The capability booleans the sheet reads.
#[derive(Debug, Deserialize)]
struct WireCapabilities {
    function_calling: Option<bool>,
    vision: Option<bool>,
}

/// Normalizes one wire model into a sheet entry.
fn normalize_model(model: &WireModel) -> ModelEntry {
    let mut entry = base_entry(&model.id, model.created);
    entry.display_name = model
        .name
        .clone()
        .unwrap_or_else(|| crate::display_name::synthesize(PROVIDER.name, &model.id));
    entry.description = model
        .description
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned);
    entry.kind = kind_of(&model.id);
    entry.context_window = model.max_context_length;
    if let Some(aliases) = &model.aliases {
        entry.aliases.clone_from(aliases);
    }
    entry.default_temperature = model.default_model_temperature;
    entry.tool_calling = model.capabilities.as_ref().and_then(|c| c.function_calling);
    entry.input.image = model.capabilities.as_ref().and_then(|c| c.vision);
    entry.deprecation = model.deprecation.as_ref().map(|deprecation| Deprecation {
        status: "deprecated".to_owned(),
        date: parse_deprecation_date(deprecation),
        replacement: model.deprecation_replacement_model.clone(),
    });
    entry
}

/// Parses the deprecation timestamp: RFC 3339 first, then a bare
/// `YYYY-MM-DD` calendar date; an unparseable value keeps the status
/// with no date.
fn parse_deprecation_date(value: &str) -> Option<Date> {
    if let Ok(moment) = OffsetDateTime::parse(value, &Rfc3339) {
        return Some(moment.date());
    }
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

/// The workload, inferred from the name.
fn kind_of(id: &str) -> ModelKind {
    let segments: Vec<&str> = id.split('-').collect();
    let has = |names: &[&str]| segments.iter().any(|segment| names.contains(segment));
    if has(&["tts"]) {
        ModelKind::Speech
    } else if has(&["transcribe"]) {
        ModelKind::Transcription
    } else if has(&["embed"]) {
        ModelKind::Embedding
    } else if has(&["ocr"]) {
        ModelKind::Classifier
    } else {
        ModelKind::Chat
    }
}

/// The entry's family: the product line for a known prefix, and the
/// whole id otherwise.
fn family_of(id: &str) -> String {
    const LINES: &[(&str, &str)] = &[
        ("mistral-embed", "embed"),
        ("codestral-embed", "embed"),
        ("mistral-ocr", "ocr"),
        ("mistral-moderation", "moderation"),
        ("mistral-medium", "mistral-medium"),
        ("mistral-small", "mistral-small"),
        ("mistral-code", "mistral-code"),
        ("mistral-vibe-cli", "mistral-vibe-cli"),
        ("codestral", "codestral"),
        ("ministral", "ministral"),
        ("magistral", "magistral"),
        ("voxtral", "voxtral"),
        ("labs-leanstral", "labs-leanstral"),
    ];
    for (prefix, family) in LINES {
        if id == *prefix || id.starts_with(&format!("{prefix}-")) {
            return (*family).to_owned();
        }
    }
    id.to_owned()
}

/// Sets every entry's family, then collapses `-YYMM` snapshot suffixes
/// onto their canonical entries.
pub(crate) fn apply_taxonomy(entries: &mut [ModelEntry]) {
    for entry in entries.iter_mut() {
        entry.family = family_of(&entry.id);
    }
    collapse_variants(entries, |id| strip_snapshot(id, SnapshotStyle::YearMonth));
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::providers::openai_shape::ListResponse;

    const LIST: &str = r#"{
  "object": "list",
  "data": [
    {
      "id": "mistral-large-latest",
      "object": "model",
      "created": 1767225600,
      "owned_by": "mistralai",
      "capabilities": {
        "completion_chat": true,
        "completion_fim": false,
        "function_calling": true,
        "fine_tuning": true,
        "vision": true,
        "classification": false
      },
      "name": "Mistral Large 3",
      "description": "Flagship model.",
      "max_context_length": 262144,
      "aliases": ["mistral-large-2512"],
      "deprecation": null,
      "deprecation_replacement_model": null,
      "type": "base"
    },
    {
      "id": "codestral-latest",
      "object": "model",
      "created": 1751500800,
      "owned_by": "mistralai",
      "capabilities": {
        "completion_chat": false,
        "completion_fim": true,
        "function_calling": false,
        "fine_tuning": false,
        "vision": false,
        "classification": false
      },
      "name": "Codestral",
      "description": "Code completion model.",
      "max_context_length": 256000,
      "aliases": ["codestral-2508"],
      "deprecation": null,
      "deprecation_replacement_model": null,
      "type": "base"
    },
    {
      "id": "mistral-small-2409",
      "object": "model",
      "created": 1725321600,
      "owned_by": "mistralai",
      "capabilities": {
        "completion_chat": true,
        "completion_fim": false,
        "function_calling": true,
        "fine_tuning": false,
        "vision": false,
        "classification": false
      },
      "name": null,
      "description": "Deprecated small model.",
      "max_context_length": 131072,
      "aliases": [],
      "deprecation": "2026-03-31T00:00:00Z",
      "deprecation_replacement_model": "mistral-small-latest",
      "type": "base"
    }
  ]
}"#;

    fn entries() -> Vec<ModelEntry> {
        let page: ListResponse<WireModel> =
            serde_json::from_str(LIST).expect("fixture must parse as a list");
        page.data.iter().map(normalize_model).collect()
    }

    #[test]
    fn capabilities_map_to_entry_fields() {
        let entry = &entries()[0];
        assert_eq!(entry.id, "mistral-large-latest");
        assert_eq!(entry.display_name, "Mistral Large 3");
        assert_eq!(entry.kind, ModelKind::Chat);
        assert_eq!(
            entry.released_at,
            Date::from_calendar_date(2026, Month::January, 1).ok()
        );
        assert_eq!(entry.context_window, Some(262_144));
        assert_eq!(entry.description.as_deref(), Some("Flagship model."));
        assert_eq!(entry.aliases, ["mistral-large-2512"]);
        assert_eq!(entry.tool_calling, Some(true));
        assert_eq!(entry.input.image, Some(true));
        assert_eq!(entry.max_output, None);
        assert!(entry.pricing.is_none());
        assert!(entry.deprecation.is_none());
    }

    #[test]
    fn fim_only_capability_is_ignored() {
        let entry = &entries()[1];
        assert_eq!(entry.id, "codestral-latest");
        assert_eq!(entry.kind, ModelKind::Chat);
        assert_eq!(entry.tool_calling, Some(false));
        assert_eq!(entry.input.image, Some(false));
        assert_eq!(entry.context_window, Some(256_000));
    }

    #[test]
    fn deprecation_maps_with_date_and_replacement() {
        let entry = &entries()[2];
        assert_eq!(entry.display_name, "Mistral Small");
        let deprecation = entry.deprecation.as_ref().expect("deprecation must map");
        assert_eq!(deprecation.status, "deprecated");
        assert_eq!(
            deprecation.date,
            Date::from_calendar_date(2026, Month::March, 31).ok()
        );
        assert_eq!(
            deprecation.replacement.as_deref(),
            Some("mistral-small-latest")
        );
    }

    #[test]
    fn absent_capabilities_are_conservative() {
        let page: ListResponse<WireModel> = serde_json::from_str(
            r#"{
              "object": "list",
              "data": [
                {
                  "id": "mistral-legacy",
                  "object": "model",
                  "created": null,
                  "capabilities": null,
                  "name": null,
                  "max_context_length": null,
                  "deprecation": null,
                  "deprecation_replacement_model": null
                }
              ]
            }"#,
        )
        .expect("fixture must parse as a list");
        let entry = normalize_model(&page.data[0]);
        assert_eq!(entry.tool_calling, None);
        assert_eq!(entry.input.image, None);
        assert_eq!(entry.context_window, None);
        assert_eq!(entry.released_at, None);
        assert!(entry.deprecation.is_none());
    }

    #[test]
    fn bare_calendar_date_deprecation_parses() {
        assert_eq!(
            parse_deprecation_date("2026-12-31"),
            Date::from_calendar_date(2026, Month::December, 31).ok()
        );
        assert_eq!(parse_deprecation_date("soon"), None);
    }

    #[test]
    fn name_patterns_infer_the_kind() {
        let table: &[(&str, ModelKind)] = &[
            ("voxtral-mini-tts-latest", ModelKind::Speech),
            ("voxtral-mini-tts-2603", ModelKind::Speech),
            (
                "voxtral-mini-transcribe-realtime-2602",
                ModelKind::Transcription,
            ),
            ("mistral-embed", ModelKind::Embedding),
            ("codestral-embed-2505", ModelKind::Embedding),
            ("mistral-ocr-latest", ModelKind::Classifier),
            ("mistral-small-latest", ModelKind::Chat),
            ("codestral-latest", ModelKind::Chat),
        ];
        for &(id, kind) in table {
            assert_eq!(kind_of(id), kind, "{id}");
        }
    }

    #[test]
    fn normalization_applies_the_inferred_kind() {
        let page: ListResponse<WireModel> = serde_json::from_str(
            r#"{
              "object": "list",
              "data": [
                { "id": "voxtral-mini-tts-latest", "created": null, "name": null,
                  "capabilities": null, "max_context_length": null,
                  "deprecation": null, "deprecation_replacement_model": null }
              ]
            }"#,
        )
        .expect("fixture must parse as a list");
        let entry = normalize_model(&page.data[0]);
        assert_eq!(entry.kind, ModelKind::Speech);
    }

    #[test]
    fn descriptor_publishes_the_chat_base_and_key() {
        assert_eq!(PROVIDER.openai_base_url, Some("https://api.mistral.ai/v1"));
        assert_eq!(PROVIDER.env_vars.len(), 1);
        assert_eq!(PROVIDER.env_vars[0].name, KEY_ENV);
        assert_eq!(PROVIDER.env_vars[0].role, EnvRole::Key);
        assert_eq!(PROVIDER.env_vars[0].default, None);
    }

    const FIXTURE: &str = include_str!("../../tests/fixtures/2026-09-14-mistral.json");

    fn classified() -> BTreeMap<String, ModelEntry> {
        let mut entries = crate::taxonomy::fixture::entries(FIXTURE);
        apply_taxonomy(&mut entries);
        entries
            .into_iter()
            .map(|entry| (entry.id.clone(), entry))
            .collect()
    }

    #[test]
    fn fixture_ids_classify_into_product_line_families() {
        let by_id = classified();
        let table: &[(&str, &str)] = &[
            ("codestral-latest", "codestral"),
            ("codestral-2508", "codestral"),
            ("mistral-small-latest", "mistral-small"),
            ("mistral-small-2603", "mistral-small"),
            ("mistral-medium", "mistral-medium"),
            ("mistral-medium-3.5", "mistral-medium"),
            ("mistral-medium-3-5", "mistral-medium"),
            ("mistral-code-latest", "mistral-code"),
            ("mistral-code-fim-latest", "mistral-code"),
            ("mistral-vibe-cli-fast", "mistral-vibe-cli"),
            ("mistral-embed", "embed"),
            ("codestral-embed", "embed"),
            ("mistral-ocr-latest", "ocr"),
            ("mistral-ocr-4-1", "ocr"),
            ("mistral-moderation-2603", "moderation"),
            ("voxtral-mini-2602", "voxtral"),
            ("voxtral-small-latest", "voxtral"),
            ("magistral-small-latest", "magistral"),
            ("ministral-3b-2512", "ministral"),
            ("labs-leanstral-1-5", "labs-leanstral"),
            ("labs-leanstral-1-5-1", "labs-leanstral"),
        ];
        for &(id, family) in table {
            assert_eq!(by_id[id].family, family, "{id}");
        }
    }

    #[test]
    fn year_month_snapshots_collapse_onto_present_aliases() {
        let by_id = classified();
        let table: &[(&str, &str, &str)] = &[
            ("mistral-medium-2604", "mistral-medium", "2604"),
            ("mistral-embed-2312", "mistral-embed", "2312"),
            ("codestral-embed-2505", "codestral-embed", "2505"),
        ];
        for &(id, base, suffix) in table {
            let entry = &by_id[id];
            assert_eq!(entry.variant_of.as_deref(), Some(base), "{id}");
            assert_eq!(entry.variant.as_deref(), Some(suffix), "{id}");
            assert_eq!(entry.family, by_id[base].family);
        }
    }

    #[test]
    fn year_month_snapshots_without_a_canonical_stay_canonical() {
        let by_id = classified();
        for id in ["codestral-2508", "ministral-3b-2512", "voxtral-mini-2602"] {
            assert!(by_id[id].variant_of.is_none(), "{id}");
        }
        for entry in by_id.values() {
            assert!(!entry.family.is_empty(), "{} has an empty family", entry.id);
        }
    }
}
