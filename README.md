# bip54-compliance

Measure BIP54 coinbase compliance per mining pool on **mainnet** or
**testnet4**.

BIP54 (consensus cleanup) requires that the coinbase transaction encode the
block height in its `nLockTime` (`nLockTime == height - 1`) and have at least
one input with a non-final sequence (`vin[0].nSequence < 0xffffffff`) so the
locktime is actually enforced. This makes coinbase txids unique. This tool
reports the fraction of blocks whose coinbase already follows that rule,
broken down by mining pool.

## What it measures

For every block in the requested range:

1. On **testnet4**, skip blocks at minimum difficulty (`nBits == 0x1d00ffff`).
   The 20-minute difficulty-reset rule means a large share of blocks are mined
   trivially.
2. On **mainnet**, scan every block in the requested range.
3. Inspect the coinbase transaction:
   - Compliant if `tx.locktime == height - 1` **and**
     `tx.vin[0].sequence < 0xffffffff`.
4. Attribute the block to a pool using
   [`mempool/mining-pools`](https://github.com/mempool/mining-pools)
   `pools-v2.json` (matched first by coinbase scriptSig tag, then by output
   address).

The output is a per-pool table sorted by total scanned blocks.

## Networks

Supported networks:

- **mainnet** (`--network main`)
- **testnet4** (`--network testnet4`)

Testnet3, signet and regtest are rejected.

## Requirements

- A running `bitcoind` with RPC enabled on the target network.
- **Bitcoin Core v31.0 or newer**. The scanner uses `getblock` verbosity `1`
   with the new `coinbase_tx` field for speed, and only falls back to fetching
   the coinbase transaction when pool identification needs output addresses.
- Rust (stable).

## Build

```sh
cargo build --release
```

## Usage

```sh
# Default: from 2026-01-01 to now, mainnet, cookie auth at the platform's
# default Bitcoin data dir, RPC on 127.0.0.1:8332.
./target/release/bip54-compliance

# Testnet4 for a single calendar month (same network default, shown explicitly):
./target/release/bip54-compliance --network testnet4 --month 2026-03
```

Useful flags:

| Flag | Default | Description |
| ---- | ------- | ----------- |
| `--start-date YYYY-MM-DD` | `2026-01-01` | Inclusive UTC start date. |
| `--end-date YYYY-MM-DD`   | today (UTC) | Exclusive UTC end date. |
| `--month YYYY-MM`         | -           | Shortcut: that whole month (overrides start/end). |
| `--network main`          | `main`      | `main` or `testnet4`. |
| `--rpc-url URL`           | network-specific | Defaults to `http://127.0.0.1:48332` on testnet4 and `http://127.0.0.1:8332` on mainnet. |
| `--rpc-user`/`--rpc-password` | -      | Override cookie auth. |
| `--cookie-file PATH`      | network-specific | Used if user/pass not given. Mainnet defaults to the standard `.cookie` in the Bitcoin data dir; testnet4 defaults to `testnet4/.cookie`. |
| `--pools-url URL`         | mempool/mining-pools master | `pools-v2.json` source. |
| `--pools-file PATH`       | -           | Use a local `pools-v2.json` instead of fetching. |

## Output

```
BIP54 coinbase compliance on testnet4
Range: 2026-01-01 .. 2026-04-25 (UTC, end exclusive)
Heights: 116340 ..= 132165  (skipped 13920 difficulty-1 blocks)

Pool                    blocks   compliant       %
--------------------------------------------------
(unknown)                  947         573    60.5
MARA Pool                  566         169    29.9
Foundry USA                310           0     0.0
wiz                         52           0     0.0
SoloPool.com                19           0     0.0
Minerium                     6           0     0.0
ViaBTC                       5           0     0.0
Public Pool                  1           0     0.0
--------------------------------------------------
TOTAL                     1906         742    38.9
```
