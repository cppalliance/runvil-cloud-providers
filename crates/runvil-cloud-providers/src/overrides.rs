//! Checked-in model metadata overrides with provenance.
//!
//! Per-provider JSON files under `overrides/<provider>.json` record verified
//! historical or documentation-sourced facts that sparse provider `/models`
//! endpoints omit. Overrides merge into matching live [`ModelEntry`] records
//! during sheet assembly; provenance metadata is validated in CI and stripped
//! from the published sheet.

use std::collections::BTreeMap;

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Serialize};
use time::Date;

pub use crate::sheet_types::ModelControlsOverride;
use crate::sheet_types::{
    Deprecation, DialectOverride, ModelControls, ModelEntry, ModelKind, Pricing, ThinkingSupport,
};

/// Schema for a required `YYYY-MM-DD` calendar date.
fn date_schema(_: &mut SchemaGenerator) -> Schema {
    schemars::json_schema!({ "type": "string", "format": "date" })
}

/// How an override entry was produced before human review and merge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, JsonSchema, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum OverrideSource {
    /// Curated directly by a maintainer.
    Manual,
    /// Drafted from vendor docs or web research (for example via the Runvil
    /// research prompt) and merged after human review.
    Researched,
}

/// Review and source metadata required on every override entry.
#[derive(Debug, Clone, PartialEq, Eq, JsonSchema, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Provenance {
    /// How this override was authored.
    pub source: OverrideSource,
    /// Calendar date (`YYYY-MM-DD`) when the facts were last verified.
    #[schemars(schema_with = "date_schema")]
    pub reviewed_at: Date,
    /// Official docs, model cards, or primary source URLs supporting the facts.
    #[serde(default)]
    pub urls: Vec<String>,
    /// Optional short maintainer note explaining caveats or nuances.
    #[serde(default)]
    pub note: Option<String>,
}

/// Partial reasoning-flag override; `None` preserves the provider API value.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, JsonSchema, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThinkingOverride {
    /// Any reasoning capability at all.
    pub supported: Option<bool>,
    /// Manual budget mode.
    pub enabled: Option<bool>,
    /// Model-chosen thinking depth.
    pub adaptive: Option<bool>,
}

impl ThinkingOverride {
    /// Returns whether every field is unset.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.supported.is_none() && self.enabled.is_none() && self.adaptive.is_none()
    }
}

/// Partial override for one exact model `id` under a provider.
///
/// Only fields present as non-null overwrite the normalized API entry;
/// omitted fields preserve whatever the provider API reported.
#[derive(Debug, Clone, PartialEq, JsonSchema, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelOverride {
    /// Required review and source provenance (validated in CI, stripped from the sheet).
    pub provenance: Provenance,
    /// Override for `ModelEntry::display_name`.
    #[serde(default)]
    pub display_name: Option<String>,
    /// Override for `ModelEntry::description`.
    #[serde(default)]
    pub description: Option<String>,
    /// Override for `ModelEntry::aliases`.
    #[serde(default)]
    pub aliases: Option<Vec<String>>,
    /// Override for `ModelEntry::languages`.
    #[serde(default)]
    pub languages: Option<Vec<String>>,
    /// Override for `ModelEntry::kind`.
    #[serde(default)]
    pub kind: Option<ModelKind>,
    /// Override for `ModelEntry::released_at`.
    #[serde(default)]
    #[schemars(schema_with = "crate::sheet_types::released_at_schema")]
    pub released_at: Option<Date>,
    /// Override for `ModelEntry::context_window`.
    #[serde(default)]
    pub context_window: Option<u32>,
    /// Override for `ModelEntry::max_output`.
    #[serde(default)]
    pub max_output: Option<u32>,
    /// Override for `ModelEntry::images`.
    #[serde(default)]
    pub images: Option<bool>,
    /// Override for `ModelEntry::pdf_input`.
    #[serde(default)]
    pub pdf_input: Option<bool>,
    /// Override for `ModelEntry::video_input`.
    #[serde(default)]
    pub video_input: Option<bool>,
    /// Override for `ModelEntry::audio_input`.
    #[serde(default)]
    pub audio_input: Option<bool>,
    /// Override for `ModelEntry::output_modalities`.
    #[serde(default)]
    pub output_modalities: Option<Vec<String>>,
    /// Override for `ModelEntry::voices`.
    #[serde(default)]
    pub voices: Option<Vec<String>>,
    /// Override for `ModelEntry::batch`.
    #[serde(default)]
    pub batch: Option<bool>,
    /// Override for `ModelEntry::citations`.
    #[serde(default)]
    pub citations: Option<bool>,
    /// Override for `ModelEntry::code_execution`.
    #[serde(default)]
    pub code_execution: Option<bool>,
    /// Override for `ModelEntry::structured_outputs`.
    #[serde(default)]
    pub structured_outputs: Option<bool>,
    /// Override for `ModelEntry::tool_calling`.
    #[serde(default)]
    pub tool_calling: Option<bool>,
    /// Override for `ModelEntry::parallel_tool_calls`.
    #[serde(default)]
    pub parallel_tool_calls: Option<bool>,
    /// Override for `ModelEntry::default_temperature`.
    #[serde(default)]
    pub default_temperature: Option<f64>,
    /// Override for `ModelEntry::max_temperature`.
    #[serde(default)]
    pub max_temperature: Option<f64>,
    /// Partial override for `ModelEntry::thinking`.
    #[serde(default)]
    pub thinking: Option<ThinkingOverride>,
    /// Override for `ModelEntry::thinking_mode`.
    #[serde(default)]
    pub thinking_mode: Option<ThinkingSupport>,
    /// Override for `ModelEntry::effort_levels`.
    #[serde(default)]
    pub effort_levels: Option<Vec<String>>,
    /// Override for `ModelEntry::default_effort`.
    #[serde(default)]
    pub default_effort: Option<String>,
    /// Partial override for `ModelEntry::controls`.
    #[serde(default)]
    pub controls: Option<ModelControlsOverride>,
    /// Per-dialect overrides merged into `ModelEntry::dialects`.
    #[serde(default)]
    pub dialects: Option<BTreeMap<String, DialectOverride>>,
    /// Override for `ModelEntry::pricing`.
    #[serde(default)]
    pub pricing: Option<Pricing>,
    /// Override for `ModelEntry::deprecation`.
    #[serde(default)]
    pub deprecation: Option<Deprecation>,
}

