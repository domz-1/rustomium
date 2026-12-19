//! Reproducible performance micro-benchmarks for Rustomium core subsystems.

use std::time::Instant;

use rustomium_core::{OmniboxResolver, SearchEngine};
use rustomium_shield::{ShieldDecision, ShieldEngine};
use rustomium_storage::BrowserStore;
use rustomium_tabs::TabManager;

fn main() -> anyhow::Result<()> {
    // 1. Shield throughput (EasyList + tracking param stripping + HTTPS upgrade)
    let mut shield = ShieldEngine::with_defaults();
    let urls = [
        "https://doubleclick.net/pagead/ad.js",
        "http://example.com/article?utm_source=x&utm_medium=y&id=42",
        "https://www.google-analytics.com/analytics.js",
        "https://github.com/domz-1/rustomium",
        "https://connect.facebook.net/en_US/fbevents.js",
    ];
    let shield_iters = 100_000_u32;
    let t0 = Instant::now();
    let mut blocked = 0_usize;
    for i in 0..shield_iters {
        let decision = shield.evaluate(urls[(i as usize) % urls.len()], Some("example.com"));
        if matches!(decision, ShieldDecision::Block { .. }) {
            blocked += 1;
        }
    }
    let shield_elapsed = t0.elapsed();
    let shield_rps = f64::from(shield_iters) / shield_elapsed.as_secs_f64();
    println!(
        "shield_eval: {shield_iters} reqs in {shield_elapsed:.2?} ({shield_rps:.0} req/s, blocked={blocked})"
    );

    // 2. Omnibox resolution throughput
    let resolver = OmniboxResolver::new(SearchEngine::Google);
    let queries = [
        "rust programming language",
        "github.com/domz-1/rustomium",
        "localhost:3000/api",
        "https://example.org/docs?q=1",
    ];
    let omni_iters = 100_000_u32;
    let t1 = Instant::now();
    for i in 0..omni_iters {
        let _ = resolver.resolve(queries[(i as usize) % queries.len()]);
    }
    let omni_elapsed = t1.elapsed();
    let omni_rps = f64::from(omni_iters) / omni_elapsed.as_secs_f64();
    println!("omnibox_resolve: {omni_iters} ops in {omni_elapsed:.2?} ({omni_rps:.0} ops/s)");

    // 3. SQLite Storage history insert + search
    let store = BrowserStore::open_in_memory()?;
    let t2 = Instant::now();
    for i in 0..1_000_usize {
        store.record_visit(
            &format!("https://docs.rs/crate-{i}/latest"),
            &format!("Crate {i} Documentation"),
        )?;
    }
    let insert_elapsed = t2.elapsed();
    let t3 = Instant::now();
    let search_iters = 1_000_u32;
    for _ in 0..search_iters {
        let hits = store.search_history("crate-42", 10)?;
        assert!(!hits.is_empty());
    }
    let search_elapsed = t3.elapsed();
    let search_qps = f64::from(search_iters) / search_elapsed.as_secs_f64();
    println!(
        "storage_insert_1000: {insert_elapsed:.2?} | storage_search_1000: {search_elapsed:.2?} ({search_qps:.0} queries/s)"
    );

    // 4. Tab Manager 200-tab creation + idle RAM hibernation pass
    let mut tabs = TabManager::new();
    let t4 = Instant::now();
    for i in 0..200_i64 {
        let id = tabs.open_tab(format!("https://example.com/{i}"), None, false)?;
        let _ = tabs.navigate_tab(
            id,
            format!("https://example.com/{i}"),
            format!("Tab {i}"),
            100,
        );
    }
    let open_elapsed = t4.elapsed();
    let t5 = Instant::now();
    let suspended = tabs.suspend_idle_tabs(2_000, 900);
    let suspend_elapsed = t5.elapsed();
    let (active, susp_count, saved_mb) = tabs.ram_savings_summary();
    let suspended_len = suspended.len();
    println!(
        "tabs_open_200: {open_elapsed:.2?} | tabs_suspend_pass: {suspend_elapsed:.2?} (suspended={suspended_len}, active={active}, susp_total={susp_count}, est_saved_mb={saved_mb})"
    );

    Ok(())
}
