//! Sheet-building binary: a thin `main` over the `runvil-cloud-providers`
//! library, compiled and run by the aggregation workflow and runnable
//! locally for testing and sheet building.
//!
//! Reads each provider's API key from the environment variable named by
//! its descriptor (after loading operator secrets from
//! `~/.runvil/cloud-provider-secrets.env` when present), downloads the previous release's `models.json` when
//! `MODELS_SHEET_PREVIOUS_URL` is set (an unset URL or an HTTP 404 means
//! first run: the build proceeds with no previous sheet; any other
//! download failure is fatal, since silently losing history would demote
//! every slice to `unavailable`), and writes the merged sheet as
//! pretty-printed JSON to the output path named by the first argument,
//! defaulting to `~/.runvil/cloud-provider-models.json`.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use runvil_cloud_providers::Sheet;

/// Environment variable holding the previous release's sheet URL.
const PREVIOUS_SHEET_URL_ENV: &str = "MODELS_SHEET_PREVIOUS_URL";

/// The sheet's default output filename.
const DEFAULT_OUTPUT_NAME: &str = "cloud-provider-models.json";

/// The flag that checks an existing sheet instead of building one.
const VALIDATE_FLAG: &str = "--validate";

/// The flag that reports models missing key metadata fields in an existing sheet.
const GAPS_FLAG: &str = "--gaps";

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // `--validate` and `--gaps` run first and write nothing, so inspecting a
    // published sheet never builds one and never queries a provider.
    if args.first().is_some_and(|arg| arg == VALIDATE_FLAG) {
        return validate_path(args.get(1).map(String::as_str));
    }
    if args.first().is_some_and(|arg| arg == GAPS_FLAG) {
        return gaps_path(args.get(1).map(String::as_str));
    }
    load_secrets();
    match run(args.first().map(String::as_str)).await {
        Ok(path) => {
            eprintln!("shared-cloud-providers: wrote {path}");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("shared-cloud-providers: {err}");
            ExitCode::FAILURE
        }
    }
}

/// Checks the sheet at `path` against the embedded schema, printing the
/// outcome and returning the exit code.
///
/// No argument means the default output path, resolved without creating
/// anything: a check must not make a profile directory as a side effect.
/// A check that names no path and finds no home fails rather than guessing.
fn validate_path(path: Option<&str>) -> ExitCode {
    let path = path.map_or_else(default_output_path, str::to_owned);
    let json = match std::fs::read_to_string(&path) {
        Ok(json) => json,
        Err(err) => {
            eprintln!("shared-cloud-providers: {path}: unreadable: {err}");
            return ExitCode::FAILURE;
        }
    };
    match runvil_cloud_providers::validate::check_json(&json) {
        Ok(violations) if violations.is_empty() => {
            eprintln!("shared-cloud-providers: {path}: valid");
            ExitCode::SUCCESS
        }
        Ok(violations) => {
            eprintln!(
                "shared-cloud-providers: {path}: invalid, {} violation(s):\n{}",
                violations.len(),
                runvil_cloud_providers::validate::report(&violations)
            );
            ExitCode::FAILURE
        }
        Err(err) => {
            eprintln!("shared-cloud-providers: {path}: {err}");
            ExitCode::FAILURE
        }
    }
}

/// Prints a JSON list of models missing key metadata fields in the sheet at `path`.
fn gaps_path(path: Option<&str>) -> ExitCode {
    let path = path.map_or_else(default_output_path, str::to_owned);
    let json = match std::fs::read_to_string(&path) {
        Ok(json) => json,
        Err(err) => {
            eprintln!("shared-cloud-providers: {path}: unreadable: {err}");
            return ExitCode::FAILURE;
        }
    };
    let sheet: Sheet = match serde_json::from_str(&json) {
        Ok(sheet) => sheet,
        Err(err) => {
            eprintln!("shared-cloud-providers: {path}: invalid sheet JSON: {err}");
            return ExitCode::FAILURE;
        }
    };
    let gaps = runvil_cloud_providers::gaps::find_gaps(&sheet);
    match serde_json::to_string_pretty(&gaps) {
        Ok(rendered) => {
            println!("{rendered}");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("shared-cloud-providers: failed to serialize gaps: {err}");
            ExitCode::FAILURE
        }
    }
}

/// The default output path as a string, without creating the directory:
/// the same resolution [`default_output`] performs, minus its side effect.
fn default_output_path() -> String {
    home_dir().map_or_else(
        || DEFAULT_OUTPUT_NAME.to_owned(),
        |home| {
            home.join(".runvil")
                .join(DEFAULT_OUTPUT_NAME)
                .to_string_lossy()
                .into_owned()
        },
    )
}

