//! The sheet vocabulary: the wire types of `cloud-provider-models.json`,
//! runtime deployment controls, per-dialect overrides, the JSON Schema
//! derived from them, and the schema version this writer stamps.
//!
//! `schemars` has no `time` support, and it reads `#[serde(with = ...)]` as a
//! type path, so the four instant and date fields state their shape through
//! `#[schemars(schema_with = ...)]` instead.

use std::collections::BTreeMap;
use std::fmt;
use std::num::NonZeroU32;

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};

/// The sheet schema version this writer stamps: readers gate on it. Bump
/// only on removals and renames; additive fields are marked
/// `#[serde(default)]` so a lagging reader survives them.
pub const ACCEPTED_SHEET_SCHEMA_VERSION: u32 = 3;

/// The schema of `Sheet::generated_at`: one RFC 3339 instant, the shape
/// `time::serde::rfc3339` writes.
fn generated_at_schema(_: &mut SchemaGenerator) -> Schema {
    schemars::json_schema!({ "type": "string", "format": "date-time" })
}

/// The schema of `ProviderSlice::fetched_at`: an RFC 3339 instant or null.
fn fetched_at_schema(_: &mut SchemaGenerator) -> Schema {
    schemars::json_schema!({
        "anyOf": [
            { "type": "string", "format": "date-time" },
            { "type": "null" }
        ]
    })
}

/// The schema of `ModelEntry::released_at`: a calendar date or null.
pub(crate) fn released_at_schema(_: &mut SchemaGenerator) -> Schema {
    schemars::json_schema!({
        "anyOf": [
            { "type": "string", "format": "date" },
            { "type": "null" }
        ]
    })
}

/// The schema of `Deprecation::date`: a calendar date or null.
fn deprecation_date_schema(_: &mut SchemaGenerator) -> Schema {
    schemars::json_schema!({
        "anyOf": [
            { "type": "string", "format": "date" },
            { "type": "null" }
        ]
    })
}

/// The sheet envelope: one atomic snapshot of every provider's models.
#[derive(Debug, Clone, JsonSchema, Serialize, Deserialize)]
pub struct Sheet {
    /// Bumped on breaking change. Additive fields are marked
    /// `#[serde(default)]`; the bump is reserved for removals and renames.
    #[schemars(extend("const" = 3))]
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
/// provider dropdown from the sheet alone.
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
    /// Optional: not every provider reports it.
    #[serde(default)]
    #[schemars(schema_with = "released_at_schema")]
    pub released_at: Option<Date>,
    /// Optional: the IDs-only providers omit it.
    pub context_window: Option<u32>,
    /// Optional maximum completion tokens.
    pub max_output: Option<u32>,
    // Modalities.
    /// Input modalities accepted by the model.
    #[serde(default)]
    pub input: InputModalities,
    /// Output modalities produced by the model.
    #[serde(default)]
    pub output: OutputModalities,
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

/// Input modalities a model accepts. Every field is `Option<bool>` so
/// unreported provider metadata stays `null` (unknown) rather than
/// collapsing to `false` (confirmed unsupported).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, JsonSchema, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct InputModalities {
    /// Accepts text input, when known.
    pub text: Option<bool>,
    /// Accepts image input (vision), when known.
    pub image: Option<bool>,
    /// Accepts audio/speech input, when known.
    pub audio: Option<bool>,
    /// Accepts video input, when known.
    pub video: Option<bool>,
    /// Accepts native PDF/document input, when known.
    pub pdf: Option<bool>,
}

impl InputModalities {
    /// Returns whether every field is unset (`None`).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text.is_none()
            && self.image.is_none()
            && self.audio.is_none()
            && self.video.is_none()
            && self.pdf.is_none()
    }

    /// Patches `target` in place with every non-`None` field on `self`.
    pub fn apply_to(&self, target: &mut Self) {
        if let Some(v) = self.text {
            target.text = Some(v);
        }
        if let Some(v) = self.image {
            target.image = Some(v);
        }
        if let Some(v) = self.audio {
            target.audio = Some(v);
        }
        if let Some(v) = self.video {
            target.video = Some(v);
        }
        if let Some(v) = self.pdf {
            target.pdf = Some(v);
        }
    }
}

