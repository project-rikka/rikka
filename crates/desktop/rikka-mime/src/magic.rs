use memchr::memmem::Finder;

use crate::mime_type::MimeType;

const SIGNATURE: &[u8] = b"MIME-Magic\0\n";

const SNIFF_BYTES: usize = 64 * 1024;
pub(crate) const TEXT_BYTES: usize = 4096;

const CONTENT_BEATS_NAME: u32 = 80;

const WHOLE_BYTE: u8 = 0xff;

#[derive(Debug)]
enum Test {
    Anchored(Box<[u8]>),
    Floating(Box<Finder<'static>>),
    Masked { value: Box<[u8]>, mask: Box<[u8]> },
}

impl Test {
    fn new(value: Vec<u8>, mask: Option<Vec<u8>>, range: usize) -> Test {
        match mask {
            Some(mask) => Test::Masked {
                value: value
                    .iter()
                    .zip(&mask)
                    .map(|(byte, mask)| byte & mask)
                    .collect(),
                mask: mask.into(),
            },
            None if range > 1 && !value.is_empty() => {
                Test::Floating(Box::new(Finder::new(&value).into_owned()))
            }
            None => Test::Anchored(value.into()),
        }
    }
}

#[derive(Debug)]
struct Rule {
    offset: usize,
    range: usize,
    length: usize,
    test: Test,
    children: Vec<Rule>,
}

impl Rule {
    fn matches(&self, data: &[u8]) -> bool {
        if !self.matches_here(data) {
            return false;
        }
        self.children.is_empty() || self.children.iter().any(|child| child.matches(data))
    }

    fn extent(&self) -> usize {
        let own = self
            .offset
            .saturating_add(self.range)
            .saturating_add(self.length)
            .saturating_sub(1);
        self.children.iter().map(Rule::extent).fold(own, usize::max)
    }

    fn matches_here(&self, data: &[u8]) -> bool {
        let Some(room) = data.len().checked_sub(self.length) else {
            return false;
        };
        if self.offset > room {
            return false;
        }
        let last = self.offset.saturating_add(self.range - 1).min(room);
        match &self.test {
            Test::Anchored(value) => data[self.offset..self.offset + self.length] == **value,
            Test::Floating(finder) => finder
                .find(&data[self.offset..last + self.length])
                .is_some(),
            Test::Masked { value, mask } => (self.offset..=last).any(|start| {
                data[start..start + self.length]
                    .iter()
                    .zip(value)
                    .zip(mask)
                    .all(|((byte, value), mask)| byte & mask == *value)
            }),
        }
    }

    fn first_byte(&self) -> Option<u8> {
        if self.range > 1 {
            return None;
        }
        match &self.test {
            Test::Anchored(value) => value.first().copied(),
            Test::Masked { value, mask } => match mask.first() {
                Some(&WHOLE_BYTE) => value.first().copied(),
                _ => None,
            },
            Test::Floating(_) => None,
        }
    }
}

#[derive(Debug)]
struct Section {
    priority: u32,
    mime: MimeType,
    roots: Vec<Rule>,
}

#[derive(Clone, Copy, Debug)]
struct Root {
    section: u32,
    rule: u32,
}

#[derive(Debug)]
struct Probe {
    offset: usize,
    roots: Vec<(u8, Root)>,
}

impl Probe {
    fn starting_with(&self, byte: u8) -> impl Iterator<Item = Root> + '_ {
        let from = self.roots.partition_point(|(first, _)| *first < byte);
        self.roots[from..]
            .iter()
            .take_while(move |(first, _)| *first == byte)
            .map(|(_, root)| *root)
    }
}

#[derive(Debug, Default)]
pub(crate) struct Magic {
    sections: Vec<Section>,
    probes: Vec<Probe>,
    scanned: Vec<Root>,
    extent: usize,
}

