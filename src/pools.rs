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

/// Load the pool list either from a local file or by HTTP GET.
pub fn load(pools_url: &str, pools_file: Option<&Path>) -> Result<PoolIndex> {
    let json = match pools_file {
        Some(p) => fs::read_to_string(p).with_context(|| format!("reading {}", p.display()))?,
        None => {
            eprintln!("Fetching pool list from {pools_url}");
            reqwest::blocking::get(pools_url)?
                .error_for_status()?
                .text()?
        }
    };
    let pools: Vec<Pool> = serde_json::from_str(&json).context("parsing pools-v2.json")?;
    Ok(PoolIndex::build(pools))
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
    use super::{Pool, PoolIndex};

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
}
