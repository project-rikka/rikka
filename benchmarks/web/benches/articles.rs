use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use mdream::types::{
    CleanConfig, FilterConfig, FrontmatterConfig, HtmlToMarkdownOptions, IsolateMainConfig,
    PluginConfig, TailwindConfig,
};
use rikka_html::Article;
use url::Url;

const SAMPLE_TIME: Duration = Duration::from_millis(200);
const WRITE: &str = "--write";
const ADDRESS: &str = "https://example.com/page";
const EXCLUDED: [&str; 12] = [
    "form", "fieldset", "object", "embed", "footer", "aside", "iframe", "input", "textarea",
    "select", "button", "nav",
];

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let writes = arguments.iter().any(|argument| argument == WRITE);
    let pages: Vec<PathBuf> = arguments
        .iter()
        .filter(|argument| *argument != WRITE)
        .map(PathBuf::from)
        .collect();
    if pages.is_empty() {
        eprintln!("usage: articles [{WRITE}] <page.html>...");
        std::process::exit(2);
    }

    let address = Url::parse(ADDRESS).expect("address should parse");
    let rikka = |html: &str| Article::read(html, &address).into_markdown();
    let mdream = |html: &str| mdream::html_to_markdown(html, minimal());
    println!(
        "{:<24} {:>9} {:>11} {:>11} {:>11} {:>11}",
        "page", "html", "rikka", "mdream", "rikka MB/s", "mdream MB/s"
    );
    for page in pages {
        let html = std::fs::read_to_string(&page).expect("page should be readable UTF-8");
        let ours = rikka(&html);
        let theirs = mdream(&html);
        if writes {
            write(&page, "rikka.md", &ours);
            write(&page, "mdream.md", &theirs);
        }
        println!(
            "{:<24} {:>9} {:>11} {:>11} {:>11.0} {:>11.0}",
            page.file_stem().unwrap_or_default().to_string_lossy(),
            html.len(),
            ours.len(),
            theirs.len(),
            speed(&html, rikka),
            speed(&html, mdream),
        );
    }
}

fn minimal() -> HtmlToMarkdownOptions {
    HtmlToMarkdownOptions::default()
        .with_origin("https://example.com")
        .with_clean(CleanConfig::all())
        .with_plugins(PluginConfig {
            isolate_main: Some(IsolateMainConfig),
            frontmatter: Some(FrontmatterConfig::default()),
            filter: Some(FilterConfig::exclude(&EXCLUDED)),
            tailwind: Some(TailwindConfig),
            ..PluginConfig::default()
        })
}

fn speed(html: &str, convert: impl Fn(&str) -> String) -> f64 {
    let mut fastest = Duration::MAX;
    let begun = Instant::now();
    while begun.elapsed() < SAMPLE_TIME {
        let started = Instant::now();
        black_box(convert(black_box(html)));
        fastest = fastest.min(started.elapsed());
    }
    html.len() as f64 / 1e6 / fastest.as_secs_f64()
}

fn write(page: &Path, extension: &str, markdown: &str) {
    std::fs::write(page.with_extension(extension), markdown).expect("page folder is writable");
}
