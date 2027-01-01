# Runvil Cloud Providers

- Keep all Rust crates inside `crates/`.
- Keep local checks aligned with CI: if `cargo test`, `cargo clippy`, and `cargo fmt --check` pass locally, CI passes remotely.
- Fix warnings and surplus output at the source so tool output stays quiet and cheap.
- Keep every cloud provider in a single source file under `providers/` named after its provider slug; never split one provider across sibling files.
- Never commit plan files, scratch logs, or real API keys.
- Every crate has an `AGENTS.md` starting with `# <crate-name>` and one short paragraph (under 80 words) in plain, short sentences: one sentence stating its single responsibility, one stating what it refuses to own or depend on, and up to two on its most surprising constraints. Omit lists of files, types, counts, and dependencies, and do not repeat root rules.
- Every top-level content directory (`crates/`, `overrides/`, `prompts/`, `schema/`) has an `AGENTS.md` starting with `# <Directory>` and one short paragraph (under 80 words) stating what belongs there, what stays out, and why. Omit lists of files, types, and dependencies, and do not repeat root rules.
- A line stays in any `AGENTS.md` only if it is non-obvious, stale-proof (names no files, symbols, counts, or dependency lists), at the right level, and actionable.

## Principles

- Preserve unknown (`null`) vs. confirmed unsupported (`false`) across wire normalization; never guess omitted provider metadata.
- Keep publishing deterministic: inference and open-web research run only in prompts that propose pull requests against `overrides/`, never with publishing secrets or release write permissions.
- Align sheet runtime controls and dialect vocabulary directly with `runvil-core` so downstream consumers need no translation layer.
- Ship behavior and schema changes with tests and regenerated schemas in the same change.
