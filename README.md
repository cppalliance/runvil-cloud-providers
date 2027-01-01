# runvil-cloud-providers

[![models workflow](https://github.com/cppalliance/runvil-cloud-providers/actions/workflows/models.yml/badge.svg)](https://github.com/cppalliance/runvil-cloud-providers/actions/workflows/models.yml)
[![models release](https://img.shields.io/github/v/release/cppalliance/runvil-cloud-providers?display_name=tag&label=models)](https://github.com/cppalliance/runvil-cloud-providers/releases/tag/models)
[![download cloud-provider-models.json](https://img.shields.io/badge/download-cloud--provider--models.json-blue)](https://github.com/cppalliance/runvil-cloud-providers/releases/download/models/cloud-provider-models.json)

This repository publishes the Runvil cloud-provider model sheet as a rolling GitHub release. The sheet always lives at one stable URL:

```
https://github.com/cppalliance/runvil-cloud-providers/releases/download/models/cloud-provider-models.json
```

## What the sheet is

`cloud-provider-models.json` is a schema-validated catalog of the models offered by 23 remote AI cloud providers. It is a JSON envelope (`schema_version: 3`, validated against `schema/sheet.schema.json`) with a `generated_at` timestamp and a `providers` map keyed by provider slug, where each entry carries the provider's descriptor metadata, freshness status, and normalized model list.

## Why Runvil downloads it

Runvil fetches this file so provider menus, capability checks, token budgets, and reasoning controls reflect what each cloud service offers right now without shipping a new build for every model launch. The fetch is an anonymous GET of a static public file: nothing is uploaded, no request identifies the user, and the sheet contains no API keys or account data.

## Metadata collected

Every model entry (`ModelEntry` in `crates/runvil-cloud-providers/src/sheet_types.rs`) distinguishes unknown metadata (`null`) from confirmed unsupported (`false`) across all modality and capability flags:

- **Identity and taxonomy:** `id`, `display_name` (synthesized cleanly for IDs-only providers and normalized for noisy wire prefixes/dates), `description`, `family`, `variant_of`, `variant`, `aliases`, `languages`, `kind` (`chat`, `embedding`, `classifier`, `speech`, `transcription`, `image`, `video`), `released_at`
- **Token limits:** `context_window`, `max_output`
- **Input and output modalities:** `input` (`text`, `image`, `audio`, `video`, `pdf`) and `output` (`text`, `image`, `audio`, `video`, `embedding`, `file`) - every field `true`, `false`, or `null` when unknown - plus `voices`
- **Capabilities and sampling:** `batch`, `citations`, `code_execution`, `structured_outputs`, `tool_calling`, `parallel_tool_calls`, `supported_parameters`, `default_temperature`, `max_temperature`
- **Reasoning and runtime controls (aligned with `runvil-core`):** `thinking` (`supported`, `enabled`, `adaptive`), `thinking_mode` (`never`, `always`, `switchable`), `effort_levels`, `default_effort`, `controls` (`context_kind`, `max_input`, `default_max_tokens`, `default_thinking`, `thinking_on`, `budget_range`, `budget_below_max_tokens`, `effort_with_budget`, `effort_when_off`, `temperature`, `max_temperature`, `tools`), and `dialects` (per-dialect deltas such as `openai-responses` vs. Chat Completions)
- **Commercial and lifecycle:** `pricing` (`currency`, `prompt_per_mtok`, `completion_per_mtok`, `cache_read_per_mtok`, `cache_write_per_mtok`), `deprecation` (`status`, `date`, `replacement`)

## Provider API coverage

Each provider normalizer captures everything its listing endpoint returns. Fields omitted by an endpoint stay `null` or empty until supplied by a reviewed entry in `overrides/<provider>.json`.

| Provider | Tier | Auth | Fields returned directly by the provider API | Overrides file |
| --- | --- | --- | --- | --- |
| `anthropic` | Prime | `ANTHROPIC_API_KEY` | `display_name`, `released_at`, `context_window`, `max_output`, `images`, `pdf_input`, `batch`, `citations`, `code_execution`, `structured_outputs`, `thinking`, `effort_levels` (plus curated `tool_calling`) | `overrides/anthropic.json` |
| `azure_speech` | Subprime | `AZURE_SPEECH_KEY` + `AZURE_SPEECH_REGION` | `display_name`, `description`, `languages`, `kind` (`transcription`), `released_at`, `deprecation` | - |
| `baidu` | Subprime | `BAIDU_API_KEY` | `kind`, `released_at`, `context_window`, `max_output`, `images`, `pdf_input`, `video_input`, `audio_input`, `output_modalities`, `pricing` (CNY) | - |
| `bedrock` | Subprime | `AWS_ACCESS_KEY_ID` + `AWS_SECRET_ACCESS_KEY` (+ `AWS_REGION`) | `display_name`, `kind`, `images`, `pdf_input`, `video_input`, `audio_input`, `output_modalities`, `deprecation` | - |
| `cohere` | Subprime | `COHERE_API_KEY` | `kind`, `context_window`, `images`, `tool_calling`, `structured_outputs`, `deprecation` | `overrides/cohere.json` |
| `deepgram` | Prime | `DEEPGRAM_API_KEY` | `display_name`, `kind` (`transcription`/`speech`), `batch`, `languages` | - |
| `deepseek` | Prime | `DEEPSEEK_API_KEY` | IDs-only (`id`, `released_at`) | `overrides/deepseek.json` |
| `elevenlabs` | Prime | `ELEVENLABS_API_KEY` | `display_name`, `description`, `kind` (`speech`/`transcription`), `languages` | - |
| `foundry` | Subprime | Keyless | `display_name`, `description`, `kind`, `released_at`, `context_window`, `max_output`, `images`, `pdf_input`, `video_input`, `audio_input`, `output_modalities`, `tool_calling`, `thinking.supported`, `languages`, `deprecation` | - |
| `gemini` | Prime | `GEMINI_API_KEY` | `display_name`, `description`, `kind`, `context_window`, `max_output`, `default_temperature`, `max_temperature`, `batch`, `tool_calling`, `thinking.supported` | `overrides/gemini.json` |
| `groq` | Subprime | `GROQ_API_KEY` | IDs-only (`id`, `released_at`, name-inferred `kind`) | `overrides/groq.json` |
| `leonardo` | Subprime | `LEONARDO_API_KEY` | `display_name`, `description`, `kind` (`image`) | - |
| `meta` | Prime | `META_API_KEY` | IDs-only (`id`, `released_at`) | - |
| `minimax` | Subprime | `MINIMAX_API_KEY` | IDs-only (`id`, `released_at`) | `overrides/minimax.json` |
| `mistral` | Subprime | `MISTRAL_API_KEY` | `display_name`, `description`, `aliases`, `released_at`, `context_window`, `default_temperature`, `tool_calling`, `images`, `deprecation` | `overrides/mistral.json` |
| `moonshot` | Prime | `MOONSHOT_API_KEY` | `released_at`, `context_window`, `images`, `video_input`, `thinking.supported` | `overrides/moonshot.json` |
| `nvidia` | Subprime | Keyless | IDs-only (`id`) | - |
| `openai` | Prime | `OPENAI_API_KEY` | IDs-only (`id`, `released_at`, name-inferred `kind`) | `overrides/openai.json` |
| `openrouter` | Aggregator | Keyless | `display_name`, `description`, `kind`, `released_at`, `context_window`, `max_output`, `images`, `pdf_input`, `video_input`, `audio_input`, `output_modalities`, `voices`, `supported_parameters`, `default_temperature`, `tool_calling`, `structured_outputs`, `thinking.supported`, `pricing` (with cache read/write), `deprecation` | `overrides/openrouter.json` |
| `qwen` | Prime | `DASHSCOPE_API_KEY` | IDs-only (`id`, `released_at`, name-inferred `kind`) | `overrides/qwen.json` |
| `soniox` | Subprime | `SONIOX_API_KEY` | `display_name`, `aliases`, `kind` (`transcription`), `languages` | - |
| `stepfun` | Subprime | `STEPFUN_API_KEY` | IDs-only (`id`, `released_at`) | `overrides/stepfun.json` |
| `xai` | Prime | `XAI_API_KEY` | `aliases`, `released_at`, `context_window`, `pricing` (USD) | `overrides/xai.json` |

## Manual overrides and web-research workflow

Sparse provider endpoints omit permanent facts (context windows, effort levels, temperature/tool restrictions, dialect differences). Those facts live in per-provider JSON files under `overrides/<provider>.json`, validated against `schema/override.schema.json` on every CI build:

1. **Human overrides (`overrides/<provider>.json`):** Each file maps exact model `id` strings to partial override objects plus a required `provenance` block (`source`: `"manual"` or `"researched"`, `reviewed_at`: `YYYY-MM-DD`, `urls`, optional `note`). Omitted fields preserve whatever the provider API reported. Overrides for retired models stay safely in git without injecting unlisted IDs into live slices.
2. **Find missing metadata (`--gaps`):** Inspect a built or downloaded sheet for models missing key fields:
   ```
   cargo run -p runvil-cloud-providers -- --gaps path/to/cloud-provider-models.json
   ```
3. **Draft an override with the Runvil research prompt (`prompts/research-model.md`):** Run the bundled Runvil 0.3.0 prompt to search vendor docs, pricing pages, and developer reports and produce a validated JSON snippet plus a PR summary:
   ```
   runvil prompts/research-model.md --input '{"provider":"openai","model":"gpt-5.4"}'
   ```
   The prompt validates its proposed JSON inside Lua before returning so typos, invalid enums, or missing provenance URLs are caught before you open a PR against `overrides/<provider>.json`.
4. **Verify locally:**
   ```
   cargo test --locked --workspace
   ```
   `tests/override_schema.rs` verifies every `overrides/*.json` file against `schema/override.schema.json`, checks that every file matches a registered provider and is bundled into `src/overrides.rs`, and enforces provenance URLs on `researched` entries.

## How the sheet is built and published

Once a week (Monday 12:00 UTC), whenever a reviewed PR changes `overrides/**` on `master`, or on manual workflow dispatch, `.github/workflows/models.yml` builds `shared-cloud-providers` and runs it with the repository's GitHub secrets. The binary fetches every provider, applies checked-in overrides from `overrides/*.json`, validates the output against `schema/sheet.schema.json`, scans the rendered JSON to prove no `*_API_KEY` value leaked, compares `.providers | with_entries(.value |= .models)` against the previous rolling release, and overwrites the rolling `models` release asset in place when models changed.

A separate read-only `.github/workflows/enrich.yml` workflow runs without any publishing secrets or release-upload permissions to scan `--gaps` and publish a bounded batch of incomplete models as a workflow artifact and job summary for `overrides/**` enrichment PRs.
