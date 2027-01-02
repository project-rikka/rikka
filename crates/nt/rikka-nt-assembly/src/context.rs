use std::path::Path;

use crate::builder::{Bytes, Entry, hash, string_section};
use crate::manifest::Threading;
use crate::store::find_private;
use crate::{Assembly, Manifest, Result, Store};

const MAGIC: u32 = 0x7874_6341;
const HEADER_LEN: usize = 0x20;
const CONTENTS_HEADER_LEN: usize = 0x10;
const CONTENTS_ENTRY_LEN: usize = 0x10;
const CONTENTS_ARE_SORTED: u32 = 2;
const ROSTER_HEADER_LEN: usize = 0x14;
const ROSTER_ENTRY_LEN: usize = 0x18;
const ROSTER_ENTRY_IS_UNUSED: u32 = 1;
const ROSTER_ENTRY_IS_ROOT: u32 = 2;

const ASSEMBLY_SECTION: u32 = 1;
const LIBRARY_SECTION: u32 = 2;
const CLASS_SECTION: u32 = 3;
const SETTING_SECTION: u32 = 10;
const COMPATIBILITY_SECTION: u32 = 11;
const RUNTIME_CLASS_SECTION: u32 = 12;
const FORMAT_RAW: u32 = 0;
const FORMAT_STRINGS: u32 = 1;

const PATH_IS_WINDOWS: u32 = 2;

/// What a context is made for.
#[derive(Clone, Copy, Debug)]
pub struct Program<'a> {
    pub manifest: &'a Manifest,
    /// The path Windows programs know the manifest by.
    pub manifest_path: &'a str,
    /// The folder with the program's own assemblies.
    pub directory: &'a Path,
    /// The same folder as Windows programs name it, with the separator at the
    /// end.
    pub shown_directory: &'a str,
    /// More folders with the program's own assemblies, relative to
    /// `directory`, as [`probed_folders`](crate::probed_folders) tells them.
    pub probed_folders: &'a [String],
    /// `amd64` or `x86`.
    pub architecture: &'a str,
}

struct Member<'a> {
    manifest: &'a Manifest,
    folder: Option<&'a str>,
    directory: &'a str,
    manifest_path: String,
}

/// The activation context of a program, as `ntdll.dll` reads it.
pub fn activation_context(program: Program<'_>, store: &Store) -> Result<Vec<u8>> {
    let assemblies = resolve(program, store)?;
    let mut members = vec![Member {
        manifest: program.manifest,
        folder: None,
        directory: program.shown_directory,
        manifest_path: program.manifest_path.to_owned(),
    }];
    members.extend(assemblies.iter().map(|assembly| {
        let folder = assembly.folder.as_deref();
        Member {
            manifest: &assembly.manifest,
            folder,
            directory: &assembly.directory,
            manifest_path: assembly.manifest_path.clone(),
        }
    }));
    let mut sections = vec![(
        ASSEMBLY_SECTION,
        FORMAT_STRINGS,
        assembly_section(&members, program),
    )];
    sections.extend(
        library_section(&members).map(|section| (LIBRARY_SECTION, FORMAT_STRINGS, section)),
    );
    sections
        .extend(class_section(&members).map(|section| (CLASS_SECTION, FORMAT_STRINGS, section)));
    sections.extend(
        setting_section(program.manifest).map(|section| (SETTING_SECTION, FORMAT_STRINGS, section)),
    );
    sections.extend(
        compatibility_section(program.manifest)
            .map(|section| (COMPATIBILITY_SECTION, FORMAT_RAW, section)),
    );
    sections.extend(
        runtime_class_section(&members)
            .map(|section| (RUNTIME_CLASS_SECTION, FORMAT_STRINGS, section)),
    );
    Ok(assemble(&members, sections))
}

fn resolve(program: Program<'_>, store: &Store) -> Result<Vec<Assembly>> {
    let mut found: Vec<Assembly> = Vec::new();
    let mut waiting = program.manifest.dependencies.clone();
    while !waiting.is_empty() {
        let mut next = Vec::new();
        for dependency in waiting {
            let wanted = &dependency.identity;
            let is_known = found.iter().any(|known| {
                known
                    .manifest
                    .identity
                    .name
                    .eq_ignore_ascii_case(&wanted.name)
            });
            if is_known {
                continue;
            }
            let private = find_private(program, wanted);
            let assembly = match private {
                Some(assembly) => assembly,
                None => match store.find(wanted, program.architecture) {
                    Ok(assembly) => assembly,
                    Err(_) if dependency.is_optional => continue,
                    Err(error) => return Err(error),
                },
            };
            next.extend(assembly.manifest.dependencies.iter().cloned());
            found.push(assembly);
        }
        waiting = next;
    }
    Ok(found)
}

fn roster_index(member: usize) -> u32 {
    member as u32 + 1
}

