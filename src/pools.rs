//! Mining pool list (mempool/mining-pools `pools-v2.json`).

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use anyhow::{anyhow, bail, Context, Result};
use serde::Deserialize;

#[derive(Debug, Deserialize, Clone)]
pub struct Pool {
    pub name: String,
    #[serde(default)]
    pub addresses: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

pub struct PoolIndex {
    pools: Vec<Pool>,
    by_address: HashMap<String, usize>,
}

impl PoolIndex {
    pub fn build(pools: Vec<Pool>) -> Self {
        let mut by_address = HashMap::new();
        for (i, p) in pools.iter().enumerate() {
            for a in &p.addresses {
                by_address.insert(a.clone(), i);
            }
        }
        Self { pools, by_address }
    }

    pub fn len(&self) -> usize {
        self.pools.len()
    }

    /// Identify a pool from a coinbase scriptSig tag match only.
    pub fn identify_by_tag(&self, coinbase_script_hex: &str) -> Option<&Pool> {
        let script_bytes = hex_decode(coinbase_script_hex).unwrap_or_default();
        for p in &self.pools {
            for tag in &p.tags {
                if !tag.is_empty() && find_subslice(&script_bytes, tag.as_bytes()).is_some() {
                    return Some(p);
                }
            }
        }
        None
    }

    /// Identify a pool from coinbase output addresses only.
    pub fn identify_by_address(&self, output_addresses: &[String]) -> Option<&Pool> {
        for addr in output_addresses {
            if let Some(&idx) = self.by_address.get(addr) {
                return Some(&self.pools[idx]);
            }
        }
        None
    }
}

/// Load the pool list either from a local file or by HTTP GET, optionally
/// merging in an extra file of pool entries (used to carry pending upstream
/// PRs locally).
pub fn load(
    pools_url: &str,
    pools_file: Option<&Path>,
    pools_extra_file: Option<&Path>,
) -> Result<PoolIndex> {
    let json = match pools_file {
        Some(p) => fs::read_to_string(p).with_context(|| format!("reading {}", p.display()))?,
        None => {
            eprintln!("Fetching pool list from {pools_url}");
            reqwest::blocking::get(pools_url)?
                .error_for_status()?
                .text()?
        }
    };
    let mut pools: Vec<Pool> = serde_json::from_str(&json).context("parsing pools-v2.json")?;
    if let Some(extra) = pools_extra_file {
        if extra.exists() {
            let extra_json = fs::read_to_string(extra)
                .with_context(|| format!("reading {}", extra.display()))?;
            let extra_pools: Vec<Pool> = serde_json::from_str(&extra_json)
                .with_context(|| format!("parsing {}", extra.display()))?;
            eprintln!(
                "Merging {} extra pool entries from {}",
                extra_pools.len(),
                extra.display()
            );
            // Prepend so extras are matched before upstream entries.
            let mut merged = extra_pools;
            merged.append(&mut pools);
            pools = merged;
        }
    }
    Ok(PoolIndex::build(pools))
}

/// Best-effort detection of mining *software* (not pools) from the coinbase
/// scriptSig. Used as a last-resort bucket so that the long tail of
/// solo/test-pool blocks is grouped by the stack they run rather than left
/// as `(unknown)`.
pub fn identify_software(coinbase_script_hex: &str) -> Option<&'static str> {
    let bytes = hex_decode(coinbase_script_hex).unwrap_or_default();
    // Treat any explicit `SRI` marker in the coinbase scriptSig as the
    // Stratum V2 reference implementation bucket.
    if find_subslice(&bytes, b"SRI").is_some() {
        return Some("SRI/SV2 solo");
    }
    // A generic UUID-shaped marker gets its own fallback bucket, distinct
    // from explicit SRI-tagged coinbases.
    if contains_uuid(&bytes) {
        return Some("UUID-tagged solo");
    }
    // ckpool / ckpool-solo always embeds the literal `ckpool` string.
    if find_subslice(&bytes, b"ckpool").is_some() {
        return Some("ckpool-solo");
    }
    None
}

