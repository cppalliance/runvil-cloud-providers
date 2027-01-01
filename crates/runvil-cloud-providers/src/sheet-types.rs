//! The sheet vocabulary: the wire types of `cloud-provider-models.json`,
//! the JSON Schema derived from them, and the schema version this writer
//! stamps.
//!
//! `schemars` has no `time` support, and it reads `#[serde(with = ...)]` as a
//! type path, so the four instant and date fields state their shape through
//! `#[schemars(schema_with = ...)]` instead.

use std::collections::BTreeMap;
use std::fmt;

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};

pub use crate::sheet_controls::{
    ContextWindowLayout, DialectOverride, ModelControlSupport, ModelControls,
    ModelControlsOverride, ThinkingActivation, ThinkingSupport,
};

/// The sheet schema version this writer stamps: readers gate on it. Bump
/// only on removals and renames; additive fields are marked
/// `#[serde(default)]` so a lagging reader survives them.
pub const ACCEPTED_SHEET_SCHEMA_VERSION: u32 = 2;

/// The schema of `Sheet::generated_at`: one RFC 3339 instant, the shape
/// `time::serde::rfc3339` writes.
///
/// `schemars` has no `time` support, and it reads `#[serde(with = "...")]`
/// as a type path, so the shape is stated here instead.
fn generated_at_schema(_: &mut SchemaGenerator) -> Schema {
    schemars::json_schema!({ "type": "string", "format": "date-time" })
}

/// The schema of `ProviderSlice::fetched_at`: an RFC 3339 instant or null.
/// The key is always written, so it stays required and only the value is
/// nullable.
fn fetched_at_schema(_: &mut SchemaGenerator) -> Schema {
    schemars::json_schema!({
        "anyOf": [
            { "type": "string", "format": "date-time" },
            { "type": "null" }
        ]
    })
}

/// The schema of `ModelEntry::released_at`: a calendar date or null, the
/// shape `time`'s `serde-human-readable` rendering gives a `Date`, as in
/// `"2026-07-24"`.
pub(crate) fn released_at_schema(_: &mut SchemaGenerator) -> Schema {
    schemars::json_schema!({
        "anyOf": [
            { "type": "string", "format": "date" },
            { "type": "null" }
        ]
    })
}

/// The schema of `Deprecation::date`: a calendar date or null, in the same
/// rendering as [`released_at_schema`].
fn deprecation_date_schema(_: &mut SchemaGenerator) -> Schema {
    schemars::json_schema!({
        "anyOf": [
            { "type": "string", "format": "date" },
            { "type": "null" }
        ]
    })
}

/// The sheet envelope: one atomic snapshot of every provider's models.
/// Future additive fields are marked `#[serde(default)]` so a lagging
/// reader survives them; `schema_version` bumps only on removals and
/// renames.
#[derive(Debug, Clone, JsonSchema, Serialize, Deserialize)]
pub struct Sheet {
    /// Bumped on breaking change. Additive fields are marked
    /// `#[serde(default)]`; the bump is reserved for removals and renames.
    //
    // The `2` is a literal on purpose. `extend` emits its token stream as a
    // JSON value, so a path to the constant would not be evaluated; the
    // schema test fails if this literal and the constant ever disagree.
    #[schemars(extend("const" = 2))]
    pub schema_version: u32,
    /// RFC 3339; always this run's time.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(schema_with = "generated_at_schema")]
    pub generated_at: OffsetDateTime,
    /// Keyed by provider name, e.g. "anthropic".
    pub providers: BTreeMap<String, ProviderSlice>,
}

/// One provider's slice of the sheet. Self-describing: the descriptor's
/// public fields are copied in at build time so consumers can render a
/// provider dropdown from the sheet alone. Future additive fields are
/// marked `#[serde(default)]`; the schema version bump is reserved for
/// removals and renames.
#[derive(Debug, Clone, JsonSchema, Serialize, Deserialize)]
pub struct ProviderSlice {
    /// UI-facing name, e.g. "Anthropic".
    pub display_name: String,
    /// The provider's tier, a curated product opinion.
    pub tier: Tier,
    /// Freshness of this slice.
    pub status: SliceStatus,
    /// Last fresh fetch; absent for `static` slices.
    #[serde(with = "time::serde::rfc3339::option")]
    #[schemars(schema_with = "fetched_at_schema")]
    pub fetched_at: Option<OffsetDateTime>,
    /// The base URL of the provider's OpenAI-compatible chat API - the
    /// value an `[[endpoint]]` needs - or `None` when the provider has
    /// no such API.
    pub openai_base_url: Option<String>,
    /// The provider's environment variables, copied from the descriptor
    /// at build time so a consumer can render from the sheet alone.
    pub env_vars: Vec<EnvVar>,
    /// The provider's normalized model entries.
    pub models: Vec<ModelEntry>,
}

