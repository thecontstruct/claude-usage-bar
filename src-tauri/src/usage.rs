//! Usage data for one or more Claude accounts.
//!
//! Each account is a Claude Code config folder. The usage numbers come from
//! the same endpoint Claude Code's `/usage` screen uses. The access token is
//! read from the macOS Keychain with `/usr/bin/security`, held in memory only,
//! and never logged, written to disk, or passed to the web view.
//!
//! If the token is expired, Claude Code itself refreshes it (one quiet
//! `claude -p /usage` run). This module never refreshes tokens on its own.

use chrono::{DateTime, Datelike, Local, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";
const OAUTH_BETA: &str = "oauth-2025-04-20";
const USER_AGENT: &str = "claude-cli/2.1.335 (external, cli)";
const SESSION_MINUTES: i64 = 5 * 60;
const KEYCHAIN_TIMEOUT: Duration = Duration::from_secs(10);
const CLI_TIMEOUT: Duration = Duration::from_secs(20);
const HTTP_TIMEOUT: Duration = Duration::from_secs(15);

// ---------------------------------------------------------------------------
// Data sent to the popup
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Meter {
    pub percent: Option<i32>,
    pub reset_text: Option<String>,
    pub elapsed_percent: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScopedMeter {
    pub name: String,
    pub percent: i32,
    pub reset_text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Credits {
    pub spent_text: String,
    pub limit_text: String,
    pub percent: i32,
    pub reset_text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AccountUsage {
    pub id: String,
    pub label: String,
    pub name: String,
    pub subscription: Option<String>,
    /// "oauth", "cli" or "error"
    pub source: String,
    pub session: Option<Meter>,
    pub weekly: Option<Meter>,
    pub scoped: Vec<ScopedMeter>,
    pub credits: Option<Credits>,
    pub credits_note: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub accounts: Vec<AccountUsage>,
    pub updated_at: String,
}

impl AccountUsage {
    pub fn session_percent(&self) -> Option<i32> {
        if self.error.is_some() {
            return None;
        }
        self.session.as_ref().and_then(|m| m.percent)
    }

    pub fn weekly_percent(&self) -> Option<i32> {
        self.weekly.as_ref().and_then(|m| m.percent)
    }

    fn failed(spec: &AccountSpec, error: String) -> Self {
        let mut a = Self::base(spec);
        a.source = "error".to_string();
        a.error = Some(error);
        a
    }

    fn base(spec: &AccountSpec) -> Self {
        let label = spec.id.to_uppercase();
        AccountUsage {
            id: spec.id.clone(),
            name: format!("Account {label}"),
            label,
            source: "oauth".to_string(),
            ..Default::default()
        }
    }
}

// ---------------------------------------------------------------------------
// Accounts
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct AccountSpec {
    pub id: String,
    pub dir: PathBuf,
}

#[derive(Deserialize)]
struct AccountsFile {
    #[serde(default)]
    account: Vec<AccountEntry>,
}

#[derive(Deserialize)]
struct AccountEntry {
    id: String,
    shared_dir: Option<String>,
}

#[derive(Deserialize)]
struct ConfigFile {
    shared_dir: Option<String>,
}

pub fn expand_tilde(raw: &str, home: &Path) -> PathBuf {
    let raw = raw.trim();
    let expanded = if raw == "~" {
        home.to_path_buf()
    } else if let Some(rest) = raw.strip_prefix("~/") {
        home.join(rest)
    } else {
        PathBuf::from(raw)
    };
    // No trailing slash, because the keychain name hashes the exact path text.
    let text = expanded.to_string_lossy();
    let trimmed = text.trim_end_matches('/');
    if trimmed.is_empty() {
        expanded
    } else {
        PathBuf::from(trimmed)
    }
}

/// Works out the accounts from the wrapper's two config files.
/// Account A uses the wrapper's `shared_dir`. An account with its own
/// `shared_dir` uses that one. Missing files fall back to A only.
pub fn resolve_specs(
    accounts_toml: Option<&str>,
    config_toml: Option<&str>,
    home: &Path,
    claude_bots_exists: bool,
) -> Vec<AccountSpec> {
    let main_dir = config_toml
        .and_then(|t| toml::from_str::<ConfigFile>(t).ok())
        .and_then(|c| c.shared_dir)
        .map(|d| expand_tilde(&d, home))
        .unwrap_or_else(|| {
            if claude_bots_exists {
                home.join(".claude-bots")
            } else {
                home.join(".claude")
            }
        });

    let parsed = accounts_toml.and_then(|t| toml::from_str::<AccountsFile>(t).ok());
    let mut specs: Vec<AccountSpec> = Vec::new();
    if let Some(file) = parsed {
        for entry in file.account {
            let id = entry.id.trim().to_lowercase();
            if id.is_empty() || specs.iter().any(|s| s.id == id) {
                continue;
            }
            let dir = entry
                .shared_dir
                .map(|d| expand_tilde(&d, home))
                .unwrap_or_else(|| main_dir.clone());
            specs.push(AccountSpec { id, dir });
        }
    }
    if specs.is_empty() {
        specs.push(AccountSpec {
            id: "a".to_string(),
            dir: main_dir,
        });
    }
    specs.sort_by(|a, b| a.id.cmp(&b.id));
    specs
}

pub fn load_specs() -> Vec<AccountSpec> {
    let home = home_dir();
    let axb = home.join(".config/axb");
    let accounts = std::fs::read_to_string(axb.join("claude-accounts.toml")).ok();
    let config = std::fs::read_to_string(axb.join("claude-config.toml")).ok();
    resolve_specs(
        accounts.as_deref(),
        config.as_deref(),
        &home,
        home.join(".claude-bots").is_dir(),
    )
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

// ---------------------------------------------------------------------------
// Keychain
// ---------------------------------------------------------------------------

/// Claude Code stores each config folder's login under a keychain service
/// named after the folder: the first 8 hex digits of the SHA-256 of the path.
/// The default `~/.claude` folder has no suffix.
pub fn keychain_service(dir: &Path, home: &Path) -> String {
    let text = dir.to_string_lossy();
    let text = text.trim_end_matches('/');
    if Path::new(text) == home.join(".claude") {
        return "Claude Code-credentials".to_string();
    }
    let digest = Sha256::digest(text.as_bytes());
    let hex: String = digest.iter().take(4).map(|b| format!("{b:02x}")).collect();
    format!("Claude Code-credentials-{hex}")
}

/// Holds a login token. It has no `Debug` on purpose, so it cannot be
/// printed by accident.
pub struct Credentials {
    access_token: String,
    expires_at_ms: Option<i64>,
    subscription: Option<String>,
}

impl Credentials {
    fn is_expired(&self, now_ms: i64) -> bool {
        match self.expires_at_ms {
            Some(at) => at <= now_ms + 30_000,
            None => false,
        }
    }
}

pub fn parse_credentials(json: &str) -> Result<Credentials, String> {
    let value: Value = serde_json::from_str(json.trim())
        .map_err(|_| "Saved login could not be read".to_string())?;
    let oauth = value
        .get("claudeAiOauth")
        .ok_or_else(|| "Saved login has no Claude account".to_string())?;
    let token = oauth
        .get("accessToken")
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty())
        .ok_or_else(|| "Saved login has no access token".to_string())?;
    Ok(Credentials {
        access_token: token.to_string(),
        expires_at_ms: oauth.get("expiresAt").and_then(Value::as_i64),
        subscription: oauth
            .get("subscriptionType")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(capitalize),
    })
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

async fn read_credentials(dir: &Path) -> Result<Credentials, String> {
    let service = keychain_service(dir, &home_dir());
    let mut cmd = tokio::process::Command::new("/usr/bin/security");
    cmd.args(["find-generic-password", "-s", &service, "-w"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    let output = tokio::time::timeout(KEYCHAIN_TIMEOUT, cmd.output())
        .await
        .map_err(|_| "Keychain did not answer in time".to_string())?
        .map_err(|_| "Could not run the keychain tool".to_string())?;
    if !output.status.success() {
        return Err("No saved Claude login found for this account".to_string());
    }
    let text = String::from_utf8(output.stdout)
        .map_err(|_| "Saved login could not be read".to_string())?;
    parse_credentials(&text)
}

// ---------------------------------------------------------------------------
// Parsing the usage endpoint
// ---------------------------------------------------------------------------

fn num(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64).filter(|n| n.is_finite())
}

fn to_percent(f: f64) -> i32 {
    f.round().clamp(0.0, 999.0) as i32
}

fn find_limit<'a>(limits: &'a [Value], kind: &str) -> Option<&'a Value> {
    limits
        .iter()
        .find(|l| l.get("kind").and_then(Value::as_str) == Some(kind))
}

fn str_field<'a>(v: Option<&'a Value>, key: &str) -> Option<&'a str> {
    v.and_then(|v| v.get(key)).and_then(Value::as_str)
}

pub fn format_reset(resets_at: &str, now: DateTime<Utc>) -> Option<String> {
    let then = DateTime::parse_from_rfc3339(resets_at).ok()?.with_timezone(&Utc);
    let minutes_left = ((then - now).num_seconds() as f64 / 60.0).round() as i64;
    if minutes_left <= 0 {
        return Some("now".to_string());
    }
    if minutes_left < 48 * 60 {
        let (h, m) = (minutes_left / 60, minutes_left % 60);
        return Some(if h > 0 {
            format!("{h} hr {m} min")
        } else {
            format!("{m} min")
        });
    }
    Some(then.with_timezone(&Local).format("%a %-I:%M %p").to_string())
}

fn elapsed_percent(resets_at: &str, now: DateTime<Utc>, total_minutes: i64) -> Option<i32> {
    let then = DateTime::parse_from_rfc3339(resets_at).ok()?.with_timezone(&Utc);
    let left = ((then - now).num_seconds() as f64 / 60.0).round() as i64;
    let elapsed = (total_minutes - left).clamp(0, total_minutes);
    Some(((elapsed as f64 / total_minutes as f64) * 100.0).round() as i32)
}

fn meter_from(
    primary: Option<&Value>,
    limit: Option<&Value>,
    now: DateTime<Utc>,
    window_minutes: Option<i64>,
) -> Option<Meter> {
    // The limit entry says "percent" outright. The top-level field is the
    // fallback.
    let percent = num(limit.and_then(|l| l.get("percent")))
        .or_else(|| num(primary.and_then(|p| p.get("utilization"))))
        .map(to_percent)?;
    let resets = str_field(primary, "resets_at").or_else(|| str_field(limit, "resets_at"));
    Some(Meter {
        percent: Some(percent),
        reset_text: resets.and_then(|r| format_reset(r, now)),
        elapsed_percent: match (resets, window_minutes) {
            (Some(r), Some(w)) => elapsed_percent(r, now, w),
            _ => None,
        },
    })
}

pub fn format_money(minor: i64, currency: &str, decimals: u32) -> String {
    let div = 10_i64.pow(decimals.min(6));
    let abs = minor.abs();
    let (whole, frac) = (abs / div, abs % div);
    let digits = whole.to_string();
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(c);
    }
    let symbol = match currency.to_uppercase().as_str() {
        "CAD" => "CA$".to_string(),
        "USD" => "$".to_string(),
        "EUR" => "€".to_string(),
        "GBP" => "£".to_string(),
        "" => String::new(),
        other => format!("{other} "),
    };
    let sign = if minor < 0 { "-" } else { "" };
    if decimals == 0 {
        format!("{sign}{symbol}{grouped}")
    } else {
        format!(
            "{sign}{symbol}{grouped}.{frac:0width$}",
            width = decimals as usize
        )
    }
}

fn next_month_first(today: NaiveDate) -> NaiveDate {
    let (y, m) = if today.month() == 12 {
        (today.year() + 1, 1)
    } else {
        (today.year(), today.month() + 1)
    };
    NaiveDate::from_ymd_opt(y, m, 1).unwrap_or(today)
}

fn credits_reset_text(today: NaiveDate) -> String {
    next_month_first(today).format("%b %-d").to_string()
}

fn minor_of(v: Option<&Value>) -> Option<i64> {
    num(v).map(|n| n.round() as i64)
}

pub fn parse_credits(root: &Value, today: NaiveDate) -> Option<Credits> {
    let reset = Some(credits_reset_text(today));

    // Preferred: extra_usage (minor units plus currency).
    if let Some(e) = root.get("extra_usage").filter(|e| e.is_object()) {
        if e.get("is_enabled").and_then(Value::as_bool) != Some(false) {
            let used = minor_of(e.get("used_credits"));
            let limit = minor_of(e.get("monthly_limit"));
            if let (Some(used), Some(limit)) = (used, limit) {
                let decimals = e
                    .get("decimal_places")
                    .and_then(Value::as_u64)
                    .unwrap_or(2) as u32;
                let currency = e.get("currency").and_then(Value::as_str).unwrap_or("USD");
                return Some(build_credits(
                    used,
                    limit,
                    currency,
                    decimals,
                    num(e.get("utilization")),
                    reset,
                ));
            }
        }
    }

    // Fallback: spend { used, limit, percent, enabled }.
    let s = root.get("spend").filter(|s| s.is_object())?;
    if s.get("enabled").and_then(Value::as_bool) == Some(false) {
        return None;
    }
    let used = s.get("used")?;
    let limit = s.get("limit")?;
    let used_minor = minor_of(used.get("amount_minor"))?;
    let limit_minor = minor_of(limit.get("amount_minor"))?;
    let currency = used.get("currency").and_then(Value::as_str).unwrap_or("USD");
    let decimals = used.get("exponent").and_then(Value::as_u64).unwrap_or(2) as u32;
    Some(build_credits(
        used_minor,
        limit_minor,
        currency,
        decimals,
        num(s.get("percent")),
        reset,
    ))
}

fn build_credits(
    used: i64,
    limit: i64,
    currency: &str,
    decimals: u32,
    reported_percent: Option<f64>,
    reset_text: Option<String>,
) -> Credits {
    // Used divided by limit is the most reliable. The reported percent is the
    // fallback when the limit is zero.
    let percent = if limit > 0 {
        to_percent(used as f64 / limit as f64 * 100.0)
    } else {
        reported_percent.map(to_percent).unwrap_or(0)
    };
    Credits {
        spent_text: format_money(used, currency, decimals),
        limit_text: format_money(limit, currency, decimals),
        percent,
        reset_text,
    }
}

pub fn account_from_oauth_json(
    spec: &AccountSpec,
    root: &Value,
    subscription: Option<String>,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<AccountUsage, String> {
    let empty = Vec::new();
    let limits = root
        .get("limits")
        .and_then(Value::as_array)
        .unwrap_or(&empty);

    let session = meter_from(
        root.get("five_hour").filter(|v| v.is_object()),
        find_limit(limits, "session"),
        now,
        Some(SESSION_MINUTES),
    )
    .ok_or_else(|| "Usage response had no session percent".to_string())?;
    let weekly = meter_from(
        root.get("seven_day").filter(|v| v.is_object()),
        find_limit(limits, "weekly_all"),
        now,
        None,
    );

    let mut scoped: Vec<ScopedMeter> = Vec::new();
    for l in limits
        .iter()
        .filter(|l| l.get("kind").and_then(Value::as_str) == Some("weekly_scoped"))
    {
        let Some(p) = num(l.get("percent")) else { continue };
        let name = l
            .get("scope")
            .and_then(|s| s.get("model"))
            .and_then(|m| m.get("display_name"))
            .and_then(Value::as_str)
            .unwrap_or("Scoped")
            .to_string();
        scoped.push(ScopedMeter {
            name,
            percent: to_percent(p),
            reset_text: str_field(Some(l), "resets_at").and_then(|r| format_reset(r, now)),
        });
    }
    if scoped.is_empty() {
        for (key, name) in [("seven_day_sonnet", "Sonnet"), ("seven_day_opus", "Opus")] {
            if let Some(v) = root.get(key).filter(|v| v.is_object()) {
                if let Some(p) = num(v.get("utilization")) {
                    scoped.push(ScopedMeter {
                        name: name.to_string(),
                        percent: to_percent(p),
                        reset_text: str_field(Some(v), "resets_at")
                            .and_then(|r| format_reset(r, now)),
                    });
                }
            }
        }
    }

    let mut account = AccountUsage::base(spec);
    account.subscription = subscription;
    account.session = Some(session);
    account.weekly = weekly;
    account.scoped = scoped;
    account.credits = parse_credits(root, today);
    Ok(account)
}

// ---------------------------------------------------------------------------
// Fallback: the text that `claude -p /usage` prints
// ---------------------------------------------------------------------------

#[derive(Debug, Default, PartialEq)]
pub struct CliUsage {
    pub session: Option<(i32, Option<String>)>,
    pub weekly: Option<(i32, Option<String>)>,
    pub scoped: Vec<(String, i32, Option<String>)>,
}

fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for n in chars.by_ref() {
                    if n.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// `--output-format json` wraps the screen text in a "result" field. Plain
/// text is returned as is.
pub fn extract_cli_text(stdout: &str) -> String {
    if let Ok(v) = serde_json::from_str::<Value>(stdout.trim()) {
        if let Some(r) = v.get("result").and_then(Value::as_str) {
            return strip_ansi(r);
        }
    }
    strip_ansi(stdout)
}

fn parse_row(rest: &str) -> Option<(i32, Option<String>)> {
    let rest = rest.trim();
    let end = rest.find('%')?;
    let value: f64 = rest[..end].trim().parse().ok()?;
    let reset = rest
        .find("resets ")
        .map(|i| rest[i + "resets ".len()..].trim())
        .map(|t| match t.rfind(" (") {
            Some(i) if t.ends_with(')') => t[..i].trim(),
            _ => t,
        })
        .filter(|t| !t.is_empty())
        .map(str::to_string);
    Some((to_percent(value), reset))
}

pub fn parse_cli_text(text: &str) -> CliUsage {
    let mut usage = CliUsage::default();
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("Current session:") {
            if usage.session.is_none() {
                usage.session = parse_row(rest);
            }
        } else if let Some(rest) = line.strip_prefix("Current week (") {
            let Some(close) = rest.find("):") else { continue };
            let name = rest[..close].trim();
            let Some(row) = parse_row(&rest[close + 2..]) else { continue };
            if name.eq_ignore_ascii_case("all models") {
                if usage.weekly.is_none() {
                    usage.weekly = Some(row);
                }
            } else {
                usage.scoped.push((name.to_string(), row.0, row.1));
            }
        }
    }
    usage
}

pub fn account_from_cli(
    spec: &AccountSpec,
    cli: CliUsage,
    subscription: Option<String>,
    note: &str,
) -> Option<AccountUsage> {
    let (session_pct, session_reset) = cli.session?;
    let mut account = AccountUsage::base(spec);
    account.source = "cli".to_string();
    account.subscription = subscription;
    account.session = Some(Meter {
        percent: Some(session_pct),
        reset_text: session_reset,
        elapsed_percent: None,
    });
    account.weekly = cli.weekly.map(|(p, r)| Meter {
        percent: Some(p),
        reset_text: r,
        elapsed_percent: None,
    });
    account.scoped = cli
        .scoped
        .into_iter()
        .map(|(name, percent, reset_text)| ScopedMeter {
            name,
            percent,
            reset_text,
        })
        .collect();
    account.credits_note = Some(note.to_string());
    Some(account)
}

// ---------------------------------------------------------------------------
// Fetching
// ---------------------------------------------------------------------------

enum FetchError {
    Unauthorized,
    Http(u16),
    Network,
    BadBody,
}

impl FetchError {
    fn message(&self) -> String {
        match self {
            FetchError::Unauthorized => "Claude login was rejected (expired)".to_string(),
            FetchError::Http(code) => format!("Usage request failed (HTTP {code})"),
            FetchError::Network => "Usage request failed (network)".to_string(),
            FetchError::BadBody => "Usage response could not be read".to_string(),
        }
    }
}

pub fn build_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(HTTP_TIMEOUT)
        .build()
        .map_err(|_| "Could not start the HTTP client".to_string())
}

async fn get_usage(client: &reqwest::Client, creds: &Credentials) -> Result<Value, FetchError> {
    let response = client
        .get(USAGE_URL)
        .bearer_auth(&creds.access_token)
        .header("anthropic-beta", OAUTH_BETA)
        .header("User-Agent", USER_AGENT)
        .send()
        .await
        .map_err(|_| FetchError::Network)?;
    let status = response.status();
    if status.as_u16() == 401 {
        return Err(FetchError::Unauthorized);
    }
    if !status.is_success() {
        return Err(FetchError::Http(status.as_u16()));
    }
    response.json::<Value>().await.map_err(|_| FetchError::BadBody)
}

fn claude_binary() -> PathBuf {
    let candidate = home_dir().join(".local/bin/claude");
    if candidate.exists() {
        candidate
    } else {
        PathBuf::from("claude")
    }
}

/// Runs Claude Code's own quiet `/usage` once. Claude refreshes its login
/// token while it runs. The text it prints is the fallback data source.
async fn run_claude_usage(dir: &Path) -> Option<String> {
    let mut cmd = tokio::process::Command::new(claude_binary());
    cmd.args([
        "-p",
        "/usage",
        "--output-format",
        "json",
        "--max-turns",
        "1",
        "--no-session-persistence",
        "--strict-mcp-config",
        "--settings",
        r#"{"disableAllHooks":true}"#,
    ])
    .env("CLAUDE_CONFIG_DIR", dir)
    .current_dir(std::env::temp_dir())
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::piped())
    .stderr(std::process::Stdio::null())
    .kill_on_drop(true);
    let output = tokio::time::timeout(CLI_TIMEOUT, cmd.output()).await.ok()?.ok()?;
    if !output.status.success() {
        return None;
    }
    Some(extract_cli_text(&String::from_utf8_lossy(&output.stdout)))
}

