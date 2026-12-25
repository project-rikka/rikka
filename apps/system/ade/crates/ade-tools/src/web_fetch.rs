use std::fmt::Write;
use std::path::Path;
use std::sync::Arc;

use ade_web::{Content, Page, Room, Shown, Web};
use rikka_agent::{Function, Reply};
use rikka_file_edit::Files;
use rikka_llm::{Tool, Value};
use rikka_prompt::{Facts, Prompt};
use serde::Deserialize;

use crate::error::{Error, Result};
use crate::limits::most;
use crate::unseen;

const FOLDER: &str = "web";

#[derive(Debug, Deserialize)]
struct Args {
    url: String,
}

pub(crate) fn declare(
    web: &Web,
    files: &Arc<Files>,
    prompt: &Prompt,
    facts: &Facts,
) -> Result<Function> {
    let tool = Tool::new(prompt.name())
        .description(prompt.body(facts)?)
        .string("url", prompt.param("url", facts)?)
        .build()
        .map_err(|error| Error::Undeclarable {
            name: prompt.name().to_owned(),
            reason: error.to_string(),
        })?;
    let room = Room {
        whole: most(prompt, "whole_bytes")?,
        start: most(prompt, "start_bytes")?,
        headings: most(prompt, "headings")?,
    };
    let folder = files.root().join(unseen::TEMPORARY).join(FOLDER);

    let web = web.clone();
    let files = Arc::clone(files);
    Ok(Function::new(tool, move |input: Value| {
        let (web, files, folder) = (web.clone(), Arc::clone(&files), folder.clone());
        async move {
            let args: Args = serde_json::from_value(input)
                .map_err(|error| format!("invalid arguments: {error}"))?;
            unseen::make(&folder)
                .map_err(|error| format!("failed to make {}: {error}", folder.display()))?;
            let page = web
                .read(&args.url, &folder, room)
                .await
                .map_err(|error| error.to_string())?;
            Ok::<Reply, String>(Reply::new(told(&page, |path| files.relative_path(path))))
        }
    }))
}

fn told(page: &Page, place: impl Fn(&Path) -> String) -> String {
    let mut told = page.address.clone();
    if let Some(from) = &page.redirected_from {
        let _ = write!(told, " (redirected from {from})");
    }
    if let Some(published) = &page.published {
        let _ = write!(told, "\nPublished: {published}");
    }
    let original = place(&page.original);
    match &page.content {
        Content::Text { path, shown, pages } => {
            let path = place(path);
            if path != original {
                let _ = write!(told, "\nOriginal: {original}");
            }
            if let Some(pages) = pages {
                let _ = write!(told, "\nPages: {pages}");
            }
            show(&mut told, shown, &path);
        }
        Content::Scripted { text } => {
            let title = page.title.as_deref().unwrap_or("The page");
            let _ = write!(
                told,
                "\nOriginal: {original}\n\n{title} holds next to no text of its own, so scripts \
                 probably draw it: open it in a browser."
            );
            if !text.is_empty() {
                let _ = write!(told, "\n\n{text}");
            }
        }
        Content::Scanned { pages, renderer } => {
            let _ = write!(
                told,
                "\n\nThis PDF of {pages} pages is saved as {original}, but it has no text layer. \
                 Turn the pages you need into pictures and look at those: \
                 `{} -r 110 -png -f <first> -l <last> {original} <output prefix>`.",
                renderer.display()
            );
        }
        Content::Picture => {
            let _ = write!(told, "\n\nThis is a picture, saved as {original}.");
        }
        Content::Other { media, bytes } => {
            let media = match media.as_str() {
                "" => "a file of an unstated kind",
                media => media,
            };
            let _ = write!(
                told,
                "\n\nThis is {media} rather than text: {bytes} bytes, saved as {original}."
            );
        }
    }
    told
}

fn show(told: &mut String, shown: &Shown, path: &str) {
    match shown {
        Shown::Whole(text) => {
            let _ = write!(told, "\n\n{text}");
        }
        Shown::Start {
            text,
            bytes,
            lines,
            outline,
        } => {
            let _ = write!(
                told,
                "\nWhole text: {path} ({bytes} bytes, {lines} lines); only its start is below."
            );
            if !outline.headings.is_empty() {
                told.push_str("\n\nHeadings by line:");
                for heading in &outline.headings {
                    let _ = write!(told, "\n{}: {}", heading.line, heading.text);
                }
                if outline.omitted > 0 {
                    let _ = write!(told, "\n… and {} more", outline.omitted);
                }
            }
            let _ = write!(told, "\n\nStart:\n\n{text}\n…");
        }
    }
}