impl ModelOverride {
    /// Returns whether this override sets at least one metadata field beyond provenance.
    #[must_use]
    pub fn has_metadata(&self) -> bool {
        self.display_name.is_some()
            || self.description.is_some()
            || self.aliases.is_some()
            || self.languages.is_some()
            || self.kind.is_some()
            || self.released_at.is_some()
            || self.context_window.is_some()
            || self.max_output.is_some()
            || self.images.is_some()
            || self.pdf_input.is_some()
            || self.video_input.is_some()
            || self.audio_input.is_some()
            || self.output_modalities.is_some()
            || self.voices.is_some()
            || self.batch.is_some()
            || self.citations.is_some()
            || self.code_execution.is_some()
            || self.structured_outputs.is_some()
            || self.tool_calling.is_some()
            || self.parallel_tool_calls.is_some()
            || self.default_temperature.is_some()
            || self.max_temperature.is_some()
            || self.thinking.as_ref().is_some_and(|t| !t.is_empty())
            || self.thinking_mode.is_some()
            || self.effort_levels.is_some()
            || self.default_effort.is_some()
            || self.controls.as_ref().is_some_and(|c| !c.is_empty())
            || self
                .dialects
                .as_ref()
                .is_some_and(|d| d.values().any(|delta| !delta.is_empty()))
            || self.pricing.is_some()
            || self.deprecation.is_some()
    }

    /// Patches `entry` in place with every non-`None` field on `self`.
    pub fn apply_to(&self, entry: &mut ModelEntry) {
        if let Some(v) = &self.display_name {
            entry.display_name.clone_from(v);
        }
        if let Some(v) = &self.description {
            entry.description = Some(v.clone());
        }
        if let Some(v) = &self.aliases {
            entry.aliases.clone_from(v);
        }
        if let Some(v) = &self.languages {
            entry.languages.clone_from(v);
        }
        if let Some(v) = self.kind {
            entry.kind = v;
        }
        if let Some(v) = self.released_at {
            entry.released_at = Some(v);
        }
        if let Some(v) = self.context_window {
            entry.context_window = Some(v);
        }
        if let Some(v) = self.max_output {
            entry.max_output = Some(v);
        }
        if let Some(v) = self.images {
            entry.images = Some(v);
        }
        if let Some(v) = self.pdf_input {
            entry.pdf_input = Some(v);
        }
        if let Some(v) = self.video_input {
            entry.video_input = Some(v);
        }
        if let Some(v) = self.audio_input {
            entry.audio_input = Some(v);
        }
        if let Some(v) = &self.output_modalities {
            entry.output_modalities.clone_from(v);
        }
        if let Some(v) = &self.voices {
            entry.voices.clone_from(v);
        }
        if let Some(v) = self.batch {
            entry.batch = Some(v);
        }
        if let Some(v) = self.citations {
            entry.citations = Some(v);
        }
        if let Some(v) = self.code_execution {
            entry.code_execution = Some(v);
        }
        if let Some(v) = self.structured_outputs {
            entry.structured_outputs = Some(v);
        }
        if let Some(v) = self.tool_calling {
            entry.tool_calling = Some(v);
        }
        if let Some(v) = self.parallel_tool_calls {
            entry.parallel_tool_calls = Some(v);
        }
        if let Some(v) = self.default_temperature {
            entry.default_temperature = Some(v);
        }
        if let Some(v) = self.max_temperature {
            entry.max_temperature = Some(v);
        }
        self.apply_reasoning_and_controls(entry);
    }

