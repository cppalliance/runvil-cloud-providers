//! Override schema drift check and checked-in `overrides/*.json` validation.
//!
//! `BLESS_SCHEMA=1 cargo test --test override_schema` rewrites
//! `schema/override.schema.json`.

use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::PathBuf;

use runvil_cloud_providers::overrides::{BUNDLED_PROVIDERS, OverrideSource, ProviderOverrides};
use runvil_cloud_providers::providers;
use serde_json::Value;

/// Command that rewrites `schema/override.schema.json`.
const REGENERATE: &str = "BLESS_SCHEMA=1 cargo test --test override_schema";

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn schema_path() -> PathBuf {
    repo_root().join("schema").join("override.schema.json")
}

fn overrides_dir() -> PathBuf {
    repo_root().join("overrides")
}

fn canonical(value: &Value) -> Value {
    match value {
        Value::Object(object) => {
            let mut keys: Vec<&String> = object.keys().collect();
            keys.sort();
            Value::Object(
                keys.into_iter()
                    .map(|key| (key.clone(), canonical(&object[key])))
                    .collect(),
            )
        }
        Value::Array(items) => Value::Array(items.iter().map(canonical).collect()),
        scalar => scalar.clone(),
    }
}

fn render(schema: &Value) -> String {
    let mut value = canonical(schema);
    if let Value::Object(object) = &mut value {
        object.remove("$schema");
    }
    let mut text = serde_json::to_string_pretty(&value)
        .unwrap_or_else(|error| panic!("the derived override schema must serialize: {error}"));
    text.push('\n');
    text
}

#[test]
fn the_committed_override_schema_matches_the_derived_one() {
    let derived_text = render(&schemars::schema_for!(ProviderOverrides).to_value());
    let path = schema_path();
    let bless = env::var_os("BLESS_SCHEMA").is_some();
    let committed_text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            assert!(
                bless,
                "{} is missing; write it with: {REGENERATE}",
                path.display()
            );
            fs::write(&path, &derived_text)
                .unwrap_or_else(|error| panic!("{}: unwritable: {error}", path.display()));
            return;
        }
        Err(error) => panic!("{}: unreadable: {error}", path.display()),
    };
    if committed_text == derived_text {
        return;
    }
    if bless {
        fs::write(&path, &derived_text)
            .unwrap_or_else(|error| panic!("{}: unwritable: {error}", path.display()));
        return;
    }
    panic!(
        "{} is stale: it does not match the schema derived from ProviderOverrides.\n\
         Rewrite it with: {REGENERATE}",
        path.display()
    );
}

#[test]
fn every_override_file_on_disk_is_valid_registered_and_bundled() {
    let schema_value = schemars::schema_for!(ProviderOverrides).to_value();
    let validator = jsonschema::validator_for(&schema_value)
        .unwrap_or_else(|error| panic!("override schema must compile: {error}"));

    let known_providers: BTreeSet<&str> = providers().iter().map(|p| p.name).collect();
    let bundled: BTreeSet<&str> = BUNDLED_PROVIDERS.iter().copied().collect();
    let mut seen_on_disk = BTreeSet::new();

    let dir = overrides_dir();
    let entries = fs::read_dir(&dir)
        .unwrap_or_else(|error| panic!("{} must be readable: {error}", dir.display()));
    for entry in entries {
        let entry = entry.unwrap_or_else(|error| panic!("read_dir entry failed: {error}"));
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_else(|| panic!("{} must have a UTF-8 file stem", path.display()))
            .to_owned();
        assert!(
            known_providers.contains(stem.as_str()),
            "override file `{stem}.json` does not match any registered provider"
        );
        assert!(
            bundled.contains(stem.as_str()),
            "override file `{stem}.json` must be registered in overrides::BUNDLED_PROVIDERS and overrides::bundled_json"
        );

        let text = fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: unreadable: {error}", path.display()));
        let instance: Value = serde_json::from_str(&text)
            .unwrap_or_else(|error| panic!("{}: invalid JSON: {error}", path.display()));
        let errors: Vec<String> = validator
            .iter_errors(&instance)
            .map(|err| format!("{}: {}", err.instance_path(), err))
            .collect();
        assert!(
            errors.is_empty(),
            "{} violated override.schema.json:\n{}",
            path.display(),
            errors.join("\n")
        );

        let parsed: ProviderOverrides = serde_json::from_str(&text)
            .unwrap_or_else(|error| panic!("{}: failed serde parse: {error}", path.display()));
        assert!(
            !parsed.0.is_empty(),
            "{} must contain at least one model override",
            path.display()
        );
        for (model_id, patch) in &parsed.0 {
            assert!(
                patch.has_metadata(),
                "{stem}/{model_id}: override must set at least one metadata field"
            );
            if patch.provenance.source == OverrideSource::Researched {
                assert!(
                    !patch.provenance.urls.is_empty(),
                    "{stem}/{model_id}: researched override must cite at least one source URL"
                );
            }
            for url in &patch.provenance.urls {
                assert!(
                    url.starts_with("https://") || url.starts_with("http://"),
                    "{stem}/{model_id}: provenance URL must use http(s): {url}"
                );
            }
        }
        seen_on_disk.insert(stem);
    }

    for &provider in BUNDLED_PROVIDERS {
        assert!(
            seen_on_disk.contains(provider),
            "bundled provider `{provider}` has no matching `overrides/{provider}.json` on disk"
        );
    }
}
