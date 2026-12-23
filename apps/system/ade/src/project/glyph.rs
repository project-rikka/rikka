use std::path::Path;

use rikka_app::prelude::*;
use rikka_file_kind::{Format, Kind};

pub(crate) fn folder(open: bool) -> MaterialSymbol {
    match open {
        true => MaterialSymbol::FOLDER_OPEN,
        false => MaterialSymbol::FOLDER,
    }
}

pub(crate) fn folder_tint() -> Color {
    theme().bright_hue(Hue::Yellow)
}

pub(crate) fn file(path: &Path) -> MaterialSymbol {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if name.ends_with(".lock") || name == "flake.lock" {
        return MaterialSymbol::LOCK;
    }
    if name.starts_with(".env") {
        return MaterialSymbol::KEY;
    }
    if matches!(
        name.as_str(),
        "build" | "build.bazel" | "makefile" | "dockerfile" | "justfile" | "cargo.toml"
    ) {
        return MaterialSymbol::BUILD;
    }
    let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);
    match extension {
        "rs" | "c" | "h" | "cc" | "cpp" | "hpp" | "go" | "py" | "rb" | "java" | "kt" | "swift"
        | "cs" | "lua" | "php" | "zig" | "hs" | "ml" | "ex" | "exs" | "scala" | "dart" => {
            MaterialSymbol::CODE
        }
        "js" | "mjs" | "cjs" | "jsx" | "ts" | "mts" | "cts" | "tsx" => MaterialSymbol::JAVASCRIPT,
        "css" | "scss" | "sass" | "less" => MaterialSymbol::CSS,
        "html" | "htm" | "xhtml" | "vue" | "svelte" => MaterialSymbol::HTML,
        "sh" | "bash" | "zsh" | "fish" | "nu" => MaterialSymbol::TERMINAL,
        "json" | "jsonc" | "toml" | "yaml" | "yml" | "xml" | "ron" | "nix" | "bzl" | "ini"
        | "conf" | "cfg" => MaterialSymbol::DATA_OBJECT,
        "md" | "markdown" | "rst" | "adoc" => MaterialSymbol::ARTICLE,
        "txt" | "log" => MaterialSymbol::DESCRIPTION,
        "csv" | "tsv" | "sql" | "db" | "sqlite" => MaterialSymbol::TABLE_CHART,
        "svg" => MaterialSymbol::IMAGE,
        "zip" | "tar" | "gz" | "xz" | "zst" | "bz2" | "7z" | "rar" => MaterialSymbol::FOLDER_ZIP,
        "pdf" => MaterialSymbol::PICTURE_AS_PDF,
        "ttf" | "otf" | "woff" | "woff2" => MaterialSymbol::FONT_DOWNLOAD,
        _ => match Format::from_path(path).map(Format::kind) {
            Some(Kind::Picture) => MaterialSymbol::IMAGE,
            Some(Kind::Movie) => MaterialSymbol::MOVIE,
            Some(Kind::Sound) => MaterialSymbol::AUDIO_FILE,
            Some(Kind::Model) => MaterialSymbol::DEPLOYED_CODE,
            Some(Kind::Text) | None => MaterialSymbol::DRAFT,
        },
    }
}
