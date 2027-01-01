//! Runtime deployment controls and per-dialect overrides on a sheet entry,
//! aligned with `runvil-types` (`ModelControls`, `ThinkingSupport`,
//! `ThinkingActivation`, `ContextWindowLayout`, and `ModelControlSupport`).

use std::num::NonZeroU32;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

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

/// Partial per-dialect delta for models whose limits or controls differ
/// across wire APIs (for example OpenAI Chat Completions vs. OpenAI Responses).
#[derive(Debug, Clone, Default, PartialEq, JsonSchema, Serialize, Deserialize)]
#[serde(default)]
pub struct DialectOverride {
    /// Dialect-specific context window override.
    pub context_window: Option<u32>,
    /// Dialect-specific maximum completion tokens override.
    pub max_output: Option<u32>,
    /// Dialect-specific reasoning mode override.
    pub thinking_mode: Option<ThinkingSupport>,
    /// Dialect-specific active effort levels override.
    pub effort_levels: Option<Vec<String>>,
    /// Dialect-specific default active effort override.
    pub default_effort: Option<String>,
    /// Dialect-specific runtime control overrides.
    pub controls: Option<ModelControls>,
}