    /// Patches reasoning, runtime controls, dialects, pricing, and deprecation.
    fn apply_reasoning_and_controls(&self, entry: &mut ModelEntry) {
        if let Some(t) = &self.thinking {
            if let Some(v) = t.supported {
                entry.thinking.supported = Some(v);
            }
            if let Some(v) = t.enabled {
                entry.thinking.enabled = Some(v);
            }
            if let Some(v) = t.adaptive {
                entry.thinking.adaptive = Some(v);
            }
        }
        if let Some(v) = self.thinking_mode {
            entry.thinking_mode = Some(v);
        }
        if let Some(v) = &self.effort_levels {
            entry.effort_levels.clone_from(v);
        }
        if let Some(v) = &self.default_effort {
            entry.default_effort = Some(v.clone());
        }
        if let Some(c) = &self.controls
            && !c.is_empty()
        {
            let target = entry.controls.get_or_insert_with(ModelControls::default);
            c.apply_to(target);
        }
        if let Some(dialects) = &self.dialects {
            for (dialect, delta) in dialects {
                entry.dialects.insert(dialect.clone(), delta.clone());
            }
        }
        if let Some(v) = &self.pricing {
            entry.pricing = Some(v.clone());
        }
        if let Some(v) = &self.deprecation {
            entry.deprecation = Some(v.clone());
        }
    }
}

/// One provider's override file: exact model `id` -> [`ModelOverride`].
#[derive(Debug, Clone, Default, PartialEq, JsonSchema, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ProviderOverrides(pub BTreeMap<String, ModelOverride>);

/// Every provider slug with a checked-in override file compiled into the crate.
pub const BUNDLED_PROVIDERS: &[&str] = &[
    "anthropic",
    "cohere",
    "deepseek",
    "gemini",
    "groq",
    "minimax",
    "mistral",
    "moonshot",
    "openai",
    "openrouter",
    "qwen",
    "stepfun",
    "xai",
];

/// Returns the raw compiled-in JSON text for `provider`'s override file, if present.
#[must_use]
pub fn bundled_json(provider: &str) -> Option<&'static str> {
    match provider {
        "anthropic" => Some(include_str!("../../../overrides/anthropic.json")),
        "cohere" => Some(include_str!("../../../overrides/cohere.json")),
        "deepseek" => Some(include_str!("../../../overrides/deepseek.json")),
        "gemini" => Some(include_str!("../../../overrides/gemini.json")),
        "groq" => Some(include_str!("../../../overrides/groq.json")),
        "minimax" => Some(include_str!("../../../overrides/minimax.json")),
        "mistral" => Some(include_str!("../../../overrides/mistral.json")),
        "moonshot" => Some(include_str!("../../../overrides/moonshot.json")),
        "openai" => Some(include_str!("../../../overrides/openai.json")),
        "openrouter" => Some(include_str!("../../../overrides/openrouter.json")),
        "qwen" => Some(include_str!("../../../overrides/qwen.json")),
        "stepfun" => Some(include_str!("../../../overrides/stepfun.json")),
        "xai" => Some(include_str!("../../../overrides/xai.json")),
        _ => None,
    }
}

/// Parses and returns the compiled-in overrides for `provider`, when present.
///
/// # Panics
///
/// Panics if a compiled-in override file fails to parse (prevented by CI tests).
#[must_use]
pub fn for_provider(provider: &str) -> Option<ProviderOverrides> {
    bundled_json(provider).map(|json| {
        serde_json::from_str(json).unwrap_or_else(|err| {
            panic!("compiled-in override file for `{provider}` must parse: {err}")
        })
    })
}

/// Applies all checked-in overrides for `provider` to matching live `models`.
///
/// Entries in the override file whose `id` is absent from `models` stay
/// dormant so retired historical models do not pollute live slices.
pub fn apply(provider: &str, models: &mut [ModelEntry]) {
    let Some(overrides) = for_provider(provider) else {
        return;
    };
    apply_map(&overrides, models);
}

