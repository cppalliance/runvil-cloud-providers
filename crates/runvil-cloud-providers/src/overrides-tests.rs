//! Unit tests for checked-in override parsing, merging, and dialect scoping.

use crate::sheet_types::{ContextWindowLayout, ModelControlSupport, ModelEntry, ThinkingSupport};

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

    assert_eq!(
        entry.display_name, "Gemini 2.5 Pro",
        "unpatched API display_name preserved"
    );
    assert_eq!(entry.batch, Some(true), "unpatched API batch preserved");
    assert_eq!(
        entry.images,
        Some(true),
        "unknown modality filled by override"
    );
    assert_eq!(entry.pdf_input, None, "omitted field stays unknown");
    assert_eq!(
        entry.thinking.supported, None,
        "partial thinking override keeps unset flags"
    );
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

    assert_eq!(entries.len(), 2, "override never injects unlisted models");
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
        None,
        "partial dialect delta must leave unset controls as None"
    );
    assert_eq!(
        serde_json::to_value(responses).expect("dialect delta serializes"),
        serde_json::json!({ "controls": { "tools": "supported" } }),
        "published dialect delta must serialize only the overridden fields"
    );
    assert_eq!(
        entries[1].context_window, None,
        "unmatched model stays untouched"
    );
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
        assert!(
            !overrides.0.is_empty(),
            "bundled override file `{provider}` must not be empty"
        );
        for (model_id, patch) in &overrides.0 {
            assert!(
                patch.has_metadata(),
                "{provider}/{model_id} override must set at least one metadata field"
            );
        }
    }
}