/// One environment variable a provider reads.
#[derive(Debug, Clone, JsonSchema, Serialize, Deserialize)]
pub struct EnvVar {
    /// The variable name, e.g. "ANTHROPIC_API_KEY".
    pub name: String,
    /// How the variable is used.
    pub role: EnvRole,
    /// The value the provider assumes when the variable is unset.
    pub default: Option<String>,
}

/// How a provider uses an environment variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, JsonSchema, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum EnvRole {
    /// A credential: the variable holds API key material.
    Key,
    /// Configuration: the variable selects a region, endpoint, or similar.
    Config,
}

/// Curated product opinion, not a vendor fact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, JsonSchema, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum Tier {
    /// The frontier providers.
    Prime,
    /// Credible challengers.
    Subprime,
    /// Specialized or regional providers.
    Niche,
    /// Resellers of other providers' models.
    Aggregator,
}

/// Freshness of one provider's slice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, JsonSchema, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum SliceStatus {
    /// Fetched fresh this run.
    Ok,
    /// Copied verbatim from the previous sheet after a failed fetch.
    Stale,
    /// No previous slice and the fetch failed; `models` is empty.
    Unavailable,
    /// Curated by hand; never fetched.
    Static,
}

/// One normalized model entry. Capability and modality flags are
/// `Option<bool>` so unreported provider metadata stays `null` (unknown)
/// instead of collapsing to `false`.
#[derive(Debug, Clone, JsonSchema, Serialize, Deserialize)]
pub struct ModelEntry {
    /// The upstream slug.
    pub id: String,
    /// UI-facing name.
    pub display_name: String,
    /// Optional provider prose describing the model.
    #[serde(default)]
    pub description: Option<String>,
    /// The UI's first grouping level, e.g. "claude-opus", "gpt-5.4".
    pub family: String,
    /// The canonical alias this entry is a dated snapshot or SKU variant
    /// of; set only when that alias exists in the same provider's list.
    pub variant_of: Option<String>,
    /// The stripped suffix, e.g. `2026-03-05`, `free`, `batch`, for the
    /// UI's expander label.
    pub variant: Option<String>,
    /// Alternate upstream slugs reported by the provider.
    #[serde(default)]
    pub aliases: Vec<String>,
    /// The provider's own language codes, passed through as reported;
    /// empty when unknown or not applicable.
    pub languages: Vec<String>,
    /// The workload: chat, embedding, classifier, speech (TTS),
    /// transcription (STT), image, video.
    #[serde(default)]
    pub kind: ModelKind,
    /// Optional: not every provider reports it. Absent reads as `None`, so
    /// the field is not required; the writer still emits the key.
    #[serde(default)]
    #[schemars(schema_with = "released_at_schema")]
    pub released_at: Option<Date>,
    /// Optional: the IDs-only providers omit it.
    pub context_window: Option<u32>,
    /// Optional maximum completion tokens.
    pub max_output: Option<u32>,
    // Modalities.
    /// Accepts image input, when known.
    pub images: Option<bool>,
    /// Accepts PDF/document input, when known.
    pub pdf_input: Option<bool>,
    /// Accepts video input, when known.
    pub video_input: Option<bool>,
    /// Accepts audio input, when known.
    pub audio_input: Option<bool>,
    /// Output modalities reported by the provider (e.g. `["text", "image"]`).
    #[serde(default)]
    pub output_modalities: Vec<String>,
    /// Speech synthesis voices advertised by the provider.
    #[serde(default)]
    pub voices: Vec<String>,
    // Capabilities.
    /// Supports batch submission, when known.
    pub batch: Option<bool>,
    /// Returns grounded citations, when known.
    pub citations: Option<bool>,
    /// Can execute code server-side, when known.
    pub code_execution: Option<bool>,
    /// Honors response schemas, when known.
    pub structured_outputs: Option<bool>,
    /// Emits tool calls, when known.
    pub tool_calling: Option<bool>,
    /// Emits parallel tool calls, when known.
    #[serde(default)]
    pub parallel_tool_calls: Option<bool>,
    /// Raw API request parameters advertised by the provider (e.g. OpenRouter).
    #[serde(default)]
    pub supported_parameters: Vec<String>,
    /// Default sampling temperature advertised by the provider.
    #[serde(default)]
    pub default_temperature: Option<f64>,
    /// Maximum sampling temperature advertised by the provider.
    #[serde(default)]
    pub max_temperature: Option<f64>,
    /// Reasoning capability flags.
    pub thinking: Thinking,
    /// Whether reasoning is `never`, `always`, or `switchable`.
    #[serde(default)]
    pub thinking_mode: Option<ThinkingSupport>,
    /// The provider's own active level names in ascending effort order,
    /// e.g. `["low", "high", "max"]`; never mapped to a cross-provider scale.
    pub effort_levels: Vec<String>,
    /// The provider's own default active level name.
    pub default_effort: Option<String>,
    /// Verified runtime controls and limits, aligned with `runvil-types`.
    #[serde(default)]
    pub controls: Option<ModelControls>,
    /// Per-dialect deltas keyed by dialect slug (e.g. `"openai-responses"`).
    #[serde(default)]
    pub dialects: BTreeMap<String, DialectOverride>,
    /// Normalized to per-million-token units.
    pub pricing: Option<Pricing>,
    /// Sunset information, when the provider reports it.
    pub deprecation: Option<Deprecation>,
}