/// Resolves the operator's home directory (`USERPROFILE` on Windows,
/// `HOME` otherwise) directly so this thin sheet-building binary stays
/// self-contained.
fn home_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    let home = std::env::var_os("USERPROFILE");
    #[cfg(not(windows))]
    let home = std::env::var_os("HOME");
    home.filter(|home| !home.is_empty()).map(PathBuf::from)
}

/// Loads operator secrets from `<home>/.runvil/cloud-provider-secrets.env`,
/// overriding the process environment so local runs read keys from the file.
///
/// A missing file or unresolvable home produces a stderr note and a
/// malformed file a stderr warning; the run continues with the
/// environment either way.
fn load_secrets() {
    let Some(home) = home_dir() else {
        eprintln!(
            "shared-cloud-providers: note: home directory unresolved; skipping the secrets file"
        );
        return;
    };
    let path = home.join(".runvil").join("cloud-provider-secrets.env");
    match dotenvy::from_path_override(&path) {
        Ok(()) => {}
        Err(dotenvy::Error::Io(err)) if err.kind() == std::io::ErrorKind::NotFound => {
            eprintln!(
                "shared-cloud-providers: note: no secrets file at {}; using the environment",
                path.display()
            );
        }
        Err(err) => {
            eprintln!(
                "shared-cloud-providers: warning: secrets file at {} not loaded: {err}",
                path.display()
            );
        }
    }
}

/// The default output path: `cloud-provider-models.json` in the profile
/// directory `<home>/.runvil`, created when absent. An unresolvable
/// home or an uncreatable profile directory falls back to the current
/// directory with a stderr note.
fn default_output() -> String {
    let Some(home) = home_dir() else {
        eprintln!(
            "shared-cloud-providers: note: home directory unresolved; writing ./{DEFAULT_OUTPUT_NAME}"
        );
        return DEFAULT_OUTPUT_NAME.to_owned();
    };
    let dir = home.join(".runvil");
    if let Err(err) = std::fs::create_dir_all(&dir) {
        eprintln!(
            "shared-cloud-providers: warning: profile directory {} not created: {err}; writing ./{DEFAULT_OUTPUT_NAME}",
            dir.display()
        );
        return DEFAULT_OUTPUT_NAME.to_owned();
    }
    dir.join(DEFAULT_OUTPUT_NAME).to_string_lossy().into_owned()
}

/// Builds the sheet, validates it, and only then writes it, returning the
/// path. A sheet that violates the schema is never written: the publish
/// step overwrites one stable URL, so a bad document must not reach it, and
/// a file that was never written cannot be seen by change detection.
async fn run(output: Option<&str>) -> Result<String, Box<dyn std::error::Error>> {
    let output = output.map_or_else(default_output, str::to_owned);
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(120))
        .build()?;
    let url = std::env::var(PREVIOUS_SHEET_URL_ENV).ok();
    let previous = match previous_sheet(&client, url.as_deref()).await? {
        PreviousSheet::FirstRun => None,
        PreviousSheet::Fetched(sheet) => Some(sheet),
    };
    let keys = |provider: &runvil_cloud_providers::Provider| {
        provider
            .key_env
            .and_then(|key_env| std::env::var(key_env).ok())
    };
    let sheet = runvil_cloud_providers::build_sheet(&client, previous, &keys).await;
    let mut json = serde_json::to_string_pretty(&sheet)?;
    json.push('\n');
    let violations = runvil_cloud_providers::validate::check_json(&json)?;
    if !violations.is_empty() {
        return Err(format!(
            "the built sheet violates the schema ({} violation(s)); nothing was written:\n{}",
            violations.len(),
            runvil_cloud_providers::validate::report(&violations)
        )
        .into());
    }
    std::fs::write(&output, json)?;
    Ok(output)
}

/// The outcome of resolving the previous release's sheet.
enum PreviousSheet {
    /// No URL configured, or the release does not exist yet (HTTP 404):
    /// build without history.
    FirstRun,
    /// The previous release's sheet, fetched and parsed.
    Fetched(Sheet),
}

