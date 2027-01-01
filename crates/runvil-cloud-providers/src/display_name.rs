//! Pure, deterministic model display-name synthesis and wire-name cleanup.
//!
//! Used by IDs-only providers (and as fallback when an optional wire display
//! name is absent) so every catalog entry has a clean human label without
//! guessing capabilities.

use crate::taxonomy::{
    SnapshotStyle, is_version_token_o, sku_suffix, strip_snapshot, vendor_prefix,
};

/// Synthesizes a human-friendly base display name from a provider slug and
/// raw model `id`.
#[must_use]
pub(crate) fn synthesize(provider: &str, id: &str) -> String {
    let trimmed = id.trim();
    if trimmed.is_empty() || is_uuid(trimmed) {
        return trimmed.to_owned();
    }

    // Strip leading `vendor/` prefix (e.g. `meta/llama-3.1-8b-instruct`) or
    // Bedrock's `vendor.` prefix (e.g. `amazon.nova-lite-v1:0`).
    let without_vendor = if let Some((_, rest)) = vendor_prefix(trimmed) {
        rest
    } else if provider == "bedrock"
        && let Some((_, rest)) = trimmed.split_once('.')
        && !rest.is_empty()
    {
        rest
    } else {
        trimmed
    };
    // Strip `:sku` suffix (e.g. `:free`, `:batch`).
    let without_sku = sku_suffix(without_vendor).map_or(without_vendor, |(base, _)| base);
    // Strip provider-appropriate snapshot date suffixes.
    let base = strip_date_suffix(provider, without_sku);

    format_tokens(base)
}

/// Strips redundant `"Vendor: "` prefixes from OpenRouter display names
/// (for example `"OpenAI: GPT-5.2"` -> `"GPT-5.2"`).
#[must_use]
pub(crate) fn clean_openrouter(name: &str) -> String {
    let trimmed = name.trim();
    if let Some((prefix, rest)) = trimmed.split_once(": ") {
        let rest = rest.trim();
        if !prefix.is_empty() && !rest.is_empty() && !prefix.contains('/') {
            return rest.to_owned();
        }
    }
    trimmed.to_owned()
}

/// Strips trailing ` YYYYMMDD` snapshot date suffixes from Azure Speech
/// display names (for example `"English (US) 20250601"` -> `"English (US)"`).
#[must_use]
pub(crate) fn clean_azure_speech(name: &str) -> String {
    let trimmed = name.trim();
    if let Some((head, tail)) = trimmed.rsplit_once(' ')
        && is_compact_date(tail)
        && !head.trim().is_empty()
    {
        return head.trim().to_owned();
    }
    trimmed.to_owned()
}

fn is_uuid(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 36
        && bytes[8] == b'-'
        && bytes[13] == b'-'
        && bytes[18] == b'-'
        && bytes[23] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(i, b)| matches!(i, 8 | 13 | 18 | 23) || b.is_ascii_hexdigit())
}

fn is_compact_date(token: &str) -> bool {
    if token.len() != 8 || !token.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let month: u32 = token[4..6].parse().unwrap_or(0);
    let day: u32 = token[6..8].parse().unwrap_or(0);
    (1..=12).contains(&month) && (1..=31).contains(&day)
}

fn strip_date_suffix<'a>(provider: &str, id: &'a str) -> &'a str {
    let styles: &[SnapshotStyle] = match provider {
        "anthropic" => &[SnapshotStyle::CompactDate],
        "mistral" => &[SnapshotStyle::YearMonth, SnapshotStyle::DashedDate],
        "cohere" | "gemini" => &[SnapshotStyle::MonthYear, SnapshotStyle::DashedDate],
        "xai" => &[SnapshotStyle::MonthDay, SnapshotStyle::DashedDate],
        _ => &[
            SnapshotStyle::DashedDate,
            SnapshotStyle::CompactDate,
            SnapshotStyle::MonthYear,
        ],
    };
    for &style in styles {
        if let Some((base, _)) = strip_snapshot(id, style) {
            return base;
        }
    }
    id
}

fn format_tokens(base: &str) -> String {
    let raw_tokens: Vec<&str> = base
        .split(['-', '_'])
        .filter(|token| !token.is_empty())
        .collect();
    if raw_tokens.is_empty() {
        return base.to_owned();
    }

    let mut out = String::new();
    let mut i = 0;
    while i < raw_tokens.len() {
        let token = raw_tokens[i];
        let lower = token.to_ascii_lowercase();

        // Join `gpt` + version token with a hyphen: `gpt-5.4` -> `GPT-5.4`.
        if lower == "gpt"
            && let Some(&next) = raw_tokens.get(i + 1)
            && is_version_token_o(next)
        {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str("GPT-");
            out.push_str(next);
            i += 2;
            continue;
        }

        // Join `dall` + `e` -> `DALL-E`.
        if lower == "dall"
            && raw_tokens
                .get(i + 1)
                .is_some_and(|next| next.eq_ignore_ascii_case("e"))
        {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str("DALL-E");
            i += 2;
            continue;
        }

        if !out.is_empty() {
            out.push(' ');
        }
        format_one(token, &lower, &mut out);
        i += 1;
    }
    out
}

fn format_one(token: &str, lower: &str, out: &mut String) {
    if let Some(special) = known_token(lower) {
        out.push_str(special);
        return;
    }
    if is_param_or_context_size(lower) {
        out.push_str(&token.to_ascii_uppercase());
        return;
    }
    if is_version_token_o(token) || is_short_series_code(lower) {
        out.push_str(&token.to_ascii_uppercase());
        return;
    }
    // Preserve `qwen3` -> `Qwen 3`, `qwen2.5` -> `Qwen 2.5`.
    if let Some(ver) = lower.strip_prefix("qwen")
        && !ver.is_empty()
        && is_version_token_o(ver)
    {
        out.push_str("Qwen ");
        out.push_str(ver);
        return;
    }
    title_case(token, out);
}

