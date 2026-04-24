//! Per-pool compliance table printer.

use chrono::NaiveDate;

use crate::analysis::ScanResult;

pub fn print_report(
    network: &str,
    result: &ScanResult,
    start_date: NaiveDate,
    end_date: NaiveDate,
) {
    println!();
    println!("BIP54 coinbase compliance on {network}");
    println!("Range: {start_date} .. {end_date} (UTC, end exclusive)");
    if network == "testnet4" {
        println!(
            "Heights: {} ..= {}  (skipped {} difficulty-1 blocks)",
            result.start_height, result.end_height, result.skipped_diff1
        );
    } else {
        println!("Heights: {} ..= {}", result.start_height, result.end_height);
    }
    println!();

    let mut rows: Vec<(&String, &crate::analysis::Tally)> = result.by_pool.iter().collect();
    rows.sort_by(|a, b| b.1.total.cmp(&a.1.total).then_with(|| a.0.cmp(b.0)));

    let name_w = rows
        .iter()
        .map(|(n, _)| n.len())
        .chain(std::iter::once("Pool".len()))
        .max()
        .unwrap_or(20)
        .max(20);

    println!(
        "{:<nw$}  {:>8}  {:>10}  {:>6}",
        "Pool",
        "blocks",
        "compliant",
        "%",
        nw = name_w
    );
    let sep = "-".repeat(name_w + 2 + 8 + 2 + 10 + 2 + 6);
    println!("{sep}");
    let mut total_total = 0u64;
    let mut total_compliant = 0u64;
    for (name, t) in &rows {
        let pct = pct(t.compliant, t.total);
        println!(
            "{:<nw$}  {:>8}  {:>10}  {:>6.1}",
            name,
            t.total,
            t.compliant,
            pct,
            nw = name_w
        );
        total_total += t.total;
        total_compliant += t.compliant;
    }
    println!("{sep}");
    println!(
        "{:<nw$}  {:>8}  {:>10}  {:>6.1}",
        "TOTAL",
        total_total,
        total_compliant,
        pct(total_compliant, total_total),
        nw = name_w
    );
}

fn pct(num: u64, denom: u64) -> f64 {
    if denom == 0 {
        0.0
    } else {
        100.0 * (num as f64) / (denom as f64)
    }
}
