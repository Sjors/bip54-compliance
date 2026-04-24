//! BIP54 coinbase-compliance scan over a height range.

use std::collections::HashMap;

use anyhow::{Context, Result};
use serde_json::json;

use crate::pools::PoolIndex;
use crate::rpc::RpcClient;

/// Difficulty-1 nBits on testnet4: blocks with this target are mined trivially
/// thanks to the 20-minute reset rule and are skipped from the analysis.
pub const POW_LIMIT_NBITS: u32 = 0x1d00_ffff;

#[derive(Default, Debug, Clone)]
pub struct Tally {
    pub total: u64,
    pub compliant: u64,
}

pub struct ScanResult {
    pub start_height: u64,
    pub end_height: u64,
    pub skipped_diff1: u64,
    pub by_pool: HashMap<String, Tally>,
}

/// Scan `start_height..=end_height`, attribute each scanned block to a pool and
/// tally BIP54 compliance.
pub fn scan(
    rpc: &RpcClient,
    pool_index: &PoolIndex,
    start_height: u64,
    end_height: u64,
    skip_min_difficulty: bool,
    progress_every: u64,
) -> Result<ScanResult> {
    let mut by_pool: HashMap<String, Tally> = HashMap::new();
    let mut skipped_diff1: u64 = 0;
    let mut total_scanned: u64 = 0;

    for h in start_height..=end_height {
        let hash = rpc.call("getblockhash", json!([h]))?;
        let block = rpc.call("getblock", json!([hash, 1]))?;
        let bits_str = block["bits"].as_str().context("bits")?;
        let bits = u32::from_str_radix(bits_str, 16).context("parse bits")?;
        if skip_min_difficulty && bits == POW_LIMIT_NBITS {
            skipped_diff1 += 1;
            if progress_every > 0 && h % progress_every == 0 {
                eprintln!("  height {h}: ... ({skipped_diff1} diff-1 skipped so far)");
            }
            continue;
        }
        let coinbase = &block["coinbase_tx"];
        let locktime = coinbase["locktime"]
            .as_u64()
            .context("coinbase_tx.locktime")?;
        let seq = coinbase["sequence"]
            .as_u64()
            .context("coinbase_tx.sequence")?;
        let script_hex = coinbase["coinbase"].as_str().unwrap_or("");

        // BIP54: coinbase locktime encodes height-1 AND vin[0].sequence is
        // non-final, so the locktime is actually enforced and coinbase txids
        // are unique.
        let compliant = locktime + 1 == h && seq < 0xffff_ffff;

        let pool_name = if let Some(pool) = pool_index.identify_by_tag(script_hex) {
            pool.name.clone()
        } else {
            let block_hash = hash.as_str().context("getblockhash result")?;
            let coinbase_txid = block["tx"]
                .as_array()
                .context("tx array")?
                .first()
                .and_then(|txid| txid.as_str())
                .context("tx[0]")?;
            let out_addrs = coinbase_output_addresses(rpc, coinbase_txid, block_hash)?;
            pool_index
                .identify_by_address(&out_addrs)
                .map(|p| p.name.clone())
                .or_else(|| crate::pools::identify_software(script_hex).map(String::from))
                .unwrap_or_else(|| "(unknown)".to_string())
        };

        let t = by_pool.entry(pool_name).or_default();
        t.total += 1;
        if compliant {
            t.compliant += 1;
        }
        total_scanned += 1;

        if progress_every > 0 && h % progress_every == 0 {
            eprintln!("  height {h}: scanned {total_scanned}, diff-1 skipped {skipped_diff1}");
        }
    }

    Ok(ScanResult {
        start_height,
        end_height,
        skipped_diff1,
        by_pool,
    })
}

fn coinbase_output_addresses(
    rpc: &RpcClient,
    coinbase_txid: &str,
    block_hash: &str,
) -> Result<Vec<String>> {
    let coinbase_tx = rpc.call(
        "getrawtransaction",
        json!([coinbase_txid, true, block_hash]),
    )?;
    let mut out_addrs = Vec::new();
    if let Some(vout) = coinbase_tx["vout"].as_array() {
        for o in vout {
            if let Some(address) = o["scriptPubKey"]["address"].as_str() {
                out_addrs.push(address.to_string());
            }
        }
    }
    Ok(out_addrs)
}