/// Output modalities a model produces. Every field is `Option<bool>` so
/// unreported provider metadata stays `null` (unknown) rather than
/// collapsing to `false` (confirmed unsupported).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, JsonSchema, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct OutputModalities {
    /// Generates text output, when known.
    pub text: Option<bool>,
    /// Generates image output, when known.
    pub image: Option<bool>,
    /// Generates audio/TTS output, when known.
    pub audio: Option<bool>,
    /// Generates video output, when known.
    pub video: Option<bool>,
    /// Produces dense vector embeddings, when known.
    pub embedding: Option<bool>,
    /// Produces generated file artifacts, when known.
    pub file: Option<bool>,
}

impl OutputModalities {
    /// Returns whether every field is unset (`None`).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text.is_none()
            && self.image.is_none()
            && self.audio.is_none()
            && self.video.is_none()
            && self.embedding.is_none()
            && self.file.is_none()
    }

    /// Patches `target` in place with every non-`None` field on `self`.
    pub fn apply_to(&self, target: &mut Self) {
        if let Some(v) = self.text {
            target.text = Some(v);
        }
        if let Some(v) = self.image {
            target.image = Some(v);
        }
        if let Some(v) = self.audio {
            target.audio = Some(v);
        }
        if let Some(v) = self.video {
            target.video = Some(v);
        }
        if let Some(v) = self.embedding {
            target.embedding = Some(v);
        }
        if let Some(v) = self.file {
            target.file = Some(v);
        }
    }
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
    /// The sunset date, when known.
    #[serde(default)]
    #[schemars(schema_with = "deprecation_date_schema")]
    pub date: Option<Date>,
    /// The successor model id, when named.
    pub replacement: Option<String>,
}

/// Which tokens count toward a model's context window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, JsonSchema, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ContextWindowLayout {
    /// Input and output share the context window.
    #[default]
    Shared,
    /// The context window limits input only; output has its own cap.
    Independent,
}

/// Whether a deployment accepts an explicit control such as temperature or tools.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, JsonSchema, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ModelControlSupport {
    /// Support was not reported or verified.
    #[default]
    Unknown,
    /// Supported with or without thinking.
    Supported,
    /// Supported only when thinking is disabled.
    WithoutThinking,
    /// Rejected on this deployment.
    Unsupported,
}

/// Whether a deployment can reason before answering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, JsonSchema, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum ThinkingSupport {
    /// Always runs with thinking off.
    Never,
    /// Always runs with reasoning enabled.
    Always,
    /// The caller may turn thinking on or off per request.
    Switchable,
}

/// How a deployment expects a request to turn reasoning on when the caller
/// does not supply an explicit native budget.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, JsonSchema, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ThinkingActivation {
    /// Use the switch, preferring adaptive mode where available.
    #[default]
    Enabled,
    /// The route requires the advertised active default effort to enable thinking.
    DefaultEffort,
    /// The route requires this explicit native token budget to enable thinking.
    Budget(NonZeroU32),
}

/// Deployment limits and control combinations for a model, mirroring
/// `runvil_types::ModelControls`.
#[derive(Debug, Clone, Default, PartialEq, JsonSchema, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelControls {
    /// How input and output share the context window.
    pub context_kind: ContextWindowLayout,
    /// Additional input-only token cap applied alongside `context_window`.
    pub max_input: Option<u32>,
    /// Output cap the transport must send when the caller omits one.
    pub default_max_tokens: Option<u32>,
    /// Whether a switchable deployment thinks when reasoning controls are omitted.
    pub default_thinking: Option<bool>,
    /// Rule for enabling thinking without an explicit native budget.
    pub thinking_on: ThinkingActivation,
    /// Inclusive `[min, max]` native reasoning-token bounds.
    pub budget_range: Option<[u32; 2]>,
    /// Whether a reasoning budget must leave at least one token inside `max_tokens`.
    pub budget_below_max_tokens: Option<bool>,
    /// Whether effort and an explicit reasoning budget may be combined.
    pub effort_with_budget: Option<bool>,
    /// Whether effort controls response work when thinking is off.
    pub effort_when_off: Option<bool>,
    /// Restrictions on explicit sampling temperature.
    pub temperature: ModelControlSupport,
    /// Upper sampling temperature cap tighter than the portable range.
    pub max_temperature: Option<f64>,
    /// Restrictions on offering tools or continuing a tool exchange.
    pub tools: ModelControlSupport,
}

