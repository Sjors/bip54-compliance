//! Command-line argument parsing and date-range resolution.

use std::path::PathBuf;

use anyhow::{anyhow, bail, Context, Result};
use chrono::{NaiveDate, TimeZone, Utc};
use clap::Parser;

pub const MAIN_DEFAULT_RPC: &str = "http://127.0.0.1:8332";
pub const TESTNET4_DEFAULT_RPC: &str = "http://127.0.0.1:48332";
pub const POOLS_URL_DEFAULT: &str =
    "https://raw.githubusercontent.com/mempool/mining-pools/master/pools-v2.json";

#[derive(Parser, Debug)]
#[command(
    name = "bip54-compliance",
    about = "Measure BIP54 coinbase compliance per mining pool on mainnet or testnet4"
)]
pub struct Args {
    /// Inclusive UTC start date (YYYY-MM-DD).
    #[arg(long, default_value = "2026-01-01")]
    pub start_date: String,

    /// Exclusive UTC end date (YYYY-MM-DD). Defaults to today.
    #[arg(long)]
    pub end_date: Option<String>,

    /// Shortcut: a single calendar month (YYYY-MM). Overrides start/end.
    #[arg(long)]
    pub month: Option<String>,

    /// Network (`main` or `testnet4`). Defaults to main.
    #[arg(long, default_value = "main")]
    pub network: String,

    /// bitcoind JSON-RPC endpoint. Defaults by network.
    #[arg(long)]
    pub rpc_url: Option<String>,

    /// RPC username (overrides cookie auth).
    #[arg(long)]
    pub rpc_user: Option<String>,

    /// RPC password (overrides cookie auth).
    #[arg(long)]
    pub rpc_password: Option<String>,

    /// Path to .cookie file (used if --rpc-user not given).
    #[arg(long)]
    pub cookie_file: Option<PathBuf>,

    /// URL to fetch pools-v2.json from.
    #[arg(long, default_value = POOLS_URL_DEFAULT)]
    pub pools_url: String,

    /// Use a local pools-v2.json instead of fetching from --pools-url.
    #[arg(long)]
    pub pools_file: Option<PathBuf>,

    /// Extra pool definitions merged on top of the upstream list. Useful while
    /// waiting for upstream PRs to be merged. Set to empty string to disable.
    #[arg(long, default_value = "pools-extra.json")]
    pub pools_extra_file: String,

    /// Show progress every N blocks.
    #[arg(long, default_value_t = 1000)]
    pub progress_every: u64,
}

#[derive(Debug, Clone, Copy)]
pub struct DateRange {
    /// Inclusive.
    pub start: NaiveDate,
    /// Exclusive.
    pub end: NaiveDate,
}

impl DateRange {
    pub fn start_unix(&self) -> i64 {
        date_to_unix(self.start)
    }
    pub fn end_unix(&self) -> i64 {
        date_to_unix(self.end)
    }
}

pub fn normalize_network(network: &str) -> Result<&'static str> {
    match network.trim().to_ascii_lowercase().as_str() {
        "main" => Ok("main"),
        "testnet4" => Ok("testnet4"),
        other => bail!("unsupported --network {other:?}; expected one of: main, testnet4"),
    }
}

pub fn network_display_name(network: &str) -> &'static str {
    match network {
        "main" => "mainnet",
        "testnet4" => "testnet4",
        _ => "unknown",
    }
}

pub fn default_rpc_url(network: &str) -> &'static str {
    match network {
        "main" => MAIN_DEFAULT_RPC,
        "testnet4" => TESTNET4_DEFAULT_RPC,
        _ => MAIN_DEFAULT_RPC,
    }
}

/// Resolve the date range from CLI arguments (`--month` takes precedence).
pub fn resolve_range(args: &Args) -> Result<DateRange> {
    let (start, end) = if let Some(month) = &args.month {
        parse_month(month)?
    } else {
        let start = parse_date(&args.start_date)?;
        let end = match &args.end_date {
            Some(s) => parse_date(s)?,
            None => Utc::now().date_naive() + chrono::Duration::days(1),
        };
        (start, end)
    };
    if end <= start {
        bail!("end date must be after start date");
    }
    Ok(DateRange { start, end })
}

fn parse_month(s: &str) -> Result<(NaiveDate, NaiveDate)> {
    let parts: Vec<&str> = s.split('-').collect();
    if parts.len() != 2 {
        bail!("--month must be YYYY-MM");
    }
    let y: i32 = parts[0].parse().context("year")?;
    let m: u32 = parts[1].parse().context("month")?;
    let start = NaiveDate::from_ymd_opt(y, m, 1).ok_or_else(|| anyhow!("bad month"))?;
    let end = if m == 12 {
        NaiveDate::from_ymd_opt(y + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(y, m + 1, 1)
    }
    .ok_or_else(|| anyhow!("bad month"))?;
    Ok((start, end))
}

fn parse_date(s: &str) -> Result<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").with_context(|| format!("parsing date {s:?}"))
}

fn date_to_unix(d: NaiveDate) -> i64 {
    Utc.from_utc_datetime(&d.and_hms_opt(0, 0, 0).unwrap())
        .timestamp()
}

#[cfg(test)]
mod tests {
    use super::{default_rpc_url, normalize_network, MAIN_DEFAULT_RPC, TESTNET4_DEFAULT_RPC};

    #[test]
    fn normalizes_main() {
        assert_eq!(normalize_network("main").expect("network"), "main");
    }

    #[test]
    fn normalizes_testnet4() {
        assert_eq!(normalize_network("testnet4").expect("network"), "testnet4");
    }

    #[test]
    fn rejects_unknown_network() {
        let err = normalize_network("mainnet").expect_err("expected error");
        assert!(err.to_string().contains("unsupported --network"));

        let err = normalize_network("signet").expect_err("expected error");
        assert!(err.to_string().contains("unsupported --network"));
    }

    #[test]
    fn uses_network_specific_rpc_defaults() {
        assert_eq!(default_rpc_url("main"), MAIN_DEFAULT_RPC);
        assert_eq!(default_rpc_url("testnet4"), TESTNET4_DEFAULT_RPC);
    }
}
