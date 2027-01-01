//! The data workflow stays pointed at the rolling `models` tag.

/// The workflow that publishes the sheet.
const MODELS_WORKFLOW: &str = include_str!("../../../.github/workflows/models.yml");

/// The isolated PR-opening enrichment workflow.
const ENRICH_WORKFLOW: &str = include_str!("../../../.github/workflows/enrich.yml");

/// The rolling tag both the publish step and the previous-sheet download
/// address.
const ROLLING_RELEASE_URL: &str =
    "https://github.com/cppalliance/runvil-cloud-providers/releases/download/models";

#[test]
fn the_data_workflow_reads_the_rolling_tag_for_both_urls() {
    assert!(
        MODELS_WORKFLOW.contains(&format!(
            "MODELS_SHEET_PREVIOUS_URL: {ROLLING_RELEASE_URL}/cloud-provider-models.json"
        )),
        "the previous-sheet URL must address the rolling `models` tag"
    );
    assert!(
        MODELS_WORKFLOW.contains(&format!("{ROLLING_RELEASE_URL}/cloud-provider-models.json")),
        "the publish step must address the rolling `models` tag"
    );
    // Two places name the release: the previous-sheet env and the
    // change-detection download. The publish step uploads a local file by
    // name into the same tag, so a third URL there would be a different
    // shape of address, not a second one.
    assert_eq!(
        MODELS_WORKFLOW
            .matches("releases/download/models/cloud-provider-models.json")
            .count(),
        2,
        "the previous-sheet env and the change-detection download are the \
         two places the asset URL is written"
    );
    assert!(
        MODELS_WORKFLOW.contains("gh release upload models \"$SHEET\""),
        "the publish step must upload into the rolling `models` tag"
    );
    assert!(
        MODELS_WORKFLOW.contains("gzip -9 -n -k -f \"$sheet\""),
        "the build step must produce a deterministic gzipped sheet alongside the JSON"
    );
    assert!(
        MODELS_WORKFLOW.contains("gh release upload models \"$SHEET\" \"$SHEET.gz\""),
        "the publish step must upload both cloud-provider-models.json and .json.gz"
    );
    assert!(
        MODELS_WORKFLOW.contains("\"${url}.gz\""),
        "change detection must force publication when the .json.gz asset is missing"
    );
}

#[test]
fn the_enrichment_workflow_is_isolated_from_publishing_secrets_and_releases() {
    for forbidden in [
        "ANTHROPIC_API_KEY",
        "COHERE_API_KEY",
        "DASHSCOPE_API_KEY",
        "DEEPGRAM_API_KEY",
        "DEEPSEEK_API_KEY",
        "ELEVENLABS_API_KEY",
        "GEMINI_API_KEY",
        "GROQ_API_KEY",
        "META_API_KEY",
        "MINIMAX_API_KEY",
        "MISTRAL_API_KEY",
        "MOONSHOT_API_KEY",
        "OPENAI_API_KEY",
        "STEPFUN_API_KEY",
        "XAI_API_KEY",
        "gh release upload",
        "gh release create",
    ] {
        assert!(
            !ENRICH_WORKFLOW.contains(forbidden),
            "enrich.yml must never reference `{forbidden}`"
        );
    }
    assert!(
        ENRICH_WORKFLOW.contains("contents: read"),
        "enrich.yml must stay read-only until an automated researcher step is wired in"
    );
    assert!(
        ENRICH_WORKFLOW.contains("--gaps"),
        "enrich.yml must target incomplete entries via --gaps"
    );
}
