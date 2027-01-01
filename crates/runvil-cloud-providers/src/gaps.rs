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
/// For chat models, checks `context_window`, `max_output`, `input.image`,
/// `input.pdf`, `input.video`, `input.audio`, `output.text`, `output.image`,
/// `output.audio`, `tool_calling`, `thinking_mode`, and `controls`. For
/// non-chat workloads, checks the fields relevant to that workload (`voices`
/// and `languages` for speech, `languages` for transcription, `input.image`
/// and output modality for image/video, `context_window` for embeddings and
/// classifiers) alongside `description` and `pricing`.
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
    match model.kind {
        ModelKind::Chat => missing_chat_fields(model, &mut missing),
        ModelKind::Speech => {
            if model.voices.is_empty() {
                missing.push("voices");
            }
            if model.languages.is_empty() {
                missing.push("languages");
            }
            missing_commercial_fields(model, &mut missing);
        }
        ModelKind::Transcription => {
            if model.languages.is_empty() {
                missing.push("languages");
            }
            missing_commercial_fields(model, &mut missing);
        }
        ModelKind::Image => {
            if model.input.image.is_none() {
                missing.push("input.image");
            }
            if model.output.image.is_none() {
                missing.push("output.image");
            }
            missing_commercial_fields(model, &mut missing);
        }
        ModelKind::Video => {
            if model.input.image.is_none() {
                missing.push("input.image");
            }
            if model.output.video.is_none() {
                missing.push("output.video");
            }
            missing_commercial_fields(model, &mut missing);
        }
        ModelKind::Embedding | ModelKind::Classifier => {
            if model.context_window.is_none() {
                missing.push("context_window");
            }
            missing_commercial_fields(model, &mut missing);
        }
    }
    missing
}

fn missing_chat_fields(model: &ModelEntry, missing: &mut Vec<&'static str>) {
    for (name, present) in [
        ("context_window", model.context_window.is_some()),
        ("max_output", model.max_output.is_some()),
        ("input.image", model.input.image.is_some()),
        ("input.pdf", model.input.pdf.is_some()),
        ("input.video", model.input.video.is_some()),
        ("input.audio", model.input.audio.is_some()),
        ("output.text", model.output.text.is_some()),
        ("output.image", model.output.image.is_some()),
        ("output.audio", model.output.audio.is_some()),
        ("tool_calling", model.tool_calling.is_some()),
        ("thinking_mode", model.thinking_mode.is_some()),
        ("controls", model.controls.is_some()),
    ] {
        if !present {
            missing.push(name);
        }
    }
}

fn missing_commercial_fields(model: &ModelEntry, missing: &mut Vec<&'static str>) {
    if model.description.is_none() {
        missing.push("description");
    }
    if model.pricing.is_none() {
        missing.push("pricing");
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use time::OffsetDateTime;

    use crate::sheet_types::{
        ACCEPTED_SHEET_SCHEMA_VERSION, InputModalities, ModelControls, OutputModalities,
        ProviderSlice, SliceStatus, ThinkingSupport, Tier,
    };

    use super::*;

    #[test]
    fn find_gaps_reports_missing_chat_fields_and_skips_complete_entries() {
        let mut complete = crate::taxonomy::fixture::entry("m-complete");
        complete.context_window = Some(128_000);
        complete.max_output = Some(16_384);
        complete.input = InputModalities {
            text: Some(true),
            image: Some(true),
            audio: Some(false),
            video: Some(false),
            pdf: Some(false),
        };
        complete.output = OutputModalities {
            text: Some(true),
            image: Some(false),
            audio: Some(false),
            ..OutputModalities::default()
        };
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
                "input.image",
                "input.pdf",
                "input.video",
                "input.audio",
                "output.text",
                "output.image",
                "output.audio",
                "tool_calling",
                "thinking_mode",
                "controls",
            ]
        );
    }

    #[test]
    fn find_gaps_checks_non_chat_workload_fields_independently() {
        let mut bare_embed = crate::taxonomy::fixture::entry("embed-bare");
        bare_embed.kind = ModelKind::Embedding;

        let mut complete_embed = crate::taxonomy::fixture::entry("embed-complete");
        complete_embed.kind = ModelKind::Embedding;
        complete_embed.context_window = Some(8_192);
        complete_embed.description = Some("Embedding model".to_owned());
        complete_embed.pricing = Some(crate::sheet_types::Pricing {
            currency: "USD".to_owned(),
            prompt_per_mtok: 0.1,
            completion_per_mtok: 0.0,
            cache_read_per_mtok: None,
            cache_write_per_mtok: None,
        });

        let mut bare_speech = crate::taxonomy::fixture::entry("tts-bare");
        bare_speech.kind = ModelKind::Speech;

        let mut bare_image = crate::taxonomy::fixture::entry("img-bare");
        bare_image.kind = ModelKind::Image;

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
                    models: vec![bare_embed, complete_embed, bare_speech, bare_image],
                },
            )]),
        };

        let gaps = find_gaps(&sheet);
        assert_eq!(gaps.len(), 3);
        assert_eq!(gaps[0].id, "embed-bare");
        assert_eq!(
            gaps[0].missing,
            ["context_window", "description", "pricing"]
        );
        assert_eq!(gaps[1].id, "tts-bare");
        assert_eq!(
            gaps[1].missing,
            ["voices", "languages", "description", "pricing"]
        );
        assert_eq!(gaps[2].id, "img-bare");
        assert_eq!(
            gaps[2].missing,
            ["input.image", "output.image", "description", "pricing"]
        );
    }
}