/// Applies `overrides` to matching entries in `models`.
pub fn apply_map(overrides: &ProviderOverrides, models: &mut [ModelEntry]) {
    for entry in models.iter_mut() {
        if let Some(patch) = overrides.0.get(&entry.id) {
            patch.apply_to(entry);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::sheet_types::{
        ContextWindowLayout, ModelControlSupport, ModelEntry, ThinkingSupport,
    };

    use super::*;

    fn sparse_entry(id: &str) -> ModelEntry {
        crate::taxonomy::fixture::entry(id)
    }

    #[test]
    fn partial_override_fills_missing_fields_without_clobbering_api_facts() {
        let mut entry = sparse_entry("gemini-2.5-pro");
        entry.display_name = "Gemini 2.5 Pro".to_owned();
        entry.batch = Some(true);
        entry.images = None;

        let overrides: ProviderOverrides = serde_json::from_str(
            r#"{
              "gemini-2.5-pro": {
                "provenance": {
                  "source": "manual",
                  "reviewed_at": "2026-12-24",
                  "urls": ["https://ai.google.dev/gemini-api/docs/thinking"]
                },
                "images": true,
                "thinking": { "adaptive": true },
                "thinking_mode": "always",
                "controls": {
                  "context_kind": "independent",
                  "budget_range": [128, 32768],
                  "temperature": "supported",
                  "tools": "supported"
                }
              }
            }"#,
        )
        .expect("override fixture must parse");

        apply_map(&overrides, std::slice::from_mut(&mut entry));

        assert_eq!(entry.display_name, "Gemini 2.5 Pro");
        assert_eq!(entry.batch, Some(true));
        assert_eq!(entry.images, Some(true));
        assert_eq!(entry.pdf_input, None);
        assert_eq!(entry.thinking.supported, None);
        assert_eq!(entry.thinking.adaptive, Some(true));
        assert_eq!(entry.thinking_mode, Some(ThinkingSupport::Always));
        let controls = entry.controls.as_ref().expect("controls populated");
        assert_eq!(controls.context_kind, ContextWindowLayout::Independent);
        assert_eq!(controls.budget_range, Some([128, 32_768]));
        assert_eq!(controls.temperature, ModelControlSupport::Supported);
        assert_eq!(controls.tools, ModelControlSupport::Supported);
    }

    #[test]
    fn openai_dialect_override_keeps_chat_and_responses_distinct() {
        let mut entries = vec![sparse_entry("gpt-5.4"), sparse_entry("gpt-unlisted")];
        apply("openai", &mut entries);

        assert_eq!(entries.len(), 2);
        let gpt = &entries[0];
        assert_eq!(gpt.context_window, Some(1_050_000));
        assert_eq!(gpt.max_output, Some(128_000));
        assert_eq!(gpt.thinking_mode, Some(ThinkingSupport::Switchable));
        assert_eq!(
            gpt.controls.as_ref().map(|c| c.tools),
            Some(ModelControlSupport::WithoutThinking)
        );
        let responses = gpt
            .dialects
            .get("openai-responses")
            .expect("openai-responses dialect override present");
        assert_eq!(
            responses.controls.as_ref().and_then(|c| c.tools),
            Some(ModelControlSupport::Supported)
        );
        assert_eq!(
            responses.controls.as_ref().and_then(|c| c.temperature),
            None
        );
        assert_eq!(
            serde_json::to_value(responses).expect("dialect delta serializes"),
            serde_json::json!({ "controls": { "tools": "supported" } })
        );
        assert_eq!(entries[1].context_window, None);
    }

    #[test]
    fn unknown_override_field_is_rejected() {
        let bad = r#"{
          "gpt-5.4": {
            "provenance": { "source": "manual", "reviewed_at": "2026-12-24" },
            "bogus_field": true
          }
        }"#;
        let err = serde_json::from_str::<ProviderOverrides>(bad)
            .expect_err("deny_unknown_fields must reject typos");
        assert!(err.to_string().contains("bogus_field"), "{err}");
    }

    #[test]
    fn every_bundled_override_file_parses_and_has_metadata() {
        for &provider in BUNDLED_PROVIDERS {
            let overrides = for_provider(provider).expect("bundled provider must exist");
            assert!(!overrides.0.is_empty());
            for (model_id, patch) in &overrides.0 {
                assert!(
                    patch.has_metadata(),
                    "{provider}/{model_id} override must set at least one metadata field"
                );
            }
        }
    }
}