fn contains_uuid(bytes: &[u8]) -> bool {
    // Match the canonical 8-4-4-4-12 lowercase-hex pattern anywhere in the
    // scriptSig, without pulling in the regex crate.
    const SHAPE: &[usize] = &[8, 4, 4, 4, 12];
    if bytes.len() < 36 {
        return false;
    }
    'outer: for start in 0..=bytes.len() - 36 {
        let mut i = start;
        for (g, &len) in SHAPE.iter().enumerate() {
            for _ in 0..len {
                let c = bytes[i];
                let is_hex = c.is_ascii_digit() || (b'a'..=b'f').contains(&c);
                if !is_hex {
                    continue 'outer;
                }
                i += 1;
            }
            if g < SHAPE.len() - 1 {
                if bytes[i] != b'-' {
                    continue 'outer;
                }
                i += 1;
            }
        }
        return true;
    }
    false
}

fn find_subslice(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > hay.len() {
        return None;
    }
    (0..=hay.len() - needle.len()).find(|&i| &hay[i..i + needle.len()] == needle)
}

fn hex_decode(s: &str) -> Result<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        bail!("odd-length hex");
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(|e| anyhow!(e)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{identify_software, Pool, PoolIndex};

    #[test]
    fn identifies_pool_by_tag_without_outputs() {
        let index = PoolIndex::build(vec![Pool {
            name: "Foundry USA".to_string(),
            addresses: Vec::new(),
            tags: vec!["Foundry USA".to_string()],
        }]);

        let script_hex = "68656c6c6f20466f756e6472792055534120776f726c64".to_string();
        let pool = index.identify_by_tag(&script_hex).expect("pool by tag");
        assert_eq!(pool.name, "Foundry USA");
    }

    #[test]
    fn identifies_pool_by_output_address() {
        let index = PoolIndex::build(vec![Pool {
            name: "Solo CK".to_string(),
            addresses: vec!["bc1qexample".to_string()],
            tags: Vec::new(),
        }]);

        let outputs = vec!["bc1qexample".to_string()];
        let pool = index
            .identify_by_address(&outputs)
            .expect("pool by address");
        assert_eq!(pool.name, "Solo CK");
    }

    fn ascii_hex(s: &str) -> String {
        s.bytes().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn software_aggregate_detects_ckpool() {
        let hex = ascii_hex("padding ckpool /Foo Solo/");
        assert_eq!(identify_software(&hex), Some("ckpool-solo"));
    }

    #[test]
    fn software_aggregate_detects_sri_pool_tag() {
        let hex = ascii_hex("/Stratum V2 SRI Pool/");
        assert_eq!(identify_software(&hex), Some("SRI/SV2 solo"));
    }

    #[test]
    fn software_aggregate_detects_sri_miner_tag() {
        let hex = ascii_hex("/Stratum V2 SRI Miner/");
        assert_eq!(identify_software(&hex), Some("SRI/SV2 solo"));
    }

    #[test]
    fn software_aggregate_detects_generic_sri_substring() {
        let hex = ascii_hex("/foo SRI bar/");
        assert_eq!(identify_software(&hex), Some("SRI/SV2 solo"));
    }

    #[test]
    fn software_aggregate_detects_uuid_tagged_solo() {
        let hex = ascii_hex("/c7bd7dba-19c3-4d1e-8572-348bb7dd0ad6");
        assert_eq!(identify_software(&hex), Some("UUID-tagged solo"));
    }

    #[test]
    fn software_aggregate_prefers_sri_over_uuid() {
        let hex = ascii_hex("/foo SRI bar/c7bd7dba-19c3-4d1e-8572-348bb7dd0ad6");
        assert_eq!(identify_software(&hex), Some("SRI/SV2 solo"));
    }

    #[test]
    fn software_aggregate_returns_none_for_unrelated() {
        let hex = ascii_hex("/some random tag/");
        assert_eq!(identify_software(&hex), None);
    }
}
