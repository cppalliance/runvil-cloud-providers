//! The sheet gate: the rendered JSON is checked against this repository's
//! `sheet.schema.json` before it is written anywhere.
//!
//! The publish step overwrites one stable URL that Runvil clients
//! download, so a sheet that violates the schema must never reach it. Not
//! writing the file is also what keeps change detection from ever seeing a
//! bad sheet: the workflow compares the file that exists.
//!
//! A failed provider fetch is not a schema violation. Those degrade to
//! `stale` or `unavailable` and the build continues; only a document that
//! does not match the schema fails the run.

use std::fmt;

use serde_json::Value;

/// This repository's sheet schema, embedded so a built binary can never
/// validate against a missing file.
const SCHEMA: &str = include_str!("../../../schema/sheet.schema.json");

/// One violated schema keyword, and where in the instance it was violated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    /// The JSON pointer of the offending instance, empty at the document
    /// root.
    pub pointer: String,
    /// The schema keyword that failed, e.g. `const` or `type`.
    pub keyword: String,
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let pointer = if self.pointer.is_empty() {
            "(document root)"
        } else {
            self.pointer.as_str()
        };
        write!(f, "{}: {}", pointer, self.keyword)
    }
}

/// Why a sheet could not be checked at all, as distinct from a sheet that
/// was checked and failed.
#[derive(Debug, thiserror::Error)]
pub enum CheckError {
    /// The embedded schema did not compile. A build defect, not a data
    /// defect: the schema is a compile-time constant.
    #[error("the embedded sheet schema did not compile: {0}")]
    Schema(String),
    /// The document did not parse as JSON.
    #[error("the document is not valid JSON: {0}")]
    NotJson(String),
}

/// Checks sheet JSON against the embedded schema.
///
/// # Errors
///
/// Returns [`CheckError::NotJson`] when the text does not parse, and
/// [`CheckError::Schema`] when the embedded schema itself will not
/// compile. A document that parses and violates the schema is
/// `Ok(violations)` with a non-empty list.
pub fn check_json(json: &str) -> Result<Vec<Violation>, CheckError> {
    let instance: Value =
        serde_json::from_str(json).map_err(|error| CheckError::NotJson(error.to_string()))?;
    let schema: Value =
        serde_json::from_str(SCHEMA).map_err(|error| CheckError::Schema(error.to_string()))?;
    let validator = jsonschema::validator_for(&schema)
        .map_err(|error| CheckError::Schema(error.to_string()))?;
    let mut violations = Vec::new();
    for error in validator.iter_errors(&instance) {
        let violation = Violation {
            pointer: error.instance_path().to_string(),
            keyword: error.kind().keyword().to_owned(),
        };
        // One keyword can be reported more than once at the same pointer
        // (an `anyOf` arm per type, for example); a reader wants the
        // distinct findings only.
        if !violations.contains(&violation) {
            violations.push(violation);
        }
    }
    Ok(violations)
}

/// Renders every violation as one indented line, for stderr. No leading or
/// trailing newline: the caller supplies the separator.
#[must_use]
pub fn report(violations: &[Violation]) -> String {
    let mut text = String::new();
    for (index, violation) in violations.iter().enumerate() {
        if index > 0 {
            text.push('\n');
        }
        text.push_str("  ");
        text.push_str(&violation.to_string());
    }
    text
}

#[cfg(test)]
mod tests {
    use super::{check_json, report};

    const MINIMAL: &str = r#"{
  "schema_version": 3,
  "generated_at": "2026-10-31T00:00:00Z",
  "providers": {
    "anthropic": {
      "display_name": "Anthropic",
      "tier": "prime",
      "status": "ok",
      "fetched_at": null,
      "openai_base_url": null,
      "env_vars": [],
      "models": []
    }
  }
}"#;

    #[test]
    fn the_embedded_schema_compiles_and_accepts_a_minimal_sheet() {
        let violations = check_json(MINIMAL).expect("the embedded schema must compile");
        assert!(
            violations.is_empty(),
            "a minimal sheet must pass: {}",
            report(&violations)
        );
    }

    #[test]
    fn a_wrong_schema_version_is_reported_at_its_pointer() {
        let corrupted = MINIMAL.replace("\"schema_version\": 3", "\"schema_version\": 99");
        let violations = check_json(&corrupted).expect("the embedded schema must compile");
        let pointers: Vec<&str> = violations.iter().map(|v| v.pointer.as_str()).collect();
        assert!(
            pointers.contains(&"/schema_version"),
            "{}",
            report(&violations)
        );
        let keywords: Vec<&str> = violations.iter().map(|v| v.keyword.as_str()).collect();
        assert!(keywords.contains(&"const"), "{}", report(&violations));
    }

    #[test]
    fn a_missing_required_field_is_reported_at_its_pointer() {
        let corrupted = MINIMAL.replace("\"tier\": \"prime\",", "");
        let violations = check_json(&corrupted).expect("the embedded schema must compile");
        assert!(
            violations
                .iter()
                .any(|v| v.pointer == "/providers/anthropic" && v.keyword == "required"),
            "{}",
            report(&violations)
        );
    }

    #[test]
    fn a_model_entry_with_a_bad_kind_is_reported_at_its_index() {
        let corrupted = MINIMAL.replace(
            "\"models\": []",
            r#""models": [{
          "id": "m1",
          "display_name": "M1",
          "family": "m",
          "variant_of": null,
          "variant": null,
          "languages": [],
          "kind": "telepathy",
          "released_at": null,
          "context_window": null,
          "max_output": null,
          "input": { "text": true, "image": false, "audio": false, "video": false, "pdf": false },
          "output": { "text": true },
          "batch": false,
          "citations": false,
          "code_execution": false,
          "structured_outputs": false,
          "tool_calling": false,
          "thinking": { "supported": false, "enabled": false, "adaptive": false },
          "effort_levels": [],
          "default_effort": null,
          "pricing": null,
          "deprecation": null
        }]"#,
        );
        let violations = check_json(&corrupted).expect("the embedded schema must compile");
        assert!(
            violations
                .iter()
                .any(|v| v.pointer == "/providers/anthropic/models/0/kind"),
            "{}",
            report(&violations)
        );
    }

    #[test]
    fn a_non_json_document_is_not_a_schema_verdict() {
        let error = check_json("this is not a sheet").expect_err("non-JSON must be its own error");
        assert!(error.to_string().contains("not valid JSON"), "{error}");
    }

    #[test]
    fn the_report_renders_one_line_per_violation() {
        let corrupted = MINIMAL.replace("\"schema_version\": 3", "\"schema_version\": 99");
        let violations = check_json(&corrupted).expect("the embedded schema must compile");
        let text = report(&violations);
        assert_eq!(text.lines().count(), violations.len(), "{text}");
        assert!(text.contains("/schema_version"), "{text}");
    }
}
