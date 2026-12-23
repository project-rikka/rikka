use std::fmt::Write as _;
use std::time::{Duration, Instant};

use crate::engine::{Built, Tested};
use crate::executor::{Executor, Origin};
use crate::store::Swept;

const SLOWEST: usize = 15;

pub(crate) fn summarize(built: &Built, executor: &Executor, begun: Instant, timings: bool) {
    if timings {
        show_slowest(built);
    }
    let failed: Vec<String> = built
        .tests
        .iter()
        .flat_map(|tested| {
            tested
                .outcomes
                .iter()
                .filter(|(outcome, _)| !outcome.passed())
                .map(|(outcome, _)| format!("{} {}", tested.label, outcome.name))
        })
        .collect();
    for name in &failed {
        eprintln!("failed: {name}");
    }
    let count = |wanted: fn(&Origin) -> bool| {
        built
            .steps
            .iter()
            .filter(|step| wanted(&step.origin))
            .count()
    };
    let mut line = match built.failures {
        0 => "finished".to_owned(),
        1 => "1 target failed".to_owned(),
        failures => format!("{failures} targets failed"),
    };
    let _ = write!(line, " in {:.1} s", begun.elapsed().as_secs_f64());
    if !built.tests.is_empty() {
        let total: usize = built.tests.iter().map(|tested| tested.outcomes.len()).sum();
        let _ = write!(
            line,
            ": {} tests passed, {} failed",
            total - failed.len(),
            failed.len()
        );
    }
    let _ = write!(
        line,
        "; {} steps run, {} from the cache, {} unchanged",
        count(|origin| matches!(origin, Origin::Executed(_))),
        count(|origin| *origin == Origin::Cached),
        count(|origin| *origin == Origin::Remembered),
    );
    if let Some((sent, received)) = executor.traffic() {
        let _ = write!(
            line,
            "; sent {:.1} MB, received {:.1} MB",
            megabytes(sent),
            megabytes(received)
        );
    }
    eprintln!("{line}");
}

fn show_slowest(built: &Built) {
    let mut slowest: Vec<_> = built.steps.iter().collect();
    slowest.sort_by_key(|step| {
        let worked = match step.origin {
            Origin::Executed(took) => took,
            Origin::Cached | Origin::Remembered => Duration::ZERO,
        };
        std::cmp::Reverse((worked, step.ended - step.started))
    });
    for step in slowest.into_iter().take(SLOWEST) {
        let worked = match step.origin {
            Origin::Executed(took) => format!("{:.2} s of work", took.as_secs_f64()),
            Origin::Cached => "from the cache".to_owned(),
            Origin::Remembered => "unchanged".to_owned(),
        };
        eprintln!(
            "{:7.2} s from {:7.2} s  {} ({worked})",
            (step.ended - step.started).as_secs_f64(),
            step.started.as_secs_f64(),
            step.label
        );
    }
}

pub(crate) fn swept(swept: &Swept) {
    if swept.files > 0 {
        eprintln!(
            "removed {} unused files ({:.1} MB) from the cache",
            swept.files,
            megabytes(swept.bytes)
        );
    }
}

pub(crate) fn junit(tests: &[Tested]) -> String {
    let mut report = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites>\n");
    for tested in tests {
        let failures = tested
            .outcomes
            .iter()
            .filter(|(outcome, _)| !outcome.passed())
            .count();
        let suite = escape(&tested.label);
        let _ = writeln!(
            report,
            "<testsuite name=\"{suite}\" tests=\"{}\" failures=\"{failures}\">",
            tested.outcomes.len()
        );
        for (outcome, log) in &tested.outcomes {
            let _ = write!(
                report,
                "<testcase name=\"{}\" classname=\"{suite}\" time=\"{:.6}\">",
                escape(&outcome.name),
                outcome.took.as_secs_f64()
            );
            if !outcome.passed() {
                let reason = match outcome.timed_out() {
                    true => "timed out".to_owned(),
                    false => format!("exit code {}", outcome.status),
                };
                let _ = write!(
                    report,
                    "<failure message=\"{reason}\">{}</failure>",
                    escape(log.as_deref().unwrap_or_default())
                );
            }
            report.push_str("</testcase>\n");
        }
        report.push_str("</testsuite>\n");
    }
    report.push_str("</testsuites>\n");
    report
}

fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\n' | '\t' => escaped.push(letter),
            letter if letter.is_control() => {}
            letter => escaped.push(letter),
        }
    }
    escaped
}

fn megabytes(bytes: u64) -> f64 {
    bytes as f64 / 1e6
}
