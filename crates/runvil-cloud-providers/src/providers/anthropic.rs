//! Anthropic provider: the public descriptor plus the private variance of
//! `GET /v1/models` - `x-api-key` and required `anthropic-version`
//! headers, cursor pagination on `after_id`, and normalization of the
//! verified 2026-09-14 response shape (`id`, `display_name`, `created_at`,
//! `max_input_tokens`, `max_tokens`, `capabilities`) into `ModelEntry`.
//!
//! Docs: <https://docs.anthropic.com/en/api/models-list>

use crate::providers::openai_shape::base_entry;
use crate::sheet_types::{EnvRole, ModelEntry, ModelKind, Thinking, Tier};
use crate::taxonomy::{SnapshotStyle, collapse_variants, strip_snapshot};
use serde::Deserialize;
use time::format_description::well_known::Rfc3339;
use time::{Date, OffsetDateTime};

use crate::{EnvVarSpec, FetchError, Provider};

/// Environment variable the API key arrives under; matches the GitHub
/// secret name.
const KEY_ENV: &str = "ANTHROPIC_API_KEY";

/// The Anthropic provider descriptor.
pub const PROVIDER: Provider = Provider {
    name: "anthropic",
    display_name: "Anthropic",
    tier: Tier::Prime,
    key_env: Some(KEY_ENV),
    base_url: "https://api.anthropic.com",
    openai_base_url: Some("https://api.anthropic.com/v1"),
    env_vars: &[EnvVarSpec {
        name: KEY_ENV,
        role: EnvRole::Key,
        default: None,
    }],
};

/// The API version the endpoint requires on every request.
const ANTHROPIC_VERSION: &str = "2023-06-01";

/// Page size for the list request: the endpoint maximum, so the full
/// catalog arrives in one page today and pagination only engages as the
/// lineup grows.
const PAGE_LIMIT: u32 = 1000;

/// Fetches and normalizes Anthropic's model list, following the cursor until
/// the final page.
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
    let mut entries = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let mut request = client
            .get(format!("{base_url}/v1/models"))
            .header("x-api-key", key)
            .header("anthropic-version", ANTHROPIC_VERSION)
            .query(&[("limit", PAGE_LIMIT)]);
        if let Some(after) = &cursor {
            request = request.query(&[("after_id", after)]);
        }
        let page: Page = request.send().await?.error_for_status()?.json().await?;
        entries.extend(page.data.iter().map(normalize_model));
        let Some(next) = next_cursor(&page) else {
            break;
        };
        cursor = Some(next);
    }
    apply_taxonomy(&mut entries);
    Ok(entries)
}

/// One page of the list response.
#[derive(Debug, Deserialize)]
struct Page {
    data: Vec<WireModel>,
    #[serde(default)]
    has_more: bool,
    last_id: Option<String>,
}

/// One model as the wire reports it.
#[derive(Debug, Deserialize)]
struct WireModel {
    id: String,
    display_name: String,
    created_at: String,
    max_input_tokens: Option<u32>,
    max_tokens: Option<u32>,
    capabilities: Option<WireCapabilities>,
}

/// The `capabilities` object; every member is optional in the wire schema.
#[derive(Debug, Deserialize)]
struct WireCapabilities {
    batch: Option<Support>,
    citations: Option<Support>,
    code_execution: Option<Support>,
    image_input: Option<Support>,
    pdf_input: Option<Support>,
    structured_outputs: Option<Support>,
    thinking: Option<WireThinking>,
    effort: Option<WireEffort>,
}

/// The `{ "supported": bool }` leaf every capability reports.
#[derive(Debug, Deserialize)]
struct Support {
    supported: bool,
}

/// The thinking capability and its per-type support flags.
#[derive(Debug, Deserialize)]
struct WireThinking {
    supported: bool,
    types: Option<WireThinkingTypes>,
}

/// Support for each thinking type configuration.
#[derive(Debug, Deserialize)]
struct WireThinkingTypes {
    adaptive: Option<Support>,
    enabled: Option<Support>,
}

/// The effort capability: one support flag per level name.
#[derive(Debug, Deserialize)]
struct WireEffort {
    low: Option<Support>,
    medium: Option<Support>,
    high: Option<Support>,
    xhigh: Option<Support>,
    max: Option<Support>,
}

/// The cursor for the next page: `last_id` while the endpoint reports
/// more results. A missing `last_id` stops traversal even when `has_more`
/// is true, so a malformed page can never loop the fetch forever.
fn next_cursor(page: &Page) -> Option<String> {
    if page.has_more {
        page.last_id.clone()
    } else {
        None
    }
}

