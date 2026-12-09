use std::process::Stdio;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use crate::host;
use crate::release::Bump;
use crate::release::git::BRANCH;
use crate::release::github::{REPOSITORY, gh};

const WORKFLOW: &str = "release.yml";

/// GitHub announces no id for a dispatched run, so it is found by the request id in its name.
const LOOKUP_INTERVAL: Duration = Duration::from_secs(3);

const LOOKUP_ATTEMPTS: u32 = 40;

const LISTED_RUNS: &str = "30";

const WATCH_INTERVAL: &str = "30";

#[derive(Debug, Deserialize)]
struct Run {
    #[serde(rename = "databaseId")]
    id: u64,
    #[serde(rename = "displayTitle")]
    title: String,
    url: String,
}

/// Starts the release workflow on the tip of main and follows it to its end.
pub(super) fn run(bump: &Bump, dry_run: bool) -> Result<()> {
    let request = request_id()?;
    host::run(
        gh()?
            .args([
                "workflow", "run", WORKFLOW, "--repo", REPOSITORY, "--ref", BRANCH,
            ])
            .args(["--field", &format!("bump={bump}")])
            .args(["--field", &format!("dry-run={dry_run}")])
            .args(["--field", &format!("request={request}")])
            .stdout(Stdio::null()),
    )?;
    let run = find(&request)?;
    println!("following {}", run.url);
    host::run(
        gh()?
            .args(["run", "watch", &run.id.to_string(), "--repo", REPOSITORY])
            .args(["--exit-status", "--interval", WATCH_INTERVAL]),
    )
    .with_context(|| format!("the release failed; see {}", run.url))
}

fn find(request: &str) -> Result<Run> {
    for _ in 0..LOOKUP_ATTEMPTS {
        let listed = host::output(
            gh()?
                .args(["run", "list", "--repo", REPOSITORY, "--workflow", WORKFLOW])
                .args(["--event", "workflow_dispatch", "--limit", LISTED_RUNS])
                .args(["--json", "databaseId,displayTitle,url"]),
        )?;
        let runs: Vec<Run> =
            serde_json::from_str(&listed).context("gh run list printed unexpected JSON")?;
        if let Some(run) = runs.into_iter().find(|run| run.title.contains(request)) {
            return Ok(run);
        }
        thread::sleep(LOOKUP_INTERVAL);
    }
    bail!("GitHub never listed the dispatched {WORKFLOW} run {request}")
}

fn request_id() -> Result<String> {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .context("the clock is before 1970")?;
    Ok(format!("{:x}-{:x}", since.as_nanos(), std::process::id()))
}
