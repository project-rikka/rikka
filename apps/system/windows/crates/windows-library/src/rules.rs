const PROGRAM_EXTENSION: &str = "exe";

const LINK_EXTENSIONS: &[&str] = &["url", "htm", "html", "mht"];

const DOCUMENT_EXTENSIONS: &[&str] = &[
    "chm", "hlp", "pdf", "txt", "rtf", "doc", "docx", "odt", "md", "log", "xps",
];

const LINK_SCHEMES: &[&str] = &["http://", "https://", "ftp://", "www."];

const UNINSTALL_FRAGMENTS: &[&str] = &[
    "uninstall",
    "uninst",
    "deinstall",
    "désinstall",
    "desinstal",
    "アンインストール",
    "卸载",
];

const UNINSTALL_LEADING_WORDS: &[&str] = &["remove"];

const UNINSTALL_EXECUTABLE_PREFIXES: &[&str] = &["unins", "unwise", "uninst"];

const DOCUMENT_WORDS: &[&str] = &[
    "readme",
    "manual",
    "help",
    "documentation",
    "docs",
    "license",
    "licence",
    "eula",
    "changelog",
    "faq",
    "website",
    "homepage",
];

const DOCUMENT_PHRASES: &[&[&str]] = &[
    &["read", "me"],
    &["release", "notes"],
    &["web", "site"],
    &["user", "guide"],
    &["user", "manual"],
];

const GENERIC_NAMES: &[&str] = &["play", "launch", "launcher", "start", "run", "game"];

const SYSTEM_FOLDER: &str = "c:\\windows\\";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rejection {
    Unreadable,
    Unresolved,
    Missing,
    NotProgram,
    System,
    Uninstaller,
    Documentation,
    Link,
    Duplicate,
}

pub(crate) fn by_extension(file_name: &str) -> Option<Rejection> {
    let Some((_, extension)) = file_name.rsplit_once('.') else {
        return Some(Rejection::NotProgram);
    };
    let extension = extension.to_lowercase();
    match extension.as_str() {
        PROGRAM_EXTENSION => None,
        extension if LINK_EXTENSIONS.contains(&extension) => Some(Rejection::Link),
        extension if DOCUMENT_EXTENSIONS.contains(&extension) => Some(Rejection::Documentation),
        _ => Some(Rejection::NotProgram),
    }
}

pub(crate) fn is_system(windows_path: &str) -> bool {
    windows_path.to_lowercase().starts_with(SYSTEM_FOLDER)
}

pub(crate) fn by_name(name: &str, executable_stem: &str) -> Option<Rejection> {
    let lowered = name.to_lowercase();
    let words = words(&lowered);
    let uninstaller = UNINSTALL_FRAGMENTS
        .iter()
        .any(|fragment| lowered.contains(fragment))
        || words
            .first()
            .is_some_and(|first| UNINSTALL_LEADING_WORDS.contains(first))
        || {
            let stem = executable_stem.to_lowercase();
            UNINSTALL_EXECUTABLE_PREFIXES
                .iter()
                .any(|prefix| stem.starts_with(prefix))
        };
    if uninstaller {
        return Some(Rejection::Uninstaller);
    }
    let documentation = words.iter().any(|word| DOCUMENT_WORDS.contains(word))
        || DOCUMENT_PHRASES
            .iter()
            .any(|phrase| words.windows(phrase.len()).any(|window| window == *phrase));
    documentation.then_some(Rejection::Documentation)
}

pub(crate) fn by_arguments(arguments: &[String]) -> Option<Rejection> {
    arguments.iter().find_map(|argument| {
        let lowered = argument.trim_matches('"').to_lowercase();
        if LINK_SCHEMES
            .iter()
            .any(|scheme| lowered.starts_with(scheme))
        {
            return Some(Rejection::Link);
        }
        let extension = lowered.rsplit_once('.')?.1;
        DOCUMENT_EXTENSIONS
            .contains(&extension)
            .then_some(Rejection::Documentation)
    })
}

pub(crate) fn is_generic_name(name: &str) -> bool {
    GENERIC_NAMES.contains(&name.trim().to_lowercase().as_str())
}

fn words(lowered: &str) -> Vec<&str> {
    lowered
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect()
}