pub async fn fetch_account(client: &reqwest::Client, spec: &AccountSpec) -> AccountUsage {
    let mut cli_text: Option<String> = None;
    let mut refreshed = false;
    let mut subscription: Option<String> = None;
    #[allow(unused_assignments)]
    let mut last_error = String::from("Could not read usage");

    loop {
        let creds = match read_credentials(&spec.dir).await {
            Ok(c) => c,
            Err(e) => {
                last_error = e;
                break;
            }
        };
        subscription = creds.subscription.clone();
        let now = Utc::now();
        if !refreshed && creds.is_expired(now.timestamp_millis()) {
            refreshed = true;
            cli_text = run_claude_usage(&spec.dir).await;
            continue;
        }
        match get_usage(client, &creds).await {
            Ok(value) => {
                let today = Local::now().date_naive();
                match account_from_oauth_json(spec, &value, subscription.clone(), now, today) {
                    Ok(account) => return account,
                    Err(e) => {
                        last_error = e;
                        break;
                    }
                }
            }
            Err(FetchError::Unauthorized) if !refreshed => {
                refreshed = true;
                cli_text = run_claude_usage(&spec.dir).await;
                continue;
            }
            Err(e) => {
                last_error = e.message();
                break;
            }
        }
    }

    // Fallback: percentages from `claude -p /usage`.
    let text = match cli_text {
        Some(t) => Some(t),
        None => run_claude_usage(&spec.dir).await,
    };
    if let Some(text) = text {
        if let Some(account) = account_from_cli(
            spec,
            parse_cli_text(&text),
            subscription,
            "Credits unavailable",
        ) {
            eprintln!(
                "usage {}: using the `claude -p /usage` fallback ({last_error})",
                spec.id
            );
            return account;
        }
    }
    AccountUsage::failed(spec, last_error)
}

