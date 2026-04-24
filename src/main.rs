// Measure BIP54 coinbase compliance per mining pool on mainnet or testnet4.
//
// BIP54 requires the coinbase to encode block height in nLockTime
// (locktime == height - 1) and have a non-final input sequence
// (vin[0].sequence < 0xffffffff) so the locktime is enforced. This makes
// coinbase txids unique.
//
// We talk to a local bitcoind via JSON-RPC and attribute each block to a pool
// using the mempool/mining-pools `pools-v2.json` list. On testnet4 we skip the
// difficulty-reset blocks at the minimum target.

mod analysis;
mod cli;
mod pools;
mod report;
mod rpc;

use anyhow::{bail, Context, Result};
use clap::Parser;
use serde_json::json;

use crate::cli::Args;
use crate::rpc::{
    default_cookie_path, ensure_minimum_core_version, find_first_height_at_or_after,
    read_cookie_auth, RpcClient,
};

fn main() -> Result<()> {
    let args = Args::parse();
    let network = cli::normalize_network(&args.network)?;
    let network_display = cli::network_display_name(network);
    let rpc_url = args
        .rpc_url
        .clone()
        .unwrap_or_else(|| cli::default_rpc_url(network).to_string());

    let range = cli::resolve_range(&args)?;

    // Resolve RPC auth.
    let auth = match (&args.rpc_user, &args.rpc_password) {
        (Some(u), Some(p)) => format!("{u}:{p}"),
        (None, None) => {
            let path = args
                .cookie_file
                .clone()
                .unwrap_or_else(|| default_cookie_path(network));
            read_cookie_auth(&path)?
        }
        _ => bail!("--rpc-user and --rpc-password must be set together"),
    };
    let rpc = RpcClient::new(rpc_url.clone(), auth)?;

    // Sanity-check chain.
    let info = rpc.call("getblockchaininfo", json!([]))?;
    let chain = info["chain"].as_str().unwrap_or("");
    if chain != network {
        bail!(
            "bitcoind reports chain={chain:?}, refusing to run (expected {network:?}). \
             Point --rpc-url at a {network_display} node."
        );
    }
    let network_info = rpc.call("getnetworkinfo", json!([]))?;
    let version = network_info["version"].as_i64().context("version")?;
    ensure_minimum_core_version(version)?;
    let tip: u64 = info["blocks"].as_u64().context("blocks")?;
    eprintln!(
        "Connected to {} ({network_display}), tip height {}",
        rpc_url, tip
    );

    // Pool list.
    let pools_extra = if args.pools_extra_file.is_empty() {
        None
    } else {
        Some(std::path::PathBuf::from(&args.pools_extra_file))
    };
    let pool_index = pools::load(
        &args.pools_url,
        args.pools_file.as_deref(),
        pools_extra.as_deref(),
    )?;
    eprintln!("Loaded {} pools", pool_index.len());

    // Height range.
    let start_height = find_first_height_at_or_after(&rpc, tip, range.start_unix())?;
    if start_height > tip {
        bail!("no blocks at/after start date");
    }
    let end_height_exclusive = find_first_height_at_or_after(&rpc, tip, range.end_unix())?;
    let end_height = end_height_exclusive.saturating_sub(1).min(tip);
    if end_height < start_height {
        bail!("no blocks in requested range");
    }
    eprintln!(
        "Scanning heights {} ..= {} ({} blocks)",
        start_height,
        end_height,
        end_height - start_height + 1
    );

    let result = analysis::scan(
        &rpc,
        &pool_index,
        start_height,
        end_height,
        network == "testnet4",
        args.progress_every,
    )?;

    report::print_report(network_display, &result, range.start, range.end);
    Ok(())
}
