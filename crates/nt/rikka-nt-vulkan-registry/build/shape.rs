use std::error::Error;

use rikka_vulkan_scanner::{Length, Member, Pointer, Record, Registry, Type};

use crate::kind::{Access, Count, Kind, Target};

type Shaped<T> = Result<T, Box<dyn Error>>;

/// What is as wide as the addresses of a program.
const WORDS: [&str; 6] = [
    "HANDLE",
    "HINSTANCE",
    "HMONITOR",
    "HWND",
    "LPCWSTR",
    "size_t",
];

const NUMBERS: [(&str, usize); 13] = [
    ("DWORD", 4),
    ("char", 1),
    ("double", 8),
    ("float", 4),
    ("int", 4),
    ("int16_t", 2),
    ("int32_t", 4),
    ("int64_t", 8),
    ("int8_t", 1),
    ("uint16_t", 2),
    ("uint32_t", 4),
    ("uint64_t", 8),
    ("uint8_t", 1),
];

/// The callbacks for memory of the caller, which drivers never learn of.
const CALLBACKS: &str = "VkAllocationCallbacks";

/// The headers of codecs, which programs of 32 bits are not offered.
const CODECS: &str = "StdVideo";

pub(crate) struct Shapes<'a> {
    registry: &'a Registry,
}

impl<'a> Shapes<'a> {
    pub(crate) fn new(registry: &'a Registry) -> Self {
        Self { registry }
    }

    /// Whether something differs with the width of programs.
    fn differs(&self, name: &str) -> bool {
        if WORDS.contains(&name) {
            return true;
        }
        match self.registry.get(name) {
            Some(Type::Function(_) | Type::Address) => true,
            Some(Type::Handle(handle)) => handle.dispatches,
            Some(Type::Base(Some(to))) => self.differs(to),
            Some(Type::Record(record)) if !name.starts_with(CODECS) => {
                record.members.iter().any(|member| {
                    let declaration = &member.declaration;
                    !declaration.pointers.is_empty() || self.differs(&declaration.base)
                })
            }
            _ => false,
        }
    }

