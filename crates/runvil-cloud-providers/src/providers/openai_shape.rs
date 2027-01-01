//! The shared OpenAI list-response shape: a `data` array in a `list`
//! envelope, Bearer auth, no pagination. Each provider speaking this
//! dialect defines its own wire model struct - with whatever extra fields
//! its endpoint reports - and its own normalization; this module defines
//! only the envelope, the single-request fetch, and the conservative base
//! entry every dialect entry starts from.

use std::collections::BTreeMap;

use crate::sheet_types::{InputModalities, ModelEntry, ModelKind, OutputModalities, Thinking};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use time::OffsetDateTime;

use crate::FetchError;

/// The list envelope every OpenAI-dialect endpoint speaks.
#[derive(Debug, Deserialize)]
pub(super) struct ListResponse<M> {
    /// The listed models.
    pub data: Vec<M>,
}

/// Fetches the whole list in one request.
pub(super) async fn fetch_list<M: DeserializeOwned>(
    client: &reqwest::Client,
    url: &str,
    key: &str,
) -> Result<Vec<M>, FetchError> {
    let response: ListResponse<M> = client
        .get(url)
        .bearer_auth(key)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(response.data)
}

/// The conservative base entry for one listed model: chat kind, every
/// capability unknown (`None`), every optional field empty. Provider
/// files overwrite the fields their endpoint actually reports; an
/// IDs-only endpoint yields this entry unchanged. The id doubles as the
/// display name.
pub(super) fn base_entry(id: &str, created: Option<i64>) -> ModelEntry {
    ModelEntry {
        id: id.to_owned(),
        display_name: id.to_owned(),
        description: None,
        family: String::new(),
        variant_of: None,
        variant: None,
        aliases: Vec::new(),
        languages: Vec::new(),
        kind: ModelKind::Chat,
        released_at: created
            .and_then(|unix| OffsetDateTime::from_unix_timestamp(unix).ok())
            .map(OffsetDateTime::date),
        context_window: None,
        max_output: None,
        input: InputModalities::default(),
        output: OutputModalities::default(),
        voices: Vec::new(),
        batch: None,
        citations: None,
        code_execution: None,
        structured_outputs: None,
        tool_calling: None,
        parallel_tool_calls: None,
        supported_parameters: Vec::new(),
        default_temperature: None,
        max_temperature: None,
        thinking: Thinking::default(),
        thinking_mode: None,
        effort_levels: Vec::new(),
        default_effort: None,
        controls: None,
        dialects: BTreeMap::new(),
        pricing: None,
        deprecation: None,
    }
}

/// Maps a provider's reported input modality list (case-insensitively) into
/// canonical three-state [`InputModalities`]. Call only when the provider
/// actually reported an input-modality list.
pub(super) fn input_modalities_from_list(inputs: &[String]) -> InputModalities {
    let has = |names: &[&str]| {
        inputs
            .iter()
            .any(|m| names.iter().any(|name| m.eq_ignore_ascii_case(name)))
    };
    InputModalities {
        text: Some(has(&["text"])),
        image: Some(has(&["image"])),
        audio: Some(has(&["audio"])),
        video: Some(has(&["video"])),
        pdf: Some(has(&["pdf", "file", "document"])),
    }
}

/// Maps a provider's reported output modality list (case-insensitively) into
/// canonical three-state [`OutputModalities`]. Vendor wire quirks
/// (`"embeddings"`, `"SPEECH"`) normalize here at the provider boundary.
pub(super) fn output_modalities_from_list(outputs: &[String]) -> OutputModalities {
    let has = |names: &[&str]| {
        outputs
            .iter()
            .any(|m| names.iter().any(|name| m.eq_ignore_ascii_case(name)))
    };
    OutputModalities {
        text: Some(has(&["text"])),
        image: Some(has(&["image"])),
        audio: Some(has(&["audio", "speech"])),
        video: Some(has(&["video"])),
        embedding: Some(has(&["embedding", "embeddings"])),
        file: Some(has(&["file"])),
    }
}

#[cfg(test)]
mod tests {
    use time::{Date, Month};

    use super::*;

    #[test]
    fn base_entry_is_conservative() {
        let entry = base_entry("some-model", None);
        assert_eq!(entry.id, "some-model");
        assert_eq!(
            entry.display_name, "some-model",
            "the id doubles as the display name"
        );
        assert_eq!(entry.description, None);
        assert_eq!(entry.kind, ModelKind::Chat);
        assert_eq!(entry.released_at, None, "no created, no release date");
        assert_eq!(entry.context_window, None);
        assert_eq!(entry.max_output, None);
        assert_eq!(entry.input, InputModalities::default());
        assert_eq!(entry.output, OutputModalities::default());
        assert_eq!(entry.batch, None);
        assert_eq!(entry.citations, None);
        assert_eq!(entry.code_execution, None);
        assert_eq!(entry.structured_outputs, None);
        assert_eq!(entry.tool_calling, None);
        assert_eq!(entry.thinking.supported, None);
        assert_eq!(entry.thinking.enabled, None);
        assert_eq!(entry.thinking.adaptive, None);
        assert!(entry.effort_levels.is_empty());
        assert_eq!(entry.default_effort, None);
        assert!(entry.controls.is_none());
        assert!(entry.dialects.is_empty());
        assert!(entry.pricing.is_none());
        assert!(entry.deprecation.is_none());
    }

    #[test]
    fn created_unix_seconds_map_to_a_calendar_date() {
        let entry = base_entry("some-model", Some(1_782_864_000));
        assert_eq!(
            entry.released_at,
            Date::from_calendar_date(2026, Month::July, 1).ok(),
            "1782864000 is 2026-07-01T00:00:00Z"
        );
    }
}
