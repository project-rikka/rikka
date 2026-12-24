use std::collections::BTreeMap;
use std::fmt::{self, Write as _};

use crate::memory::Memory;

const DERIVED: &str = "<!-- Written by the Rikka ADE from the notes beside it. Anything typed here is overwritten. -->";

const NONE: &str = "_Nothing has been noted about this project yet._";

const WHOLE_PROJECT: &str = "whole project";

const AREA_DEPTH: usize = 2;

pub(crate) fn names(memories: &[Memory]) -> String {
    if memories.is_empty() {
        return NONE.to_owned();
    }

    let mut areas: BTreeMap<Option<&str>, Vec<&str>> = BTreeMap::new();
    for memory in memories {
        areas
            .entry(memory.about().map(area))
            .or_default()
            .push(memory.name());
    }

    areas
        .iter()
        .map(|(area, names)| format!("- {}: {}", area.unwrap_or(WHOLE_PROJECT), names.join(", ")))
        .collect::<Vec<String>>()
        .join("\n")
}

pub(crate) fn file(memories: &[Memory]) -> String {
    format!("{DERIVED}\n\n# Project memory\n\n{}\n", described(memories))
}

fn area(about: &str) -> &str {
    about
        .match_indices('/')
        .nth(AREA_DEPTH - 1)
        .map_or(about, |(end, _)| &about[..end])
}

fn described(memories: &[Memory]) -> String {
    if memories.is_empty() {
        return NONE.to_owned();
    }

    let mut index = String::new();
    write_index(&mut index, memories).expect("writing to a String cannot fail");
    index.trim_end().to_owned()
}

fn write_index(out: &mut String, memories: &[Memory]) -> fmt::Result {
    let mut heading: Option<&str> = None;
    for memory in memories {
        if memory.about() != heading {
            heading = memory.about();
            if let Some(about) = heading {
                if !out.is_empty() {
                    out.push('\n');
                }
                writeln!(out, "## {about}\n")?;
            }
        }
        writeln!(
            out,
            "- [{}]({}) — {}",
            titled(memory.title()),
            target(memory.name()),
            memory.description()
        )?;
    }
    Ok(())
}

fn titled(title: &str) -> String {
    title.replace('[', "\\[").replace(']', "\\]")
}

fn target(name: &str) -> String {
    let file = format!("{name}.md");
    match file.contains([' ', '(', ')', '<', '>']) {
        false => file,
        true => format!("<{}>", file.replace(['<', '>'], "")),
    }
}