    fn record(&self, name: &str) -> Option<&'a Record> {
        match self.registry.get(name) {
            Some(Type::Record(record)) => Some(record),
            _ => None,
        }
    }

    fn known_record(&self, name: &str) -> Shaped<&'a Record> {
        let record = self.record(name);
        Ok(record.ok_or_else(|| format!("{name} is no structure"))?)
    }

    /// Whether a structure has members that have to be converted.
    pub(crate) fn is_converted(&self, name: &str) -> bool {
        let is_structure = self.record(name).is_some_and(|record| !record.is_union);
        is_structure && name != CALLBACKS && self.differs(name)
    }

    /// Whether a union holds something of which one has to know which it is.
    pub(crate) fn is_chosen(&self, name: &str) -> Shaped<bool> {
        let Some(record) = self.record(name).filter(|record| record.is_union) else {
            return Ok(false);
        };
        if name.starts_with(CODECS) {
            return Ok(false);
        }
        for member in &record.members {
            let kind = self.member(member, &record.members)?;
            if !matches!(kind, Kind::Plain(..) | Kind::Word) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(crate) fn is_of_physical_device(&self, name: &str) -> bool {
        let command = self.registry.commands.get(self.registry.current(name));
        let first = command.and_then(|command| command.parameters.first());
        first.is_some_and(|first| first.declaration.base == "VkPhysicalDevice")
    }

    pub(crate) fn command(&self, name: &str) -> Shaped<(u32, Vec<Kind<'a>>)> {
        let command = self.registry.commands.get(self.registry.current(name));
        let command = command.ok_or_else(|| format!("{name} is no command"))?;
        let mut floats = 0;
        let mut kinds = Vec::with_capacity(command.parameters.len());
        for (at, parameter) in command.parameters.iter().enumerate() {
            let declaration = &parameter.declaration;
            let kind = if declaration.arrays.is_empty() {
                self.member(parameter, &command.parameters)?
            } else if self.differs(&declaration.base) {
                return Err(format!("{name} takes an array that differs").into());
            } else {
                Kind::Word
            };
            if matches!(kind, Kind::Inline(_) | Kind::Choice(..)) {
                return Err(format!("{name} takes a structure by value").into());
            }
            if declaration.is_plain() && declaration.base == "float" {
                floats |= 1 << at;
            }
            kinds.push(kind);
        }
        Ok((floats, kinds))
    }

    pub(crate) fn structure(&self, name: &str) -> Shaped<(Option<i64>, Vec<Kind<'a>>)> {
        let record = self.known_record(name)?;
        let sort = record.tag().map(|tag| self.value("VkStructureType", tag));
        let members = record.members.iter().map(|member| {
            if member.declaration.bits.is_some() {
                return Err(format!("{name} differs and has bit fields").into());
            }
            self.member(member, &record.members)
        });
        Ok((sort.transpose()?, members.collect::<Shaped<_>>()?))
    }

    pub(crate) fn choice(&self, name: &str) -> Shaped<Vec<(Vec<i64>, Kind<'a>)>> {
        let record = self.known_record(name)?;
        let selector = self.selector_of(name)?;
        let kinds = record.members.iter().map(|member| {
            if member.selections.is_empty() {
                return Err(format!("nothing selects {} of {name}", member.name).into());
            }
            let values = member.selections.iter();
            let values = values.map(|selection| self.value(selector, selection));
            let kind = self.member(member, &record.members)?;
            Ok((values.collect::<Shaped<_>>()?, kind))
        });
        kinds.collect()
    }

    /// The enumeration that says which part of a union counts.
    fn selector_of(&self, name: &str) -> Shaped<&'a str> {
        let records = self.registry.types.values().filter_map(|declared| {
            let Type::Record(record) = declared else {
                return None;
            };
            let member = record.members.iter().find(|member| {
                member.selector.is_some() && self.registry.current(&member.declaration.base) == name
            })?;
            let selector = member.selector.as_ref()?;
            let selector = record.members.iter().find(|one| one.name == *selector)?;
            Some(selector.declaration.base.as_str())
        });
        let mut records = records;
        Ok(records
            .next()
            .ok_or_else(|| format!("nothing says what {name} holds"))?)
    }

    fn value(&self, enumeration: &str, name: &str) -> Shaped<i64> {
        let name = self.registry.current(name);
        let value = match self.registry.get(enumeration) {
            Some(Type::Enumeration(known)) => known.values.iter().find(|value| value.name == name),
            _ => None,
        };
        let value = value.ok_or_else(|| format!("{enumeration} has no {name}"))?;
        Ok(value.value)
    }

    fn member(&self, member: &Member, siblings: &[Member]) -> Shaped<Kind<'a>> {
        let declaration = &member.declaration;
        let base = self.registry.current(&declaration.base);
        if member.is_chain() {
            return Ok(Kind::Next);
        }
        if let Some(outer) = declaration.pointers.first() {
            if base == CALLBACKS {
                return Ok(Kind::Ignored);
            }
            let Some(target) = self.target(base, declaration.pointers.len())? else {
                return Ok(Kind::Word);
            };
            let count = self.count(member, siblings)?;
            let access = match outer {
                Pointer::Constant => Access::Read,
                Pointer::Mutable => Access::Write,
            };
            return Ok(Kind::To(target, count, access));
        }
        let elements = self.elements(&declaration.arrays)?;
        if let Some(Type::Handle(handle)) = self.registry.get(base)
            && handle.dispatches
        {
            return Ok(Kind::Objects(elements));
        }
        let is_array = !declaration.arrays.is_empty();
        let is_word = matches!(
            self.registry.get(base),
            Some(Type::Function(_) | Type::Address)
        );
        if is_word || WORDS.contains(&base) {
            return match is_array {
                true => Err(format!("{} is an array of words", member.name).into()),
                false => Ok(Kind::Word),
            };
        }
        if self.record(base).is_some_and(|record| record.is_union) && self.is_chosen(base)? {
            let selector = member.selector.as_ref();
            let selector = selector.and_then(|selector| {
                let is_it = |other: &Member| other.name == *selector;
                siblings.iter().position(is_it)
            });
            let selector = selector.filter(|_| !is_array);
            let selector =
                selector.ok_or_else(|| format!("nothing says what {} holds", member.name))?;
            return Ok(Kind::Choice(self.name_of(base)?, selector));
        }
        if self.is_converted(base) {
            return match is_array {
                true => Err(format!("{} is an array of structures", member.name).into()),
                false => Ok(Kind::Inline(self.name_of(base)?)),
            };
        }
        if let Some(record) = self.record(base).filter(|record| record.is_union) {
            let mut words = true;
            for part in &record.members {
                words &= matches!(self.member(part, &record.members)?, Kind::Word);
            }
            if words {
                return Ok(Kind::Word);
            }
        }
        let (len, alignment) = self.size(base)?;
        Ok(Kind::Plain(len * elements, alignment))
    }

    fn name_of(&self, name: &str) -> Shaped<&'a str> {
        let found = self.registry.types.get_key_value(name);
        let (name, _) = found.ok_or_else(|| format!("{name} is not declared"))?;
        Ok(name)
    }

    fn target(&self, base: &str, depth: usize) -> Shaped<Option<Target<'a>>> {
        let is_dispatchable =
            matches!(self.registry.get(base), Some(Type::Handle(handle)) if handle.dispatches);
        let is_converted = self.is_converted(base);
        Ok(match depth {
            1 if is_dispatchable => Some(Target::Objects),
            1 if is_converted => Some(Target::Structures(self.name_of(base)?)),
            1 if self.record(base).is_some() && self.is_chosen(base)? => {
                return Err(format!("{base} is pointed at, with nothing to choose by").into());
            }
            1 if self.record(base).is_none() && self.differs(base) => Some(Target::Words),
            1 => None,
            2 if is_converted => Some(Target::Addresses(self.name_of(base)?)),
            2 if !is_dispatchable => Some(Target::Words),
            _ => return Err(format!("no way to convert pointers to {base}").into()),
        })
    }

    fn count(&self, member: &Member, siblings: &[Member]) -> Shaped<Count> {
        let Some(length) = member.lengths.first() else {
            return Ok(Count::One);
        };
        let at = |name: &str| {
            let found = siblings.iter().position(|other| other.name == name);
            found.ok_or_else(|| format!("nothing tells how long {} is", member.name))
        };
        if let Some((through, inner)) = length.split_once("->") {
            let through = at(through)?;
            let holder = self.known_record(&siblings[through].declaration.base)?;
            let inner = holder.members.iter().position(|one| one.name == inner);
            let inner = inner.ok_or_else(|| format!("nothing is at {length}"))?;
            return Ok(Count::Through(through, inner));
        }
        let at = at(length)?;
        Ok(match siblings[at].declaration.pointers.is_empty() {
            true => Count::Member(at),
            false => Count::Behind(at),
        })
    }

    fn elements(&self, arrays: &[Length]) -> Shaped<usize> {
        let mut elements = 1;
        for length in arrays {
            elements *= match length {
                Length::Number(number) => *number as usize,
                Length::Constant(name) => {
                    let constant = self.registry.constants.get(self.registry.current(name));
                    let constant = constant.ok_or_else(|| format!("{name} is no constant"))?;
                    constant.value.parse()?
                }
            };
        }
        Ok(elements)
    }

    /// The size and alignment of what is the same for programs of both widths.
    fn size(&self, name: &str) -> Shaped<(usize, usize)> {
        if let Some((_, len)) = NUMBERS.iter().find(|(number, _)| *number == name) {
            return Ok((*len, *len));
        }
        Ok(match self.registry.get(name) {
            Some(Type::Base(Some(to))) => self.size(to)?,
            Some(Type::Enumeration(_)) => (4, 4),
            Some(Type::Flags(flags)) if flags.is_wide => (8, 8),
            Some(Type::Flags(_)) => (4, 4),
            Some(Type::Handle(handle)) if !handle.dispatches => (8, 8),
            Some(Type::Record(record)) => self.extent(record)?,
            _ => return Err(format!("the size of {name} is unknown").into()),
        })
    }

    fn extent(&self, record: &Record) -> Shaped<(usize, usize)> {
        let (mut len, mut alignment, mut free_bits) = (0_usize, 1, 0);
        for member in &record.members {
            let declaration = &member.declaration;
            let (of_one, its_alignment) = if declaration.pointers.is_empty() {
                self.size(&declaration.base)?
            } else {
                (8, 8)
            };
            alignment = alignment.max(its_alignment);
            if let Some(bits) = declaration.bits {
                let bits = bits as usize;
                if bits <= free_bits {
                    free_bits -= bits;
                    continue;
                }
                free_bits = of_one * 8 - bits;
            } else {
                free_bits = 0;
            }
            let of_all = of_one * self.elements(&declaration.arrays)?;
            len = match record.is_union {
                true => len.max(of_all),
                false => len.next_multiple_of(its_alignment) + of_all,
            };
        }
        Ok((len.next_multiple_of(alignment), alignment))
    }
}