fn assembly_section(members: &[Member<'_>], program: Program<'_>) -> Bytes {
    const LEN: usize = 0x78;
    const GLOBAL_LEN: usize = 0x38;
    const USER_DATA_AT: usize = 0x24;
    let entries: Vec<Entry> = members
        .iter()
        .enumerate()
        .map(|(index, member)| Entry {
            key: member.manifest.identity.name.clone(),
            assembly: roster_index(index),
        })
        .collect();
    let mut section = string_section(&entries, |bytes, index| {
        let member = &members[index];
        let manifest = member.manifest;
        let at = bytes.reserve(LEN);
        let (identity_len, identity_at) = bytes.text(&manifest.identity.to_string());
        let (path_len, path_at) = bytes.text(&member.manifest_path);
        let (folder_len, folder_at) = member.folder.map_or((0, 0), |folder| bytes.text(folder));
        bytes.put_all(
            at,
            &[
                LEN as u32,
                0,
                identity_len,
                identity_at,
                PATH_IS_WINDOWS,
                path_len,
                path_at,
            ],
        );
        bytes.put_all(at + 0x48, &[1, 0, 0, 0, folder_len, folder_at]);
        bytes.put(at + 0x60, manifest.files.len() as u32);
        let privileges = manifest.privileges;
        bytes.put_all(
            at + 0x6c,
            &[privileges.level, privileges.has_ui_access.into()],
        );
        at
    });
    let at = section.reserve(GLOBAL_LEN);
    let (directory_len, directory_at) = section.text(program.shown_directory);
    section.put_all(at, &[GLOBAL_LEN as u32, 0]);
    section.put_all(
        at + 0x28,
        &[PATH_IS_WINDOWS, directory_len, directory_at - at as u32],
    );
    section.put_all(USER_DATA_AT, &[at as u32, GLOBAL_LEN as u32]);
    section
}

fn library_section(members: &[Member<'_>]) -> Option<Bytes> {
    const LEN: usize = 0x14;
    const SEGMENT_LEN: usize = 8;
    const INCLUDES_NAME: u32 = 1;
    const HAS_VARIABLES: u32 = 4;
    let files: Vec<(u32, String, String, u32)> = members
        .iter()
        .enumerate()
        .flat_map(|(index, member)| {
            member.manifest.files.iter().map(move |file| {
                let Some(path) = &file.load_from else {
                    let path = format!("{}{}", member.directory, file.name);
                    return (roster_index(index), file.name.clone(), path, INCLUDES_NAME);
                };
                let mut flags = 0;
                if path.contains('%') {
                    flags |= HAS_VARIABLES;
                }
                if !path.ends_with('\\') {
                    flags |= INCLUDES_NAME;
                }
                let path = path.clone();
                (roster_index(index), file.name.clone(), path, flags)
            })
        })
        .collect();
    if files.is_empty() {
        return None;
    }
    let entries: Vec<Entry> = files
        .iter()
        .map(|(assembly, name, ..)| Entry {
            key: name.clone(),
            assembly: *assembly,
        })
        .collect();
    Some(string_section(&entries, |bytes, index| {
        let at = bytes.reserve(LEN);
        let segment = bytes.reserve(SEGMENT_LEN);
        let (path_len, path_at) = bytes.text(&files[index].2);
        bytes.put_all(segment, &[path_len, path_at]);
        bytes.put_all(
            at,
            &[LEN as u32, files[index].3, path_len, 1, segment as u32],
        );
        at
    }))
}

fn class_section(members: &[Member<'_>]) -> Option<Bytes> {
    const LEN: usize = 0x18;
    let mut entries = Vec::new();
    let mut classes = Vec::new();
    for (index, member) in members.iter().enumerate() {
        for file in &member.manifest.files {
            for class in &file.classes {
                entries.push(Entry {
                    key: class.name.clone(),
                    assembly: roster_index(index),
                });
                let versioned = if class.is_versioned {
                    format!("{}!{}", member.manifest.identity.version, class.name)
                } else {
                    class.name.clone()
                };
                classes.push((versioned, file.name.as_str()));
            }
        }
    }
    if entries.is_empty() {
        return None;
    }
    Some(string_section(&entries, |bytes, index| {
        let (versioned, library) = &classes[index];
        let at = bytes.reserve(LEN);
        let (name_len, name_at) = bytes.text(versioned);
        let (library_len, library_at) = bytes.text(library);
        bytes.put_all(
            at,
            &[
                LEN as u32,
                0,
                name_len,
                name_at - at as u32,
                library_len,
                library_at,
            ],
        );
        at
    }))
}

fn runtime_class_section(members: &[Member<'_>]) -> Option<Bytes> {
    const LEN: usize = 0x14;
    let mut entries = Vec::new();
    let mut classes = Vec::new();
    for (index, member) in members.iter().enumerate() {
        for file in &member.manifest.files {
            for class in &file.runtime_classes {
                entries.push(Entry {
                    key: class.name.clone(),
                    assembly: roster_index(index),
                });
                classes.push((file.name.as_str(), class.threading));
            }
        }
    }
    if entries.is_empty() {
        return None;
    }
    Some(string_section(&entries, |bytes, index| {
        let (library, threading) = classes[index];
        let threading = match threading {
            Threading::Any => 0,
            Threading::SingleThreaded => 1,
            Threading::MultiThreaded => 2,
        };
        let at = bytes.reserve(LEN);
        let (library_len, library_at) = bytes.text(library);
        bytes.put_all(at, &[LEN as u32, 0, library_len, library_at, threading]);
        at
    }))
}

fn setting_section(manifest: &Manifest) -> Option<Bytes> {
    const LEN: usize = 0x20;
    if manifest.settings.is_empty() {
        return None;
    }
    let entries: Vec<Entry> = manifest
        .settings
        .iter()
        .map(|setting| Entry {
            key: setting.name.clone(),
            assembly: roster_index(0),
        })
        .collect();
    Some(string_section(&entries, |bytes, index| {
        let setting = &manifest.settings[index];
        let at = bytes.reserve(LEN);
        let mut fields = vec![LEN as u32, 0];
        for text in [&setting.namespace, &setting.name, &setting.value] {
            let (len, text_at) = bytes.text(text);
            fields.extend([len, text_at - at as u32]);
        }
        bytes.put_all(at, &fields);
        at
    }))
}

fn compatibility_section(manifest: &Manifest) -> Option<Bytes> {
    const ELEMENT_IS_SYSTEM: u32 = 1;
    const ELEMENT_IS_MAX_VERSION: u32 = 3;
    let compatibility = &manifest.compatibility;
    if compatibility.systems.is_empty() {
        return None;
    }
    let mut bytes = Bytes::default();
    let mut element = |identifier: &[u8; 16], kind: u32, version: u64| {
        bytes.0.extend(identifier);
        bytes.0.extend(u64::from(kind).to_le_bytes());
        bytes.0.extend(version.to_le_bytes());
    };
    for system in &compatibility.systems {
        element(system, ELEMENT_IS_SYSTEM, 0);
    }
    if compatibility.max_version_tested != 0 {
        element(
            &[0; 16],
            ELEMENT_IS_MAX_VERSION,
            compatibility.max_version_tested,
        );
    }
    const ELEMENT_LEN: usize = 0x20;
    let count = bytes.len() / ELEMENT_LEN;
    let mut section = Bytes((count as u64).to_le_bytes().to_vec());
    section.0.append(&mut bytes.0);
    Some(section)
}

fn assemble(members: &[Member<'_>], sections: Vec<(u32, u32, Bytes)>) -> Vec<u8> {
    let mut context = Bytes::default();
    let header = context.reserve(HEADER_LEN);
    let contents = context.reserve(CONTENTS_HEADER_LEN);
    let list = context.reserve(sections.len() * CONTENTS_ENTRY_LEN);
    context.put_all(
        contents,
        &[
            CONTENTS_HEADER_LEN as u32,
            sections.len() as u32,
            list as u32,
            CONTENTS_ARE_SORTED,
        ],
    );
    let mut assembly_section_at = 0;
    for (index, (identifier, format, section)) in sections.into_iter().enumerate() {
        let at = context.align();
        if identifier == ASSEMBLY_SECTION {
            assembly_section_at = at as u32;
        }
        context.put_all(
            list + index * CONTENTS_ENTRY_LEN,
            &[identifier, at as u32, section.len() as u32, format],
        );
        context.0.extend(section.0);
    }
    let roster = context.reserve(ROSTER_HEADER_LEN);
    let entries = context.reserve((members.len() + 1) * ROSTER_ENTRY_LEN);
    context.put_all(
        roster,
        &[
            ROSTER_HEADER_LEN as u32,
            1,
            members.len() as u32 + 1,
            entries as u32,
            assembly_section_at,
        ],
    );
    context.put(entries, ROSTER_ENTRY_IS_UNUSED);
    for (index, member) in members.iter().enumerate() {
        let name = &member.manifest.identity.name;
        let (name_len, name_at) = context.text(name);
        let flags = if index == 0 { ROSTER_ENTRY_IS_ROOT } else { 0 };
        let (information_at, information_len) =
            assembly_information(&context, assembly_section_at as usize, name);
        context.put_all(
            entries + (index + 1) * ROSTER_ENTRY_LEN,
            &[
                flags,
                hash(name),
                name_at,
                name_len,
                information_at,
                information_len,
            ],
        );
    }
    let total = context.align();
    context.put_all(
        header,
        &[
            MAGIC,
            HEADER_LEN as u32,
            1,
            total as u32,
            contents as u32,
            0,
            roster as u32,
            0,
        ],
    );
    context.0
}

fn assembly_information(context: &Bytes, section: usize, name: &str) -> (u32, u32) {
    let read = |at: usize| {
        let bytes = context.0[at..at + 4].try_into().unwrap_or_default();
        u32::from_le_bytes(bytes)
    };
    let (count, list) = (read(section + 0x14), read(section + 0x18) as usize);
    let wanted = hash(name);
    (0..count as usize)
        .map(|index| section + list + index * ROSTER_ENTRY_LEN)
        .find(|&entry| read(entry) == wanted)
        .map_or((0, 0), |entry| {
            (section as u32 + read(entry + 12), read(entry + 16))
        })
}