/// The reported support value of an optional capability leaf, preserving
/// `None` when the provider omitted the leaf.
fn support_flag(capability: Option<&Support>) -> Option<bool> {
    capability.map(|c| c.supported)
}

/// The provider's own supported effort level names in canonical knob
/// order; unsupported and absent levels drop out, and no cross-provider
/// ordinal scale is invented.
fn effort_levels(effort: Option<&WireEffort>) -> Vec<String> {
    let Some(effort) = effort else {
        return Vec::new();
    };
    [
        ("low", &effort.low),
        ("medium", &effort.medium),
        ("high", &effort.high),
        ("xhigh", &effort.xhigh),
        ("max", &effort.max),
    ]
    .into_iter()
    .filter(|(_, support)| support.as_ref().is_some_and(|c| c.supported))
    .map(|(name, _)| name.to_owned())
    .collect()
}

/// Normalizes one wire model into a sheet entry.
fn normalize_model(model: &WireModel) -> ModelEntry {
    let caps = model.capabilities.as_ref();
    let capability = |pick: fn(&WireCapabilities) -> &Option<Support>| {
        support_flag(caps.map(pick).and_then(Option::as_ref))
    };
    let thinking = caps.and_then(|c| c.thinking.as_ref());
    let thinking_type = |pick: fn(&WireThinkingTypes) -> &Option<Support>| {
        support_flag(
            thinking
                .and_then(|t| t.types.as_ref())
                .map(pick)
                .and_then(Option::as_ref),
        )
    };
    let mut entry = base_entry(&model.id, None);
    entry.display_name.clone_from(&model.display_name);
    entry.kind = ModelKind::Chat;
    entry.released_at = parse_release_date(&model.created_at);
    entry.context_window = model.max_input_tokens;
    entry.max_output = model.max_tokens;
    entry.input.image = capability(|c| &c.image_input);
    entry.input.pdf = capability(|c| &c.pdf_input);
    entry.batch = capability(|c| &c.batch);
    entry.citations = capability(|c| &c.citations);
    entry.code_execution = capability(|c| &c.code_execution);
    entry.structured_outputs = capability(|c| &c.structured_outputs);
    // Curated: tool use is core to every Anthropic chat model; the
    // list endpoint does not report it.
    entry.tool_calling = Some(true);
    entry.thinking = Thinking {
        supported: thinking.map(|t| t.supported),
        enabled: thinking_type(|t| &t.enabled),
        adaptive: thinking_type(|t| &t.adaptive),
    };
    entry.effort_levels = effort_levels(caps.and_then(|c| c.effort.as_ref()));
    entry
}

/// Parses the release date. The endpoint substitutes the epoch when the
/// release date is unknown; that sentinel normalizes to `None`, as does
/// an unparseable value.
fn parse_release_date(created_at: &str) -> Option<Date> {
    let date = OffsetDateTime::parse(created_at, &Rfc3339).ok()?.date();
    (date != OffsetDateTime::UNIX_EPOCH.date()).then_some(date)
}

/// The entry's family: the model line - `opus`, `sonnet`, `haiku`,
/// `fable` - taken as the segment after the `claude-` prefix. An id
/// without the prefix contributes its own first segment.
fn family_of(id: &str) -> String {
    let rest = id.strip_prefix("claude-").unwrap_or(id);
    rest.split('-').next().unwrap_or(rest).to_owned()
}