pub async fn fetch_all(client: &reqwest::Client, specs: Vec<AccountSpec>) -> Snapshot {
    let handles: Vec<_> = specs
        .iter()
        .cloned()
        .map(|spec| {
            let client = client.clone();
            tokio::spawn(async move { fetch_account(&client, &spec).await })
        })
        .collect();
    let mut accounts = Vec::new();
    for (spec, handle) in specs.iter().zip(handles) {
        accounts.push(match handle.await {
            Ok(account) => account,
            Err(_) => AccountUsage::failed(spec, "Usage check stopped unexpectedly".to_string()),
        });
    }
    Snapshot {
        accounts,
        updated_at: Utc::now().to_rfc3339(),
    }
}

// ---------------------------------------------------------------------------
// Menu bar title, icon color, notifications
// ---------------------------------------------------------------------------

/// `A 2% / 4% · B 16% / 7%`. A failed account shows `A !`.
pub fn tray_title(accounts: &[AccountUsage]) -> String {
    if accounts.is_empty() {
        return "--%".to_string();
    }
    accounts
        .iter()
        .map(|a| match a.session_percent() {
            None => format!("{} !", a.label),
            Some(s) => {
                let w = a
                    .weekly_percent()
                    .map(|w| format!("{w}%"))
                    .unwrap_or_else(|| "–".to_string());
                format!("{} {}% / {}", a.label, s, w)
            }
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

/// The icon color follows the highest session percent of all accounts.
pub fn tray_color(accounts: &[AccountUsage]) -> Option<&'static str> {
    let max = accounts.iter().filter_map(|a| a.session_percent()).max()?;
    Some(if max >= 95 {
        "red"
    } else if max >= 80 {
        "orange"
    } else {
        "green"
    })
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct NotifyFlags {
    pub n80: bool,
    pub n95: bool,
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum NotifyLevel {
    Warning,
    Critical,
}

/// Decides whether a session percent needs a notification. Each account has
/// its own flags. A flag clears when the percent drops back under its
/// threshold, which happens when the session resets.
pub fn notify_decision(flags: &mut NotifyFlags, percent: i32) -> Option<NotifyLevel> {
    if percent < 80 {
        flags.n80 = false;
    }
    if percent < 95 {
        flags.n95 = false;
    }
    if percent >= 95 && !flags.n95 {
        flags.n95 = true;
        flags.n80 = true;
        return Some(NotifyLevel::Critical);
    }
    if percent >= 80 && percent < 95 && !flags.n80 {
        flags.n80 = true;
        return Some(NotifyLevel::Warning);
    }
    None
}

/// One log line for the app log. It holds numbers only.
pub fn log_line(accounts: &[AccountUsage]) -> String {
    accounts
        .iter()
        .map(|a| match &a.error {
            Some(e) => format!("{} error: {}", a.label, e),
            None => format!(
                "{} {} {}%/{} credits {}",
                a.label,
                a.source,
                a.session_percent().unwrap_or(0),
                a.weekly_percent()
                    .map(|w| format!("{w}%"))
                    .unwrap_or_else(|| "-".to_string()),
                a.credits
                    .as_ref()
                    .map(|c| format!("{}%", c.percent))
                    .unwrap_or_else(|| "n/a".to_string()),
            ),
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

/// Text for the `--print-usage` flag.
pub fn describe(snapshot: &Snapshot) -> String {
    let mut out = String::new();
    for a in &snapshot.accounts {
        let sub = a.subscription.clone().unwrap_or_else(|| "?".to_string());
        if let Some(e) = &a.error {
            out.push_str(&format!("{} ({sub}): ERROR {e}\n", a.name));
            continue;
        }
        let fmt = |m: &Option<Meter>| match m {
            Some(m) => format!(
                "{}% (resets {})",
                m.percent.map(|p| p.to_string()).unwrap_or_else(|| "?".into()),
                m.reset_text.clone().unwrap_or_else(|| "?".into())
            ),
            None => "n/a".to_string(),
        };
        out.push_str(&format!(
            "{} ({sub}) [{}]: session {} | week {}",
            a.name,
            a.source,
            fmt(&a.session),
            fmt(&a.weekly)
        ));
        for s in &a.scoped {
            out.push_str(&format!(" | {} {}%", s.name, s.percent));
        }
        match (&a.credits, &a.credits_note) {
            (Some(c), _) => out.push_str(&format!(
                " | credits {} / {} ({}%, resets {})",
                c.spent_text,
                c.limit_text,
                c.percent,
                c.reset_text.clone().unwrap_or_default()
            )),
            (None, Some(n)) => out.push_str(&format!(" | {n}")),
            _ => {}
        }
        out.push('\n');
    }
    out.push_str(&format!("title: {}\n", tray_title(&snapshot.accounts)));
    out
}

// ---------------------------------------------------------------------------
// Tests (synthetic data only: no real tokens, no real emails)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn now() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-12-03T15:00:00Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 3).unwrap()
    }

    fn spec(id: &str) -> AccountSpec {
        AccountSpec {
            id: id.to_string(),
            dir: PathBuf::from("/Users/test/.claude-x"),
        }
    }

    fn fixture_b() -> Value {
        json!({
            "five_hour": {"utilization": 16.0, "resets_at": "2026-12-03T17:09:00Z"},
            "seven_day": {"utilization": 7.0, "resets_at": "2026-12-10T09:59:00Z"},
            "seven_day_sonnet": null,
            "limits": [
                {"kind": "session", "percent": 16, "percent_precise": 16.2, "resets_at": "2026-12-03T17:09:00Z"},
                {"kind": "weekly_all", "percent": 7, "percent_precise": 7.1, "resets_at": "2026-12-10T09:59:00Z"},
                {"kind": "weekly_scoped", "scope": {"model": {"display_name": "Fable"}}, "percent": 0, "resets_at": "2026-12-10T10:00:00Z"}
            ],
            "extra_usage": {
                "is_enabled": true,
                "monthly_limit": 25000,
                "used_credits": 15072,
                "utilization": null,
                "currency": "CAD",
                "decimal_places": 2
            },
            "spend": {
                "used": {"amount_minor": 15072, "currency": "CAD", "exponent": 2},
                "limit": {"amount_minor": 25000, "currency": "CAD", "exponent": 2},
                "percent": null,
                "enabled": true
            }
        })
    }

    #[test]
    fn parses_session_weekly_scoped_and_credits() {
        let a = account_from_oauth_json(&spec("b"), &fixture_b(), Some("Max".into()), now(), today())
            .unwrap();
        assert_eq!(a.label, "B");
        assert_eq!(a.name, "Account B");
        assert_eq!(a.session_percent(), Some(16));
        assert_eq!(a.weekly_percent(), Some(7));
        assert_eq!(a.session.as_ref().unwrap().reset_text.as_deref(), Some("2 hr 9 min"));
        // 2 h 9 min left of 5 h: 171 of 300 minutes elapsed = 57%
        assert_eq!(a.session.as_ref().unwrap().elapsed_percent, Some(57));
        assert_eq!(a.scoped.len(), 1);
        assert_eq!(a.scoped[0].name, "Fable");
        let c = a.credits.unwrap();
        assert_eq!(c.spent_text, "CA$150.72");
        assert_eq!(c.limit_text, "CA$250.00");
        assert_eq!(c.percent, 60);
        assert_eq!(c.reset_text.as_deref(), Some("Jan 1"));
    }

    #[test]
    fn handles_nulls_and_zero_credits() {
        let v = json!({
            "five_hour": {"utilization": 2.0, "resets_at": null},
            "seven_day": null,
            "limits": [],
            "extra_usage": {"is_enabled": true, "monthly_limit": 100000, "used_credits": 0,
                            "utilization": null, "currency": "CAD", "decimal_places": 2},
            "spend": null
        });
        let a = account_from_oauth_json(&spec("a"), &v, None, now(), today()).unwrap();
        assert_eq!(a.session_percent(), Some(2));
        assert_eq!(a.weekly_percent(), None);
        assert!(a.scoped.is_empty());
        let c = a.credits.unwrap();
        assert_eq!(c.spent_text, "CA$0.00");
        assert_eq!(c.limit_text, "CA$1,000.00");
        assert_eq!(c.percent, 0);
    }

    #[test]
    fn credits_fall_back_to_spend_block() {
        let v = json!({
            "five_hour": {"utilization": 1.0},
            "extra_usage": null,
            "spend": {"used": {"amount_minor": 500, "currency": "USD", "exponent": 2},
                      "limit": {"amount_minor": 2000, "currency": "USD", "exponent": 2},
                      "percent": null, "enabled": true}
        });
        let a = account_from_oauth_json(&spec("a"), &v, None, now(), today()).unwrap();
        let c = a.credits.unwrap();
        assert_eq!(c.spent_text, "$5.00");
        assert_eq!(c.limit_text, "$20.00");
        assert_eq!(c.percent, 25);
    }

    #[test]
    fn disabled_credits_are_hidden() {
        let v = json!({
            "five_hour": {"utilization": 1.0},
            "extra_usage": {"is_enabled": false, "monthly_limit": 100, "used_credits": 0},
            "spend": {"used": {"amount_minor": 0, "currency": "USD", "exponent": 2},
                      "limit": {"amount_minor": 100, "currency": "USD", "exponent": 2},
                      "percent": 0, "enabled": false}
        });
        let a = account_from_oauth_json(&spec("a"), &v, None, now(), today()).unwrap();
        assert!(a.credits.is_none());
    }

    #[test]
    fn missing_session_is_an_error() {
        let v = json!({"seven_day": {"utilization": 3.0}});
        assert!(account_from_oauth_json(&spec("a"), &v, None, now(), today()).is_err());
    }

    #[test]
    fn money_format() {
        assert_eq!(format_money(15072, "CAD", 2), "CA$150.72");
        assert_eq!(format_money(100000, "CAD", 2), "CA$1,000.00");
        assert_eq!(format_money(5, "USD", 2), "$0.05");
        assert_eq!(format_money(1234567, "USD", 2), "$12,345.67");
    }

    #[test]
    fn credits_reset_rolls_over_the_year() {
        assert_eq!(credits_reset_text(NaiveDate::from_ymd_opt(2026, 12, 31).unwrap()), "Jan 1");
        assert_eq!(credits_reset_text(NaiveDate::from_ymd_opt(2026, 3, 9).unwrap()), "Apr 1");
    }

    #[test]
    fn keychain_service_names_match_claude_code() {
        let home = Path::new("/Users/pmahncke");
        assert_eq!(
            keychain_service(Path::new("/Users/pmahncke/.claude-bots"), home),
            "Claude Code-credentials-5bfab103"
        );
        assert_eq!(
            keychain_service(Path::new("/Users/pmahncke/.claude-bots-b"), home),
            "Claude Code-credentials-6653d8a4"
        );
        // A trailing slash does not change the name.
        assert_eq!(
            keychain_service(Path::new("/Users/pmahncke/.claude-bots-b/"), home),
            "Claude Code-credentials-6653d8a4"
        );
        assert_eq!(
            keychain_service(Path::new("/Users/pmahncke/.claude"), home),
            "Claude Code-credentials"
        );
    }

    #[test]
    fn credentials_parse_without_leaking() {
        let c = parse_credentials(
            r#"{"claudeAiOauth":{"accessToken":"fake-token","expiresAt":100000,"subscriptionType":"max"}}"#,
        )
        .unwrap();
        assert_eq!(c.subscription.as_deref(), Some("Max"));
        assert!(c.is_expired(200000));
        assert!(!c.is_expired(0));
        // Error text never includes the input.
        let err = parse_credentials("not json fake-secret").err().unwrap();
        assert!(!err.contains("fake-secret"));
        assert!(parse_credentials(r#"{"claudeAiOauth":{}}"#).is_err());
    }

    #[test]
    fn account_files_resolve() {
        let home = Path::new("/Users/test");
        let accounts = "[[account]]\nid = \"b\"\nshared_dir = \"~/.claude-bots-b\"\n\n[[account]]\nid = \"a\"\n";
        let config = "mode = \"shared\"\nshared_dir = \"~/.claude-bots\"\n";
        let specs = resolve_specs(Some(accounts), Some(config), home, true);
        assert_eq!(specs.len(), 2);
        assert_eq!(specs[0].id, "a");
        assert_eq!(specs[0].dir, PathBuf::from("/Users/test/.claude-bots"));
        assert_eq!(specs[1].id, "b");
        assert_eq!(specs[1].dir, PathBuf::from("/Users/test/.claude-bots-b"));
    }

    #[test]
    fn missing_files_fall_back_to_one_account() {
        let home = Path::new("/Users/test");
        let s = resolve_specs(None, None, home, true);
        assert_eq!(s, vec![AccountSpec { id: "a".into(), dir: PathBuf::from("/Users/test/.claude-bots") }]);
        let s = resolve_specs(None, None, home, false);
        assert_eq!(s[0].dir, PathBuf::from("/Users/test/.claude"));
        // Broken toml also falls back.
        let s = resolve_specs(Some("[[[nope"), None, home, true);
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn cli_text_parses_rows() {
        let text = "You are currently using your subscription to power your Claude Code usage\n\n\
Current session: 16% used · resets Dec 3 at 3:09pm (America/Toronto)\n\
Current week (all models): 7% used · resets Dec 10 at 4:59am (America/Toronto)\n\
Current week (Fable): 0% used · resets Dec 10 at 5am (America/Toronto)\n\nWhat's contributing to your usage?\n";
        let u = parse_cli_text(text);
        assert_eq!(u.session, Some((16, Some("Dec 3 at 3:09pm".to_string()))));
        assert_eq!(u.weekly, Some((7, Some("Dec 10 at 4:59am".to_string()))));
        assert_eq!(u.scoped, vec![("Fable".to_string(), 0, Some("Dec 10 at 5am".to_string()))]);
        let a = account_from_cli(&spec("b"), u, None, "Credits unavailable").unwrap();
        assert_eq!(a.source, "cli");
        assert_eq!(a.credits_note.as_deref(), Some("Credits unavailable"));
        assert_eq!(a.session_percent(), Some(16));
        assert_eq!(a.weekly_percent(), Some(7));
    }

    #[test]
    fn cli_json_wrapper_and_ansi() {
        let wrapped = r#"{"is_error":false,"result":"Current session: 3% used · resets 5pm (UTC)\nCurrent week (all models): 4% used"}"#;
        let u = parse_cli_text(&extract_cli_text(wrapped));
        assert_eq!(u.session.map(|s| s.0), Some(3));
        assert_eq!(u.weekly, Some((4, None)));
        let ansi = "\u{1b}[1mCurrent session: 9% used\u{1b}[0m";
        assert_eq!(parse_cli_text(&extract_cli_text(ansi)).session, Some((9, None)));
        assert!(parse_cli_text("nothing useful").session.is_none());
        assert!(account_from_cli(&spec("a"), CliUsage::default(), None, "x").is_none());
    }

    #[test]
    fn title_and_color() {
        let a = account_from_oauth_json(&spec("a"), &json!({"five_hour": {"utilization": 2.0}, "seven_day": {"utilization": 4.0}}), None, now(), today()).unwrap();
        let b = account_from_oauth_json(&spec("b"), &fixture_b(), None, now(), today()).unwrap();
        assert_eq!(tray_title(&[a.clone(), b.clone()]), "A 2% / 4% · B 16% / 7%");
        assert_eq!(tray_color(&[a.clone(), b.clone()]), Some("green"));
        let broken = AccountUsage::failed(&spec("b"), "nope".into());
        assert_eq!(tray_title(&[a.clone(), broken.clone()]), "A 2% / 4% · B !");
        assert_eq!(tray_color(&[broken.clone()]), None);
        assert_eq!(tray_title(&[a]), "A 2% / 4%");
        assert_eq!(tray_title(&[]), "--%");
        let hot = account_from_oauth_json(&spec("a"), &json!({"five_hour": {"utilization": 96.0}}), None, now(), today()).unwrap();
        assert_eq!(tray_color(&[hot.clone(), b]), Some("red"));
        assert_eq!(tray_title(&[hot]), "A 96% / –");
    }

    #[test]
    fn notifications_dedupe_per_account() {
        let mut a = NotifyFlags::default();
        let mut b = NotifyFlags::default();
        assert_eq!(notify_decision(&mut a, 50), None);
        assert_eq!(notify_decision(&mut a, 82), Some(NotifyLevel::Warning));
        assert_eq!(notify_decision(&mut a, 85), None);
        // Account B has its own flags.
        assert_eq!(notify_decision(&mut b, 85), Some(NotifyLevel::Warning));
        assert_eq!(notify_decision(&mut a, 96), Some(NotifyLevel::Critical));
        assert_eq!(notify_decision(&mut a, 97), None);
        // Session reset clears the flags.
        assert_eq!(notify_decision(&mut a, 3), None);
        assert_eq!(notify_decision(&mut a, 81), Some(NotifyLevel::Warning));
        // Jumping straight to 95 gives one critical alert, not two.
        let mut c = NotifyFlags::default();
        assert_eq!(notify_decision(&mut c, 99), Some(NotifyLevel::Critical));
        assert_eq!(notify_decision(&mut c, 99), None);
    }

    #[test]
    fn reset_text_short_ranges() {
        assert_eq!(format_reset("2026-12-03T15:30:00Z", now()).as_deref(), Some("30 min"));
        assert_eq!(format_reset("2026-12-03T14:59:00Z", now()).as_deref(), Some("now"));
        assert_eq!(format_reset("2026-12-03T18:05:00Z", now()).as_deref(), Some("3 hr 5 min"));
        assert_eq!(format_reset("garbage", now()), None);
    }
}