/// Partial runtime-control delta mirroring [`ModelControls`]; only explicitly
/// set fields are serialized and applied, leaving unset base controls intact.
#[derive(Debug, Clone, Default, PartialEq, JsonSchema, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ModelControlsOverride {
    /// How input and output share the context window.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_kind: Option<ContextWindowLayout>,
    /// Additional input-only cap applied alongside `context_window`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_input: Option<u32>,
    /// Output cap the transport must send when omitted by the caller.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_max_tokens: Option<u32>,
    /// Whether a switchable deployment thinks when controls are omitted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_thinking: Option<bool>,
    /// Rule for enabling thinking without an explicit native budget.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thinking_on: Option<ThinkingActivation>,
    /// Inclusive `[min, max]` native reasoning-token bounds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub budget_range: Option<[u32; 2]>,
    /// Whether a reasoning budget must leave at least one token inside `max_tokens`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub budget_below_max_tokens: Option<bool>,
    /// Whether effort and an explicit reasoning budget may be combined.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effort_with_budget: Option<bool>,
    /// Whether effort controls response work when thinking is off.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effort_when_off: Option<bool>,
    /// Restrictions on explicit sampling temperature.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature: Option<ModelControlSupport>,
    /// Upper sampling temperature cap tighter than the portable range.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_temperature: Option<f64>,
    /// Restrictions on offering tools or continuing a tool exchange.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<ModelControlSupport>,
}

impl ModelControlsOverride {
    /// Returns whether every field is unset.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.context_kind.is_none()
            && self.max_input.is_none()
            && self.default_max_tokens.is_none()
            && self.default_thinking.is_none()
            && self.thinking_on.is_none()
            && self.budget_range.is_none()
            && self.budget_below_max_tokens.is_none()
            && self.effort_with_budget.is_none()
            && self.effort_when_off.is_none()
            && self.temperature.is_none()
            && self.max_temperature.is_none()
            && self.tools.is_none()
    }

    /// Patches `target` with every field set on `self`.
    pub fn apply_to(&self, target: &mut ModelControls) {
        if let Some(v) = self.context_kind {
            target.context_kind = v;
        }
        if let Some(v) = self.max_input {
            target.max_input = Some(v);
        }
        if let Some(v) = self.default_max_tokens {
            target.default_max_tokens = Some(v);
        }
        if let Some(v) = self.default_thinking {
            target.default_thinking = Some(v);
        }
        if let Some(v) = self.thinking_on {
            target.thinking_on = v;
        }
        if let Some(v) = self.budget_range {
            target.budget_range = Some(v);
        }
        if let Some(v) = self.budget_below_max_tokens {
            target.budget_below_max_tokens = Some(v);
        }
        if let Some(v) = self.effort_with_budget {
            target.effort_with_budget = Some(v);
        }
        if let Some(v) = self.effort_when_off {
            target.effort_when_off = Some(v);
        }
        if let Some(v) = self.temperature {
            target.temperature = v;
        }
        if let Some(v) = self.max_temperature {
            target.max_temperature = Some(v);
        }
        if let Some(v) = self.tools {
            target.tools = v;
        }
    }
}

/// Partial per-dialect delta for models whose limits or controls differ
/// across wire APIs (for example OpenAI Chat Completions vs. OpenAI Responses).
#[derive(Debug, Clone, Default, PartialEq, JsonSchema, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DialectOverride {
    /// Dialect-specific context window override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_window: Option<u32>,
    /// Dialect-specific maximum completion tokens override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_output: Option<u32>,
    /// Dialect-specific reasoning mode override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thinking_mode: Option<ThinkingSupport>,
    /// Dialect-specific active effort levels override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effort_levels: Option<Vec<String>>,
    /// Dialect-specific default active effort override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_effort: Option<String>,
    /// Partial dialect-specific runtime control delta.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub controls: Option<ModelControlsOverride>,
}

impl DialectOverride {
    /// Returns whether every field on this dialect delta is unset.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.context_window.is_none()
            && self.max_output.is_none()
            && self.thinking_mode.is_none()
            && self.effort_levels.is_none()
            && self.default_effort.is_none()
            && self
                .controls
                .as_ref()
                .is_none_or(ModelControlsOverride::is_empty)
    }
}