/// Sets every entry's family, then collapses `-YYYYMMDD` snapshots onto
/// their canonical entries.
pub(crate) fn apply_taxonomy(entries: &mut [ModelEntry]) {
    for entry in entries.iter_mut() {
        entry.family = family_of(&entry.id);
    }
    collapse_variants(entries, |id| strip_snapshot(id, SnapshotStyle::CompactDate));
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use time::Month;

    use super::*;

    /// First page of the recorded 2026-09-14 live payload shape: a fully
    /// capable model, with `has_more` set so pagination continues.
    const PAGE_1: &str = r#"{
  "data": [
    {
      "type": "model",
      "id": "claude-opus-5",
      "display_name": "Claude Opus 5",
      "created_at": "2026-07-24T00:00:00Z",
      "max_input_tokens": 1000000,
      "max_tokens": 128000,
      "capabilities": {
        "batch": { "supported": true },
        "citations": { "supported": true },
        "code_execution": { "supported": true },
        "context_management": {
          "clear_thinking_20251015": { "supported": true },
          "clear_tool_uses_20250919": { "supported": true },
          "compact_20260112": { "supported": true },
          "supported": true
        },
        "effort": {
          "low": { "supported": true },
          "medium": { "supported": true },
          "high": { "supported": true },
          "xhigh": { "supported": true },
          "max": { "supported": true },
          "supported": true
        },
        "image_input": { "supported": true },
        "pdf_input": { "supported": true },
        "structured_outputs": { "supported": true },
        "thinking": {
          "supported": true,
          "types": {
            "adaptive": { "supported": true },
            "enabled": { "supported": true }
          }
        }
      }
    }
  ],
  "first_id": "claude-opus-5",
  "has_more": true,
  "last_id": "claude-opus-5"
}"#;

    /// Second and final page: a leaner model exercising partial support
    /// flags, an absent `xhigh`/`max` effort level, and the epoch
    /// release-date sentinel.
    const PAGE_2: &str = r#"{
  "data": [
    {
      "type": "model",
      "id": "claude-haiku-4-5",
      "display_name": "Claude Haiku 4.5",
      "created_at": "1970-01-01T00:00:00Z",
      "max_input_tokens": 200000,
      "max_tokens": 64000,
      "capabilities": {
        "batch": { "supported": true },
        "citations": { "supported": false },
        "code_execution": { "supported": false },
        "effort": {
          "low": { "supported": true },
          "medium": { "supported": false },
          "high": { "supported": true },
          "supported": true
        },
        "image_input": { "supported": false },
        "pdf_input": { "supported": true },
        "structured_outputs": { "supported": true },
        "thinking": {
          "supported": true,
          "types": {
            "adaptive": { "supported": true },
            "enabled": { "supported": false }
          }
        }
      }
    }
  ],
  "first_id": "claude-haiku-4-5",
  "has_more": false,
  "last_id": "claude-haiku-4-5"
}"#;

    fn page(json: &str) -> Page {
        serde_json::from_str(json).expect("fixture must parse as a page")
    }

    fn only_model(json: &str) -> ModelEntry {
        let page = page(json);
        assert_eq!(page.data.len(), 1, "fixture holds exactly one model");
        normalize_model(&page.data[0])
    }

    #[test]
    fn normalizes_full_capability_entry() {
        let entry = only_model(PAGE_1);
        assert_eq!(entry.id, "claude-opus-5");
        assert_eq!(entry.display_name, "Claude Opus 5");
        assert_eq!(entry.kind, ModelKind::Chat);
        assert_eq!(
            entry.released_at,
            Date::from_calendar_date(2026, Month::July, 24).ok(),
            "created_at maps to released_at"
        );
        assert_eq!(entry.context_window, Some(1_000_000));
        assert_eq!(entry.max_output, Some(128_000));
        assert_eq!(entry.input.image, Some(true));
        assert_eq!(entry.input.pdf, Some(true));
        assert_eq!(entry.input.video, None);
        assert_eq!(entry.input.audio, None);
        assert_eq!(entry.batch, Some(true));
        assert_eq!(entry.citations, Some(true));
        assert_eq!(entry.code_execution, Some(true));
        assert_eq!(entry.structured_outputs, Some(true));
        assert_eq!(
            entry.tool_calling,
            Some(true),
            "tool use is core to every Anthropic chat model"
        );
        assert_eq!(entry.thinking.supported, Some(true));
        assert_eq!(entry.thinking.enabled, Some(true));
        assert_eq!(entry.thinking.adaptive, Some(true));
        assert_eq!(
            entry.effort_levels,
            ["low", "medium", "high", "xhigh", "max"]
        );
        assert_eq!(entry.default_effort, None);
        assert!(entry.pricing.is_none());
        assert!(entry.deprecation.is_none());
    }

    #[test]
    fn partial_capabilities_map_conservatively() {
        let entry = only_model(PAGE_2);
        assert_eq!(
            entry.input.image,
            Some(false),
            "image_input.supported false maps to Some(false)"
        );
        assert_eq!(entry.input.pdf, Some(true));
        assert_eq!(entry.citations, Some(false));
        assert_eq!(entry.code_execution, Some(false));
        assert_eq!(entry.thinking.supported, Some(true));
        assert_eq!(entry.thinking.enabled, Some(false));
        assert_eq!(entry.thinking.adaptive, Some(true));
        assert_eq!(
            entry.effort_levels,
            ["low", "high"],
            "unsupported and absent levels drop out, canonical order holds"
        );
        assert_eq!(
            entry.released_at, None,
            "the epoch sentinel means the release date is unknown"
        );
        assert_eq!(entry.context_window, Some(200_000));
        assert_eq!(entry.max_output, Some(64_000));
    }

    #[test]
    fn null_capabilities_yield_unknown_fields() {
        let entry = only_model(
            r#"{
              "data": [
                {
                  "type": "model",
                  "id": "claude-legacy",
                  "display_name": "Claude Legacy",
                  "created_at": "2024-03-04T00:00:00Z",
                  "max_input_tokens": null,
                  "max_tokens": null,
                  "capabilities": null
                }
              ],
              "first_id": "claude-legacy",
              "has_more": false,
              "last_id": "claude-legacy"
            }"#,
        );
        assert_eq!(entry.context_window, None);
        assert_eq!(entry.max_output, None);
        assert_eq!(entry.batch, None);
        assert_eq!(entry.input.image, None);
        assert_eq!(entry.thinking.supported, None);
        assert_eq!(entry.thinking.enabled, None);
        assert_eq!(entry.thinking.adaptive, None);
        assert!(entry.effort_levels.is_empty());
        assert_eq!(
            entry.tool_calling,
            Some(true),
            "curated: Anthropic chat models take tools even when the endpoint is silent"
        );
    }

    #[test]
    fn pagination_follows_last_id_while_has_more() {
        let first = page(PAGE_1);
        let cursor = next_cursor(&first).expect("has_more page must yield a cursor");
        assert_eq!(cursor, "claude-opus-5", "the cursor is the page's last_id");
        let second = page(PAGE_2);
        assert_eq!(next_cursor(&second), None, "the final page ends traversal");
    }

    #[test]
    fn pagination_stops_when_last_id_is_absent() {
        let page = page(
            r#"{
              "data": [],
              "first_id": null,
              "has_more": true,
              "last_id": null
            }"#,
        );
        assert_eq!(
            next_cursor(&page),
            None,
            "has_more without a cursor must not loop forever"
        );
    }

    /// Trimmed 2026-09-14 sheet excerpt: the real Anthropic ids.
    const FIXTURE: &str = include_str!("../../tests/fixtures/2026-09-14-anthropic.json");

    fn classified() -> BTreeMap<String, ModelEntry> {
        let mut entries = crate::taxonomy::fixture::entries(FIXTURE);
        apply_taxonomy(&mut entries);
        entries
            .into_iter()
            .map(|entry| (entry.id.clone(), entry))
            .collect()
    }

    #[test]
    fn fixture_ids_classify_into_line_families() {
        let by_id = classified();
        let table: &[(&str, &str)] = &[
            ("claude-fable-5-1", "fable"),
            ("claude-opus-5", "opus"),
            ("claude-sonnet-5", "sonnet"),
            ("claude-fable-5", "fable"),
            ("claude-opus-4-8", "opus"),
            ("claude-opus-4-7", "opus"),
            ("claude-sonnet-4-6", "sonnet"),
            ("claude-opus-4-6", "opus"),
            ("claude-opus-4-5-20251101", "opus"),
            ("claude-haiku-4-5-20251001", "haiku"),
            ("claude-sonnet-4-5-20250929", "sonnet"),
        ];
        for &(id, family) in table {
            assert_eq!(by_id[id].family, family, "{id}");
        }
    }

    #[test]
    fn dated_snapshots_without_a_canonical_stay_canonical() {
        let by_id = classified();
        for entry in by_id.values() {
            assert!(
                entry.variant_of.is_none(),
                "{} must stay canonical: its base id is not in the list",
                entry.id
            );
            assert!(entry.variant.is_none());
        }
    }

    #[test]
    fn a_dated_snapshot_collapses_onto_its_canonical_when_present() {
        let mut entries = vec![
            crate::taxonomy::fixture::entry("claude-opus-4-5"),
            crate::taxonomy::fixture::entry("claude-opus-4-5-20251101"),
        ];
        apply_taxonomy(&mut entries);
        let variant = &entries[1];
        assert_eq!(variant.variant_of.as_deref(), Some("claude-opus-4-5"));
        assert_eq!(variant.variant.as_deref(), Some("20251101"));
        assert_eq!(
            variant.family, "opus",
            "the variant inherits the canonical's family"
        );
    }
}
