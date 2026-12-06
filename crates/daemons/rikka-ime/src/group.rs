use crate::engine::{Engine, KEYBOARD};
use crate::member::Member;
use crate::source::{DEFAULT_LAYOUT, InputSource};

const VARIANT_SEPARATOR: char = '-';

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    pub default_layout: String,
    pub members: Vec<Member>,
}

impl Group {
    #[must_use]
    pub fn sources(&self) -> Vec<InputSource> {
        self.members
            .iter()
            .map(|member| self.source_of(member))
            .collect()
    }

    #[must_use]
    pub fn with_sources(&self, sources: &[InputSource], engines: &[Engine]) -> Group {
        let held: Vec<&InputSource> = sources
            .iter()
            .filter(|source| source.is_available(engines))
            .collect();
        Group {
            name: self.name.clone(),
            default_layout: held
                .first()
                .map_or_else(|| DEFAULT_LAYOUT.to_owned(), |source| layout_name(source)),
            members: held.into_iter().map(member_of).collect(),
        }
    }

    #[must_use]
    pub fn sources_keeping(&self, wanted: &[InputSource], engines: &[Engine]) -> Vec<InputSource> {
        let mut sources = self.sources();
        for (index, source) in wanted.iter().enumerate() {
            if source.is_available(engines) || sources.contains(source) {
                continue;
            }
            let at = wanted[..index]
                .iter()
                .rev()
                .find_map(|before| sources.iter().position(|kept| kept == before))
                .map_or(0, |position| position + 1);
            sources.insert(at, source.clone());
        }
        sources
    }

    fn source_of(&self, member: &Member) -> InputSource {
        let plain = member.engine.strip_prefix(KEYBOARD);
        let named = match (member.layout.as_str(), plain) {
            ("", Some(layout)) => layout,
            ("", None) => self.default_layout(),
            (layout, _) => layout,
        };
        let (layout, variant) = named.split_once(VARIANT_SEPARATOR).unwrap_or((named, ""));
        let source = match layout.is_empty() {
            true => InputSource::layout(DEFAULT_LAYOUT),
            false => InputSource::layout(layout),
        }
        .variant(variant);
        match plain {
            Some(_) => source,
            None => source.engine(member.engine.clone()),
        }
    }

    fn default_layout(&self) -> &str {
        match self.default_layout.is_empty() {
            true => DEFAULT_LAYOUT,
            false => &self.default_layout,
        }
    }
}

fn member_of(source: &InputSource) -> Member {
    let layout = layout_name(source);
    let engine = match source.is_plain() {
        true => format!("{KEYBOARD}{layout}"),
        false => source.engine.clone(),
    };
    Member::new(engine).with_layout(layout)
}

fn layout_name(source: &InputSource) -> String {
    match source.variant.is_empty() {
        true => source.layout.clone(),
        false => format!("{}{VARIANT_SEPARATOR}{}", source.layout, source.variant),
    }
}