/// The workload a model serves: chat completions, embeddings,
/// classification, speech synthesis, transcription, or image or video
/// generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, JsonSchema, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum ModelKind {
    /// Chat completions (`POST /v1/chat/completions`). The default.
    #[default]
    Chat,
    /// Text embeddings.
    Embedding,
    /// Classification / reranking.
    Classifier,
    /// Speech synthesis (`POST /v1/audio/speech`).
    Speech,
    /// Speech-to-text transcription.
    Transcription,
    /// Image generation.
    Image,
    /// Video generation.
    Video,
}

impl fmt::Display for ModelKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let spelling = match self {
            ModelKind::Chat => "chat",
            ModelKind::Embedding => "embedding",
            ModelKind::Classifier => "classifier",
            ModelKind::Speech => "speech",
            ModelKind::Transcription => "transcription",
            ModelKind::Image => "image",
            ModelKind::Video => "video",
        };
        f.write_str(spelling)
    }
}

/// Reasoning capability flags. `None` means unreported; `Some(false)` means
/// confirmed unsupported.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, JsonSchema, Serialize, Deserialize)]
pub struct Thinking {
    /// Any reasoning capability at all.
    pub supported: Option<bool>,
    /// Manual budget mode (Anthropic "enabled").
    pub enabled: Option<bool>,
    /// Model-chosen thinking depth.
    pub adaptive: Option<bool>,
}

/// Token pricing, normalized to per-million-token units.
#[derive(Debug, Clone, PartialEq, JsonSchema, Serialize, Deserialize)]
pub struct Pricing {
    /// ISO 4217, e.g. "USD", "CNY".
    pub currency: String,
    /// Prompt price per million tokens.
    pub prompt_per_mtok: f64,
    /// Completion price per million tokens.
    pub completion_per_mtok: f64,
    /// Cached prompt read price per million tokens, when reported.
    #[serde(default)]
    pub cache_read_per_mtok: Option<f64>,
    /// Cached prompt write price per million tokens, when reported.
    #[serde(default)]
    pub cache_write_per_mtok: Option<f64>,
}

/// Sunset information, when the provider reports it.
#[derive(Debug, Clone, PartialEq, Eq, JsonSchema, Serialize, Deserialize)]
pub struct Deprecation {
    /// Provider's own lifecycle label, e.g. "LEGACY".
    pub status: String,
    /// The sunset date, when known. Absent reads as `None`, so the field is
    /// not required; the writer still emits the key.
    #[serde(default)]
    #[schemars(schema_with = "deprecation_date_schema")]
    pub date: Option<Date>,
    /// The successor model id, when named.
    pub replacement: Option<String>,
}
