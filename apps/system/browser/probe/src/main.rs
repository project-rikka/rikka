use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use clap::Parser;
use futures_util::StreamExt;
use rikka_theme::{Theme, builtin_themes};
use rikka_web::{
    Event, Preferences, Runtime, RuntimeEvent, Session, SessionSettings, SnapshotRegion, World,
};
use serde_json::{Value, json};

const METRICS: &str = include_str!("../scripts/metrics.js");
const STARTUP: Duration = Duration::from_secs(45);
const ARRIVAL: Duration = Duration::from_secs(45);
const SETTLE: Duration = Duration::from_secs(3);
const WORLD: &str = "rikka-probe";
const CONTENT_CONSOLE: &str = "devtools.console.stdout.content";
const CHROME_CONSOLE: &str = "devtools.console.stdout.chrome";

#[derive(Parser)]
#[command(about = "Captures web pages restyled by the browser's page theme and scores them")]
struct Arguments {
    #[arg(long, default_value = "rikka")]
    theme: String,
    #[arg(long)]
    out: PathBuf,
    #[arg(long, help = "Capture without the page theme, for comparison")]
    plain: bool,
    #[arg(long, help = "Capture the whole document instead of the viewport")]
    full: bool,
    #[arg(long, default_value_t = 1280)]
    width: u32,
    #[arg(long, default_value_t = 900)]
    height: u32,
    #[arg(required = true)]
    urls: Vec<String>,
}

fn theme_named(slug: &str) -> Result<Theme, String> {
    builtin_themes()
        .iter()
        .find(|spec| spec.slug == slug)
        .map(Theme::from_spec)
        .ok_or_else(|| {
            let known: Vec<&str> = builtin_themes()
                .iter()
                .map(|spec| spec.slug.as_str())
                .collect();
            format!(
                "unknown theme {slug}; built-in themes: {}",
                known.join(", ")
            )
        })
}

fn file_stem(at: usize, url: &str) -> String {
    let readable: String = url
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .chars()
        .map(|char| {
            if char.is_ascii_alphanumeric() {
                char
            } else {
                '-'
            }
        })
        .take(60)
        .collect();
    format!("{at:02}-{}", readable.trim_matches('-'))
}

async fn started(runtime: &Runtime) -> Result<(), String> {
    let mut events = runtime.events().ok_or("runtime events already taken")?;
    tokio::time::timeout(STARTUP, async {
        while let Some(event) = events.next().await {
            match event {
                RuntimeEvent::Started { .. } => return Ok(()),
                RuntimeEvent::Exited(exit) => return Err(format!("engine exited: {exit:?}")),
                _ => {}
            }
        }
        Err("engine events ended".to_owned())
    })
    .await
    .map_err(|_| "engine did not start in time".to_owned())?
}

async fn arrived(session: &Session, url: &str) -> Result<(), String> {
    let mut events = session.events().ok_or("session events already taken")?;
    session.load(url.to_owned());
    tokio::time::timeout(ARRIVAL, async {
        while let Some(event) = events.next().await {
            match event {
                Event::PageStopped { .. } if session.page().uri != "about:blank" => return Ok(()),
                Event::LoadError(failure) => return Err(format!("{:?}", failure.error)),
                Event::Closed(reason) => return Err(format!("session closed: {reason:?}")),
                _ => {}
            }
        }
        Err("session events ended".to_owned())
    })
    .await
    .map_err(|_| "page did not finish loading in time".to_owned())?
}

async fn probe(
    runtime: &Runtime,
    arguments: &Arguments,
    theme: &Theme,
    at: usize,
    url: &str,
) -> Result<Value, String> {
    let session = runtime
        .session(SessionSettings::new().size(arguments.width, arguments.height))
        .map_err(|error| error.to_string())?;
    arrived(&session, url).await?;
    tokio::time::sleep(SETTLE).await;
    let palette = theme.opaque_palette();
    let input = json!({ "background": palette.background.to_hex() });
    let metrics = session
        .evaluate(format!("({METRICS})({input})"), &World::isolated(WORLD))
        .await
        .map_err(|error| format!("failed to score the page: {error}"))?;
    let region = match arguments.full {
        true => SnapshotRegion::Document,
        false => SnapshotRegion::Visible,
    };
    let snapshot = session
        .snapshot(region, None)
        .await
        .map_err(|error| format!("failed to capture the page: {error}"))?;
    let picture = arguments.out.join(format!("{}.png", file_stem(at, url)));
    std::fs::write(&picture, &snapshot.png)
        .map_err(|error| format!("failed to write {}: {error}", picture.display()))?;
    Ok(json!({ "url": url, "picture": picture, "metrics": metrics }))
}

fn report(out: &Path, entries: &[Value]) -> Result<(), String> {
    let path = out.join("report.json");
    let text = serde_json::to_string_pretty(entries).map_err(|error| error.to_string())?;
    std::fs::write(&path, text)
        .map_err(|error| format!("failed to write {}: {error}", path.display()))
}

async fn run(arguments: Arguments) -> Result<(), String> {
    let theme = theme_named(&arguments.theme)?;
    std::fs::create_dir_all(&arguments.out)
        .map_err(|error| format!("failed to create {}: {error}", arguments.out.display()))?;
    let themed = !arguments.plain;
    let preferences = Preferences::new()
        .system_appearance(&browser_restyle::system_appearance(&theme, themed))
        .set(CONTENT_CONSOLE, true)
        .set(CHROME_CONSOLE, true);
    let restyler = themed
        .then(|| browser_restyle::restyler(&theme, &[]))
        .transpose()
        .map_err(|error| format!("failed to prepare the page theme: {error}"))?;
    let runtime = Runtime::builder()
        .preferences(preferences)
        .restyler(restyler)
        .start()
        .map_err(|error| error.to_string())?;
    started(&runtime).await?;
    let mut entries = Vec::new();
    for (at, url) in arguments.urls.iter().enumerate() {
        let entry = match probe(&runtime, &arguments, &theme, at, url).await {
            Ok(entry) => entry,
            Err(error) => json!({ "url": url, "error": error }),
        };
        println!("{}", serde_json::to_string(&entry).unwrap_or_default());
        entries.push(entry);
    }
    report(&arguments.out, &entries)
}

fn main() -> ExitCode {
    let arguments = Arguments::parse();
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("failed to start the async runtime: {error}");
            return ExitCode::FAILURE;
        }
    };
    let outcome = runtime.block_on(run(arguments));
    rikka_web::wait_for_closed_runtimes();
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
