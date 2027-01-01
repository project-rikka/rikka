use std::collections::HashMap;
use std::sync::OnceLock;

use crate::kind::{Choice, Kind, Structure};
use crate::tables::{CHOICES, STRUCTURES};

/// How wide the addresses of a program are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    Narrow,
    Wide,
}

impl Width {
    pub(crate) const fn word(self) -> usize {
        match self {
            Self::Narrow => size_of::<u32>(),
            Self::Wide => size_of::<u64>(),
        }
    }
}

/// Where the members of a structure lie.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    pub len: usize,
    pub alignment: usize,
    pub offsets: Vec<usize>,
}

#[derive(Debug, Default)]
struct Sizes {
    structures: Vec<Option<Layout>>,
    choices: Vec<Option<Layout>>,
}

impl Sizes {
    fn of(width: Width) -> Self {
        let mut sizes = Self {
            structures: vec![None; STRUCTURES.len()],
            choices: vec![None; CHOICES.len()],
        };
        for index in 0..STRUCTURES.len() {
            sizes.structure(index, width);
        }
        for index in 0..CHOICES.len() {
            sizes.choice(index, width);
        }
        sizes
    }

    fn structure(&mut self, index: usize, width: Width) -> (usize, usize) {
        if let Some(known) = &self.structures[index] {
            return (known.len, known.alignment);
        }
        let Structure { members, .. } = &STRUCTURES[index];
        let mut layout = Layout {
            alignment: 1,
            ..Layout::default()
        };
        for member in *members {
            let (len, alignment) = self.kind(*member, width);
            let offset = layout.len.next_multiple_of(alignment);
            layout.offsets.push(offset);
            layout.len = offset + len;
            layout.alignment = layout.alignment.max(alignment);
        }
        layout.len = layout.len.next_multiple_of(layout.alignment);
        let size = (layout.len, layout.alignment);
        self.structures[index] = Some(layout);
        size
    }

    fn choice(&mut self, index: usize, width: Width) -> (usize, usize) {
        if let Some(known) = &self.choices[index] {
            return (known.len, known.alignment);
        }
        let Choice { kinds, .. } = &CHOICES[index];
        let (mut len, mut alignment) = (0, 1);
        for (_, kind) in *kinds {
            let of_kind = self.kind(*kind, width);
            len = of_kind.0.max(len);
            alignment = of_kind.1.max(alignment);
        }
        len = len.next_multiple_of(alignment);
        self.choices[index] = Some(Layout {
            len,
            alignment,
            offsets: vec![0; kinds.len()],
        });
        (len, alignment)
    }

    fn kind(&mut self, kind: Kind, width: Width) -> (usize, usize) {
        let word = width.word();
        match kind {
            Kind::Plain(len, alignment) => (len as usize, alignment as usize),
            Kind::Word | Kind::Next | Kind::Ignored | Kind::To(..) => (word, word),
            Kind::Objects(count) => (word * count as usize, word),
            Kind::Inline(index) => self.structure(index, width),
            Kind::Choice(index, _) => self.choice(index, width),
        }
    }
}

#[derive(Debug)]
pub(crate) struct Placed {
    pub(crate) structure: &'static Structure,
    pub(crate) narrow: Layout,
    pub(crate) wide: Layout,
}

impl Placed {
    pub(crate) fn of(&self, width: Width) -> &Layout {
        match width {
            Width::Narrow => &self.narrow,
            Width::Wide => &self.wide,
        }
    }
}

#[derive(Debug)]
pub(crate) struct Tables {
    pub(crate) structures: Vec<Placed>,
    pub(crate) choices: Vec<[usize; 2]>,
    by_sort: HashMap<i32, usize>,
}

impl Tables {
    pub(crate) fn get() -> &'static Self {
        static TABLES: OnceLock<Tables> = OnceLock::new();
        TABLES.get_or_init(|| {
            let [narrow, wide] = [Width::Narrow, Width::Wide].map(Sizes::of);
            let structures = STRUCTURES
                .iter()
                .zip(narrow.structures.into_iter().flatten());
            let choices = narrow.choices.iter().flatten();
            Self {
                structures: structures
                    .zip(wide.structures.into_iter().flatten())
                    .map(|((structure, narrow), wide)| Placed {
                        structure,
                        narrow,
                        wide,
                    })
                    .collect(),
                choices: choices
                    .zip(wide.choices.iter().flatten())
                    .map(|(narrow, wide)| [narrow.len, wide.len])
                    .collect(),
                by_sort: STRUCTURES
                    .iter()
                    .enumerate()
                    .filter_map(|(index, structure)| Some((structure.sort?, index)))
                    .collect(),
            }
        })
    }

    pub(crate) fn of_sort(&self, sort: i32) -> Option<usize> {
        self.by_sort.get(&sort).copied()
    }
}

/// The structures that differ with the width of programs, with how they lie in
/// the memory of those of one width.
pub fn layouts(width: Width) -> impl Iterator<Item = (&'static str, &'static Layout)> {
    let structures = Tables::get().structures.iter();
    structures.map(move |placed| (placed.structure.name, placed.of(width)))
}

/// How many bytes a structure of a chain takes of programs of 64 bits.
#[must_use]
pub fn length_of(sort: i32) -> Option<usize> {
    let tables = Tables::get();
    Some(tables.structures[tables.of_sort(sort)?].wide.len)
}
