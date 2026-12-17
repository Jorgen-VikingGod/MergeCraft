//! Times what clicking a commit costs: its details and the diff of its first file, the way the
//! UI loads them, for the newest commits of a repository.
//! `cargo run --release -p mergecraft-core --example select_bench -- <repo> [commits]`

use std::time::Instant;

use mergecraft_core::model::{DiffOptions, LogFilter, LogOptions};
use mergecraft_core::{queries, runner};

#[tokio::main(flavor = "multi_thread")]
async fn main() {
    let mut args = std::env::args().skip(1);
    let repo = args.next().unwrap_or_else(|| ".".to_owned());
    let count: usize = args.next().and_then(|n| n.parse().ok()).unwrap_or(20);
    let log = queries::log_filtered(
        &repo,
        count,
        true,
        None,
        &LogFilter::default(),
        &LogOptions::default(),
    )
    .await
    .expect("log");
    let (mut total_ms, mut total_spawns) = (0.0, 0);
    for commit in &log.commits {
        let started = Instant::now();
        let (files, spawns) = runner::count_spawns(async {
            let detail = queries::commit_detail(&repo, &commit.sha)
                .await
                .expect("detail");
            if let Some(file) = detail.files.first() {
                queries::commit_diff_from(
                    &repo,
                    detail.parents.first().map(String::as_str),
                    &detail.sha,
                    &file.path,
                    file.orig_path.as_deref(),
                    &DiffOptions::with_context(3),
                )
                .await
                .expect("diff");
            }
            detail.files.len()
        })
        .await;
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        total_ms += ms;
        total_spawns += spawns;
        println!(
            "{}: {files} files, {spawns} git processes, {ms:.0} ms",
            &commit.sha[..10]
        );
    }
    let n = log.commits.len().max(1) as f64;
    println!(
        "average: {:.1} git processes, {:.1} ms per commit",
        total_spawns as f64 / n,
        total_ms / n
    );
}
