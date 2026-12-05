use std::collections::HashMap;

use crate::environment::{Expanded, expand};
use crate::error::Result;
use crate::extra::{self, ExtraData, KnownFolder};
use crate::header::{FORCE_NO_LINK_INFO, HAS_ID_LIST, HAS_LINK_INFO, HEADER_SIZE, Header};
use crate::id_list::{self, Entry, Segment};
use crate::known_folder::path_template;
use crate::link_info::{self, LinkInfo};
use crate::string_data::{self, StringData};
use crate::text::{Decoder, Text};

const SW_SHOWMAXIMIZED: u32 = 3;
const SW_SHOWMINNOACTIVE: u32 = 7;
const SEPARATOR: char = '\\';

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ShowCommand {
    #[default]
    Normal,
    Maximized,
    Minimized,
}

impl From<u32> for ShowCommand {
    fn from(value: u32) -> ShowCommand {
        match value {
            SW_SHOWMAXIMIZED => ShowCommand::Maximized,
            SW_SHOWMINNOACTIVE => ShowCommand::Minimized,
            _ => ShowCommand::Normal,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconLocation {
    pub path: String,
    pub index: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shortcut {
    pub target: Option<String>,
    pub relative_path: Option<String>,
    pub arguments: Option<String>,
    pub working_directory: Option<String>,
    pub icon: Option<IconLocation>,
    pub description: Option<String>,
    pub show_command: ShowCommand,
}

impl Shortcut {
    pub fn parse(data: &[u8], environment: &HashMap<String, String>) -> Result<Shortcut> {
        let header = Header::parse(data)?;
        let mut at = HEADER_SIZE;
        let mut items = Vec::new();
        if header.flags & HAS_ID_LIST != 0 {
            let (read, next) = id_list::read(data, at)?;
            items = read;
            at = next;
        }
        let mut link_info = LinkInfo::default();
        if header.flags & HAS_LINK_INFO != 0 && header.flags & FORCE_NO_LINK_INFO == 0 {
            let (read, next) = link_info::read(data, at)?;
            link_info = read;
            at = next;
        }
        let (strings, at) = string_data::read(data, at, header.flags)?;
        let extra = extra::read(data, at)?;
        let segments = id_list::segments(&items);
        let decoder = Decoder::for_texts(texts(&segments, &link_info, &strings, &extra));
        let text = |text: &Option<Text<'_>>| {
            text.as_ref()
                .map(|text| decoder.decode(text))
                .filter(|text| !text.is_empty())
        };
        let resolve = |candidates: Vec<String>| pick(candidates, environment);

        let target = resolve(
            [
                text(&extra.environment_target),
                link_info_target(&link_info, &decoder),
                id_list_target(&segments, extra.known_folder.as_ref(), &decoder),
            ]
            .into_iter()
            .flatten()
            .collect(),
        );
        let icon_path = resolve(
            [text(&extra.icon_environment), text(&strings.icon_location)]
                .into_iter()
                .flatten()
                .collect(),
        );
        let working_directory =
            text(&strings.working_directory).and_then(|path| pick(vec![path], environment));
        Ok(Shortcut {
            target,
            relative_path: text(&strings.relative_path),
            arguments: text(&strings.arguments),
            working_directory,
            icon: icon_path.map(|path| IconLocation {
                path,
                index: header.icon_index,
            }),
            description: text(&strings.name),
            show_command: ShowCommand::from(header.show_command),
        })
    }
}

fn texts<'t, 'a>(
    segments: &'t [Segment<'a>],
    link_info: &'t LinkInfo<'a>,
    strings: &'t StringData<'a>,
    extra: &'t ExtraData<'a>,
) -> impl Iterator<Item = &'t Text<'a>> {
    let segment_texts = segments.iter().filter_map(|segment| match &segment.entry {
        Entry::Drive(text) | Entry::Name(text) => Some(text),
        Entry::Root | Entry::Other => None,
    });
    let optional = [
        &link_info.local_base_path,
        &link_info.network_name,
        &link_info.common_path_suffix,
        &strings.name,
        &strings.relative_path,
        &strings.working_directory,
        &strings.arguments,
        &strings.icon_location,
        &extra.environment_target,
        &extra.icon_environment,
    ];
    segment_texts.chain(optional.into_iter().flatten())
}

fn pick(candidates: Vec<String>, environment: &HashMap<String, String>) -> Option<String> {
    let mut expanded: Vec<Expanded> = candidates
        .iter()
        .map(|candidate| expand(candidate, environment))
        .collect();
    let complete = expanded.iter().position(|candidate| candidate.complete);
    let chosen = complete.unwrap_or(0);
    (chosen < expanded.len()).then(|| expanded.swap_remove(chosen).text)
}

fn link_info_target(link_info: &LinkInfo<'_>, decoder: &Decoder) -> Option<String> {
    let base = link_info
        .local_base_path
        .as_ref()
        .or(link_info.network_name.as_ref())
        .map(|text| decoder.decode(text))
        .filter(|base| !base.is_empty())?;
    let suffix = link_info
        .common_path_suffix
        .as_ref()
        .map(|text| decoder.decode(text))
        .unwrap_or_default();
    Some(join(&base, &suffix))
}

fn join(base: &str, suffix: &str) -> String {
    match (suffix.is_empty(), base.ends_with(SEPARATOR)) {
        (true, _) => base.to_owned(),
        (false, true) => format!("{base}{suffix}"),
        (false, false) => format!("{base}{SEPARATOR}{suffix}"),
    }
}

fn id_list_target(
    segments: &[Segment<'_>],
    known_folder: Option<&KnownFolder>,
    decoder: &Decoder,
) -> Option<String> {
    let mut path = String::new();
    let mut anchored = false;
    let mut children = 0;
    let mut start = 0;
    if let Some(folder) = known_folder
        && let Some(template) = path_template(&folder.id)
    {
        template.clone_into(&mut path);
        anchored = true;
        start = folder.offset;
    }
    for segment in segments.iter().filter(|segment| segment.offset >= start) {
        match &segment.entry {
            Entry::Root if path.is_empty() => {}
            Entry::Drive(text) if path.is_empty() => {
                path = decoder.decode(text).trim_end_matches(SEPARATOR).to_owned();
                anchored = true;
            }
            Entry::Name(text) if anchored => {
                path.push(SEPARATOR);
                path.push_str(&decoder.decode(text));
                children += 1;
            }
            _ => return None,
        }
    }
    if !anchored {
        return None;
    }
    if children == 0 && start == 0 {
        path.push(SEPARATOR);
    }
    Some(path)
}