impl Magic {
    pub(crate) fn parse<'a>(sources: impl IntoIterator<Item = &'a [u8]>) -> Magic {
        let mut sections = Vec::new();
        for source in sources {
            let Some(mut rest) = source.strip_prefix(SIGNATURE) else {
                continue;
            };
            while let Some((section, tail)) = read_section(rest) {
                sections.push(section);
                rest = tail;
            }
        }
        sections.sort_by_key(|section| std::cmp::Reverse(section.priority));
        let extent = sections
            .iter()
            .flat_map(|section| &section.roots)
            .map(Rule::extent)
            .fold(0, usize::max);

        let mut probed: Vec<(usize, u8, Root)> = Vec::new();
        let mut scanned = Vec::new();
        for (section_at, section) in sections.iter().enumerate() {
            for (rule_at, rule) in section.roots.iter().enumerate() {
                let (Ok(section), Ok(rule_at)) =
                    (u32::try_from(section_at), u32::try_from(rule_at))
                else {
                    continue;
                };
                let root = Root {
                    section,
                    rule: rule_at,
                };
                match rule.first_byte() {
                    Some(first) => probed.push((rule.offset, first, root)),
                    None => scanned.push(root),
                }
            }
        }
        probed.sort_by_key(|(offset, first, root)| (*offset, *first, root.section, root.rule));
        let mut probes: Vec<Probe> = Vec::new();
        for (offset, first, root) in probed {
            match probes.last_mut() {
                Some(probe) if probe.offset == offset => probe.roots.push((first, root)),
                _ => probes.push(Probe {
                    offset,
                    roots: vec![(first, root)],
                }),
            }
        }

        Magic {
            sections,
            probes,
            scanned,
            extent,
        }
    }

    pub(crate) fn sniff_bytes(&self) -> usize {
        self.extent.clamp(TEXT_BYTES, SNIFF_BYTES)
    }

    pub(crate) fn lookup(
        &self,
        data: &[u8],
        candidates: &[MimeType],
        resolve: impl Fn(&MimeType) -> MimeType,
    ) -> Option<MimeType> {
        let mut overruling = None;
        let mut best = None;
        for section in self.matching(data) {
            let section = &self.sections[section as usize];
            let mime = resolve(&section.mime);
            if candidates.contains(&mime) {
                return Some(mime);
            }
            if overruling.is_none() && section.priority >= CONTENT_BEATS_NAME {
                overruling = Some(mime.clone());
            }
            if best.is_none() {
                best = Some(mime);
            }
        }
        if candidates.is_empty() {
            return overruling.or(best);
        }
        overruling
    }

    fn matching(&self, data: &[u8]) -> Vec<u32> {
        let mut matching = Vec::new();
        let mut note = |root: Root| {
            let rule = &self.sections[root.section as usize].roots[root.rule as usize];
            if matching.last() != Some(&root.section) && rule.matches(data) {
                matching.push(root.section);
            }
        };
        for probe in &self.probes {
            if let Some(&byte) = data.get(probe.offset) {
                probe.starting_with(byte).for_each(&mut note);
            }
        }
        self.scanned.iter().copied().for_each(&mut note);
        matching.sort_unstable();
        matching.dedup();
        matching
    }
}

fn read_section(bytes: &[u8]) -> Option<(Section, &[u8])> {
    let rest = bytes.strip_prefix(b"[")?;
    let close = rest.iter().position(|&byte| byte == b']')?;
    let (header, rest) = rest.split_at(close);
    let rest = rest.get(1..)?.strip_prefix(b"\n")?;

    let header = std::str::from_utf8(header).ok()?;
    let (priority, mime) = header.split_once(':')?;
    let section = Section {
        priority: priority.parse().ok()?,
        mime: MimeType::parse(mime)?,
        roots: Vec::new(),
    };

    let mut section = section;
    let mut rest = rest;
    let mut path: Vec<usize> = Vec::new();
    while !rest.starts_with(b"[") && !rest.is_empty() {
        let Some((indent, rule, tail)) = read_rule(rest) else {
            break;
        };
        rest = tail;
        path.truncate(indent);
        let mut siblings = &mut section.roots;
        for &step in &path {
            let Some(parent) = siblings.get_mut(step) else {
                return Some((section, rest));
            };
            siblings = &mut parent.children;
        }
        siblings.push(rule);
        path.push(siblings.len() - 1);
    }
    Some((section, rest))
}

fn read_rule(bytes: &[u8]) -> Option<(usize, Rule, &[u8])> {
    let (indent, rest) = read_number(bytes);
    let rest = rest.strip_prefix(b">")?;
    let (offset, rest) = read_number(rest);
    let rest = rest.strip_prefix(b"=")?;

    let length = usize::from(u16::from_be_bytes([*rest.first()?, *rest.get(1)?]));
    let rest = rest.get(2..)?;
    let mut value = rest.get(..length)?.to_vec();
    let mut rest = rest.get(length..)?;

    let mut mask = None;
    if let Some(after) = rest.strip_prefix(b"&") {
        mask = Some(after.get(..length)?.to_vec());
        rest = after.get(length..)?;
    }

    let mut word = 1usize;
    if let Some(after) = rest.strip_prefix(b"~") {
        let (size, after) = read_number(after);
        word = size.max(1);
        rest = after;
    }

    let mut range = 1usize;
    if let Some(after) = rest.strip_prefix(b"+") {
        let (length, after) = read_number(after);
        range = length.max(1);
        rest = after;
    }
    let rest = rest.strip_prefix(b"\n").unwrap_or(rest);

    if word > 1 && cfg!(target_endian = "little") {
        swap_words(&mut value, word);
        if let Some(mask) = mask.as_mut() {
            swap_words(mask, word);
        }
    }
    let rule = Rule {
        offset,
        range,
        length,
        test: Test::new(value, mask, range),
        children: Vec::new(),
    };
    Some((indent, rule, rest))
}

fn swap_words(bytes: &mut [u8], word: usize) {
    for chunk in bytes.chunks_mut(word) {
        chunk.reverse();
    }
}

fn read_number(bytes: &[u8]) -> (usize, &[u8]) {
    let end = bytes
        .iter()
        .position(|byte| !byte.is_ascii_digit())
        .unwrap_or(bytes.len());
    let digits = std::str::from_utf8(&bytes[..end]).unwrap_or_default();
    let number = match digits {
        "" => 0,
        digits => digits.parse().unwrap_or(usize::MAX),
    };
    (number, &bytes[end..])
}
