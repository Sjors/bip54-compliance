//! Minimal Bitcoin Core JSON-RPC client (blocking).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};

pub const BITCOIN_CORE_MIN_VERSION: i64 = 310_000;

pub struct RpcClient {
    url: String,
    auth: String, // "user:pass"
    http: reqwest::blocking::Client,
    id: std::cell::Cell<u64>,
}

impl RpcClient {
    pub fn new(url: String, auth: String) -> Result<Self> {
        let http = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(120))
            .build()?;
        Ok(Self {
            url,
            auth,
            http,
            id: std::cell::Cell::new(0),
        })
    }

    pub fn call(&self, method: &str, params: Value) -> Result<Value> {
        let id = self.id.get().wrapping_add(1);
        self.id.set(id);
        let body = json!({
            "jsonrpc": "1.0",
            "id": id,
            "method": method,
            "params": params,
        });
        let (user, pass) = self
            .auth
            .split_once(':')
            .ok_or_else(|| anyhow!("malformed RPC auth"))?;
        let resp = self
            .http
            .post(&self.url)
            .basic_auth(user, Some(pass))
            .json(&body)
            .send()
            .with_context(|| format!("RPC {method} request failed"))?;
        let status = resp.status();
        let v: Value = resp
            .json()
            .with_context(|| format!("RPC {method} returned non-JSON (status {status})"))?;
        if let Some(err) = v.get("error") {
            if !err.is_null() {
                bail!("RPC {method} error: {err}");
            }
        }
        v.get("result")
            .cloned()
            .ok_or_else(|| anyhow!("RPC {method}: missing result"))
    }
}

pub fn read_cookie_auth(path: &Path) -> Result<String> {
    let s = fs::read_to_string(path)
        .with_context(|| format!("reading cookie file {}", path.display()))?;
    Ok(s.trim().to_string())
}

pub fn ensure_minimum_core_version(version: i64) -> Result<()> {
    if version < BITCOIN_CORE_MIN_VERSION {
        bail!(
            "Bitcoin Core v31.0 or newer is required (node reports internal version {version}); \
             this tool relies on getblock verbosity=1 coinbase_tx support"
        );
    }
    Ok(())
}

/// Default Bitcoin Core data dir per platform, with the network-specific
/// cookie path appended.
pub fn default_cookie_path(network: &str) -> PathBuf {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    let mut p = home;
    if cfg!(target_os = "macos") {
        p.push("Library/Application Support/Bitcoin");
    } else if cfg!(target_os = "windows") {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            p = PathBuf::from(appdata);
            p.push("Bitcoin");
        } else {
            p.push("Bitcoin");
        }
    } else {
        p.push(".bitcoin");
    }
    if network == "testnet4" {
        p.push("testnet4");
    }
    p.push(".cookie");
    p
}

/// Find the lowest block height whose header time is >= `target_ts`.
/// Returns `tip + 1` if no such block exists.
pub fn find_first_height_at_or_after(rpc: &RpcClient, tip: u64, target_ts: i64) -> Result<u64> {
    if tip == 0 {
        return Ok(1);
    }
    let tip_hash = rpc.call("getblockhash", json!([tip]))?;
    let tip_hdr = rpc.call("getblockheader", json!([tip_hash]))?;
    let tip_time = tip_hdr["time"].as_i64().context("header.time")?;
    if tip_time < target_ts {
        return Ok(tip + 1);
    }
    let (mut lo, mut hi) = (0u64, tip);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let h = rpc.call("getblockhash", json!([mid]))?;
        let hdr = rpc.call("getblockheader", json!([h]))?;
        let t = hdr["time"].as_i64().context("header.time")?;
        if t < target_ts {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    Ok(lo)
}

#[cfg(test)]
mod tests {
    use super::{default_cookie_path, ensure_minimum_core_version};

    #[test]
    fn main_cookie_path_omits_network_subdir() {
        let path = default_cookie_path("main");
        assert!(path.ends_with(".cookie"));
        assert!(!path.ends_with("testnet4/.cookie"));
    }

    #[test]
    fn testnet4_cookie_path_includes_network_subdir() {
        let path = default_cookie_path("testnet4");
        assert!(path.ends_with("testnet4/.cookie"));
    }

    #[test]
    fn rejects_pre_v31_nodes() {
        let err = ensure_minimum_core_version(300_000).expect_err("expected error");
        assert!(err
            .to_string()
            .contains("Bitcoin Core v31.0 or newer is required"));
    }

    #[test]
    fn accepts_v31_nodes() {
        ensure_minimum_core_version(310_000).expect("v31 supported");
    }
}
