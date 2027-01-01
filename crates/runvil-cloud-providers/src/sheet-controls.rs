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
