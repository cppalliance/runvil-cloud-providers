//! Gap report for a built sheet: lists models whose key metadata fields
//! are still unknown (`null`) so humans or the Runvil research prompt can
//! target enrichment without manually scanning the full sheet.

use serde::Serialize;

use crate::sheet_types::{ModelEntry, ModelKind, Sheet};

/// One model in a sheet that is missing one or more key metadata fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModelGap {
    /// Provider registry slug, e.g. `"openai"`.
    pub provider: String,
    /// Upstream model slug, e.g. `"gpt-5.4"`.
    pub id: String,
    /// Workload kind of the model.
    pub kind: ModelKind,
    /// Sorted list of key field names still missing or `null` on this entry.
    pub missing: Vec<&'static str>,
}

/// Scans `sheet` and returns every model missing at least one key metadata field.
///
/// For chat models, checks `context_window`, `max_output`, `images`,
/// `tool_calling`, `thinking_mode`, and `controls`. For non-chat workloads
/// (embeddings, speech, transcription, image, video, classifier), checks
/// only `description` and `pricing` so non-chat models are not flagged for
/// chat-only fields.
#[must_use]
pub fn find_gaps(sheet: &Sheet) -> Vec<ModelGap> {
    let mut gaps = Vec::new();
    for (provider, slice) in &sheet.providers {
        for model in &slice.models {
            let missing = missing_fields(model);
            if !missing.is_empty() {
                gaps.push(ModelGap {
                    provider: provider.clone(),
                    id: model.id.clone(),
                    kind: model.kind,
                    missing,
                });
            }
        }
    }
    gaps
}

fn missing_fields(model: &ModelEntry) -> Vec<&'static str> {
    let mut missing = Vec::new();
    if model.kind == ModelKind::Chat {
        if model.context_window.is_none() {
            missing.push("context_window");
        }
        if model.max_output.is_none() {
            missing.push("max_output");
        }
        if model.images.is_none() {
            missing.push("images");
        }
        if model.tool_calling.is_none() {
            missing.push("tool_calling");
        }
        if model.thinking_mode.is_none() {
            missing.push("thinking_mode");
        }
        if model.controls.is_none() {
            missing.push("controls");
        }
    } else {
        if model.description.is_none() {
            missing.push("description");
        }
        if model.pricing.is_none() {
            missing.push("pricing");
        }
    }
    missing
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use time::OffsetDateTime;

    use crate::sheet_types::{
        ACCEPTED_SHEET_SCHEMA_VERSION, ModelControls, ProviderSlice, SliceStatus, ThinkingSupport,
        Tier,
    };

    use super::*;

    #[test]
    fn find_gaps_reports_missing_chat_fields_and_skips_complete_entries() {
        let mut complete = crate::taxonomy::fixture::entry("m-complete");
        complete.context_window = Some(128_000);
        complete.max_output = Some(16_384);
        complete.images = Some(true);
        complete.tool_calling = Some(true);
        complete.thinking_mode = Some(ThinkingSupport::Never);
        complete.controls = Some(ModelControls::default());

        let sparse = crate::taxonomy::fixture::entry("m-sparse");

        let sheet = Sheet {
            schema_version: ACCEPTED_SHEET_SCHEMA_VERSION,
            generated_at: OffsetDateTime::UNIX_EPOCH,
            providers: BTreeMap::from([(
                "openai".to_owned(),
                ProviderSlice {
                    display_name: "OpenAI".to_owned(),
                    tier: Tier::Prime,
                    status: SliceStatus::Ok,
                    fetched_at: Some(OffsetDateTime::UNIX_EPOCH),
                    openai_base_url: None,
                    env_vars: Vec::new(),
                    models: vec![complete, sparse],
                },
            )]),
        };

        let gaps = find_gaps(&sheet);
        assert_eq!(gaps.len(), 1);
        assert_eq!(gaps[0].provider, "openai");
        assert_eq!(gaps[0].id, "m-sparse");
        assert_eq!(
            gaps[0].missing,
            [
                "context_window",
                "max_output",
                "images",
                "tool_calling",
                "thinking_mode",
                "controls",
            ]
        );
    }

    #[test]
    fn find_gaps_checks_non_chat_description_and_pricing_independently() {
        let mut bare = crate::taxonomy::fixture::entry("embed-bare");
        bare.kind = ModelKind::Embedding;

        let mut desc_only = crate::taxonomy::fixture::entry("embed-desc");
        desc_only.kind = ModelKind::Embedding;
        desc_only.description = Some("Embedding model".to_owned());

        let mut complete = crate::taxonomy::fixture::entry("embed-complete");
        complete.kind = ModelKind::Embedding;
        complete.description = Some("Embedding model".to_owned());
        complete.pricing = Some(crate::sheet_types::Pricing {
            currency: "USD".to_owned(),
            prompt_per_mtok: 0.1,
            completion_per_mtok: 0.0,
            cache_read_per_mtok: None,
            cache_write_per_mtok: None,
        });

        let sheet = Sheet {
            schema_version: ACCEPTED_SHEET_SCHEMA_VERSION,
            generated_at: OffsetDateTime::UNIX_EPOCH,
            providers: BTreeMap::from([(
                "openai".to_owned(),
                ProviderSlice {
                    display_name: "OpenAI".to_owned(),
                    tier: Tier::Prime,
                    status: SliceStatus::Ok,
                    fetched_at: Some(OffsetDateTime::UNIX_EPOCH),
                    openai_base_url: None,
                    env_vars: Vec::new(),
                    models: vec![bare, desc_only, complete],
                },
            )]),
        };

        let gaps = find_gaps(&sheet);
        assert_eq!(gaps.len(), 2);
        assert_eq!(gaps[0].id, "embed-bare");
        assert_eq!(gaps[0].missing, ["description", "pricing"]);
        assert_eq!(gaps[1].id, "embed-desc");
        assert_eq!(gaps[1].missing, ["pricing"]);
    }
}