fn known_token(lower: &str) -> Option<&'static str> {
    match lower {
        "gpt" => Some("GPT"),
        "claude" => Some("Claude"),
        "gemini" => Some("Gemini"),
        "grok" => Some("Grok"),
        "deepseek" => Some("DeepSeek"),
        "llama" => Some("Llama"),
        "qwen" => Some("Qwen"),
        "qwq" => Some("QwQ"),
        "minimax" => Some("MiniMax"),
        "ernie" => Some("ERNIE"),
        "kimi" => Some("Kimi"),
        "command" => Some("Command"),
        "step" => Some("Step"),
        "mistral" => Some("Mistral"),
        "ministral" => Some("Ministral"),
        "codestral" => Some("Codestral"),
        "pixtral" => Some("Pixtral"),
        "magistral" => Some("Magistral"),
        "mixtral" => Some("Mixtral"),
        "devstral" => Some("Devstral"),
        "whisper" => Some("Whisper"),
        "sora" => Some("Sora"),
        "o1" => Some("o1"),
        "o3" => Some("o3"),
        "o4" => Some("o4"),
        "tts" => Some("TTS"),
        "stt" => Some("STT"),
        "asr" => Some("ASR"),
        "rt" => Some("RT"),
        "vl" => Some("VL"),
        "oss" => Some("OSS"),
        "hd" => Some("HD"),
        "it" => Some("IT"),
        "ai" => Some("AI"),
        "pro" => Some("Pro"),
        "flash" => Some("Flash"),
        "lite" => Some("Lite"),
        "mini" => Some("Mini"),
        "nano" => Some("Nano"),
        _ => None,
    }
}

fn is_param_or_context_size(lower: &str) -> bool {
    let bytes = lower.as_bytes();
    if bytes.len() < 2 {
        return false;
    }
    let last = *bytes.last().unwrap_or(&0);
    if !matches!(last, b'b' | b'k' | b'm') {
        return false;
    }
    let stem = &lower[..lower.len() - 1];
    let stem = stem.strip_prefix('a').unwrap_or(stem);
    !stem.is_empty()
        && stem.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        && stem.bytes().any(|b| b.is_ascii_digit())
}

fn is_short_series_code(lower: &str) -> bool {
    let mut chars = lower.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    let rest: &str = chars.as_str();
    first.is_ascii_alphabetic()
        && !rest.is_empty()
        && rest.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        && rest.bytes().any(|b| b.is_ascii_digit())
}

fn title_case(token: &str, out: &mut String) {
    let mut chars = token.chars();
    if let Some(first) = chars.next() {
        out.push(first.to_ascii_uppercase());
        for ch in chars {
            out.push(ch.to_ascii_lowercase());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthesizes_clean_names_across_ids_only_providers() {
        let cases = [
            ("openai", "gpt-5.4-2026-03-05", "GPT-5.4"),
            ("openai", "gpt-4o-mini", "GPT-4o Mini"),
            ("openai", "o3-mini", "o3 Mini"),
            ("openai", "dall-e-3", "DALL-E 3"),
            ("deepseek", "deepseek-chat", "DeepSeek Chat"),
            ("deepseek", "deepseek-r1", "DeepSeek R1"),
            ("xai", "grok-4.20-multi-agent-0309", "Grok 4.20 Multi Agent"),
            ("groq", "llama-3.3-70b-versatile", "Llama 3.3 70B Versatile"),
            ("qwen", "qwen3-max", "Qwen 3 Max"),
            (
                "qwen",
                "qwen2.5-vl-72b-instruct",
                "Qwen 2.5 VL 72B Instruct",
            ),
            ("meta", "llama-4-maverick", "Llama 4 Maverick"),
            ("minimax", "MiniMax-M3", "MiniMax M3"),
            ("stepfun", "step-3.7-flash", "Step 3.7 Flash"),
            (
                "nvidia",
                "meta/llama-3.1-8b-instruct",
                "Llama 3.1 8B Instruct",
            ),
            ("moonshot", "kimi-k2.5", "Kimi K2.5"),
            ("cohere", "command-a-03-2025", "Command A"),
            ("baidu", "ernie-5.0", "ERNIE 5.0"),
            ("gemini", "gemini-4-carbon", "Gemini 4 Carbon"),
            ("mistral", "mistral-small-2409", "Mistral Small"),
        ];
        for (provider, id, expected) in cases {
            assert_eq!(
                synthesize(provider, id),
                expected,
                "{provider}/{id} display name"
            );
        }
    }

    #[test]
    fn cleans_openrouter_vendor_prefixes_and_azure_speech_dates() {
        assert_eq!(clean_openrouter("OpenAI: GPT-5.2"), "GPT-5.2");
        assert_eq!(
            clean_openrouter("Google: Gemini 2.0 Flash"),
            "Gemini 2.0 Flash"
        );
        assert_eq!(clean_openrouter("Plain Model"), "Plain Model");

        assert_eq!(clean_azure_speech("English (US) 20250601"), "English (US)");
        assert_eq!(
            clean_azure_speech("Japanese (Japan) 20241001"),
            "Japanese (Japan)"
        );
        assert_eq!(clean_azure_speech("English (US)"), "English (US)");
    }
}