/// Resolves the previous release's sheet. An unset URL, an HTTP 404, or a
/// prior schema version all mean a clean-slate build without history; any
/// other failure - transport error, non-404 non-success status, unparseable
/// body - is fatal, since silently losing history would demote every slice
/// to `unavailable`.
async fn previous_sheet(
    client: &reqwest::Client,
    url: Option<&str>,
) -> Result<PreviousSheet, Box<dyn std::error::Error>> {
    let Some(url) = url.filter(|url| !url.is_empty()) else {
        return Ok(PreviousSheet::FirstRun);
    };
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|err| format!("previous sheet at {url}: {err}"))?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        eprintln!(
            "shared-cloud-providers: no previous release at {url} (HTTP 404); building without history"
        );
        return Ok(PreviousSheet::FirstRun);
    }
    let body = response
        .error_for_status()
        .map_err(|err| format!("previous sheet at {url}: {err}"))?
        .text()
        .await
        .map_err(|err| format!("previous sheet at {url}: {err}"))?;
    let raw: serde_json::Value =
        serde_json::from_str(&body).map_err(|err| format!("previous sheet at {url}: {err}"))?;
    if let Some(version) = raw
        .get("schema_version")
        .and_then(serde_json::Value::as_u64)
        && version < u64::from(runvil_cloud_providers::ACCEPTED_SHEET_SCHEMA_VERSION)
    {
        eprintln!(
            "shared-cloud-providers: previous sheet at {url} uses schema_version {version} (< {}); building fresh without history",
            runvil_cloud_providers::ACCEPTED_SHEET_SCHEMA_VERSION
        );
        return Ok(PreviousSheet::FirstRun);
    }
    let sheet: Sheet =
        serde_json::from_value(raw).map_err(|err| format!("previous sheet at {url}: {err}"))?;
    Ok(PreviousSheet::Fetched(sheet))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Serves one HTTP response with the given `status` and `body`,
    /// returning the URL to request.
    fn serve_once(status: &'static str, body: &'static str) -> String {
        use std::io::{Read as _, Write as _};

        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind fixture server");
        let addr = listener.local_addr().expect("fixture server addr");
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept fixture client");
            // Read the request first: replying before the client finishes
            // sending is an HTTP protocol error. A short read timeout bounds
            // the capture without a sleep; once the client awaits the
            // response, the next read simply times out.
            let _ = stream.set_read_timeout(Some(std::time::Duration::from_millis(200)));
            let mut buf = [0_u8; 4096];
            loop {
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {}
                }
            }
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream
                .write_all(response.as_bytes())
                .expect("write fixture response");
        });
        format!("http://{addr}/models.json")
    }

    #[tokio::test]
    async fn previous_sheet_without_url_is_first_run() {
        let client = reqwest::Client::new();
        let outcome = previous_sheet(&client, None)
            .await
            .expect("an unset URL is not an error");
        assert!(
            matches!(outcome, PreviousSheet::FirstRun),
            "an unset URL must mean first run"
        );
        let outcome = previous_sheet(&client, Some(""))
            .await
            .expect("an empty URL is not an error");
        assert!(
            matches!(outcome, PreviousSheet::FirstRun),
            "an empty URL must mean first run"
        );
    }

    #[tokio::test]
    async fn previous_sheet_treats_404_as_first_run() {
        let url = serve_once("404 Not Found", "not found");
        let client = reqwest::Client::new();
        let outcome = previous_sheet(&client, Some(&url))
            .await
            .expect("a 404 previous release is not an error");
        assert!(
            matches!(outcome, PreviousSheet::FirstRun),
            "a 404 must mean first run: the release does not exist yet"
        );
    }

    #[tokio::test]
    async fn previous_sheet_treats_older_schema_version_as_first_run() {
        let url = serve_once(
            "200 OK",
            r#"{"schema_version":2,"generated_at":"2026-12-21T00:00:00Z","providers":{}}"#,
        );
        let client = reqwest::Client::new();
        let outcome = previous_sheet(&client, Some(&url))
            .await
            .expect("an older schema version must trigger a clean rebuild, not fail");
        assert!(
            matches!(outcome, PreviousSheet::FirstRun),
            "an older schema version must mean clean-slate first run"
        );
    }

    #[tokio::test]
    async fn previous_sheet_propagates_transport_error() {
        let client = reqwest::Client::new();
        let result = previous_sheet(&client, Some("http://127.0.0.1:1/models.json")).await;
        let Err(err) = result else {
            panic!("an unreachable previous-sheet URL must be fatal");
        };
        assert!(
            err.to_string().contains("http://127.0.0.1:1/models.json"),
            "the error must name the URL: {err}"
        );
    }

    #[tokio::test]
    async fn previous_sheet_propagates_500() {
        let url = serve_once("500 Internal Server Error", "boom");
        let client = reqwest::Client::new();
        let result = previous_sheet(&client, Some(&url)).await;
        let Err(err) = result else {
            panic!("a 500 previous-sheet response must be fatal");
        };
        assert!(
            err.to_string().contains(url.as_str()),
            "the error must name the URL: {err}"
        );
        assert!(
            err.to_string().contains("500"),
            "the error must include the transport cause from the source chain: {err}"
        );
    }

    #[tokio::test]
    async fn previous_sheet_propagates_unparseable_200() {
        let url = serve_once("200 OK", "this is not a sheet");
        let client = reqwest::Client::new();
        let result = previous_sheet(&client, Some(&url)).await;
        let Err(err) = result else {
            panic!("a 200 with an unparseable body must be fatal");
        };
        assert!(
            err.to_string().contains(url.as_str()),
            "the error must name the URL: {err}"
        );
    }
}
