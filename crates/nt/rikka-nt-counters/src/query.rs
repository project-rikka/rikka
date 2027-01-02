use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Counter {
    Half(u32),
    Word(u64),
}

/// Something that is counted, such as one processor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instance {
    pub name: String,
    pub number: u32,
    /// By the numbers that the set gives its counters, in rising order.
    pub counters: Vec<(u8, Counter)>,
}

/// What a query wants to know of a set of counters.
#[derive(Clone, Debug)]
pub struct Item {
    pub set: String,
    /// The name of the instances, in which `*` and `?` stand for others.
    pub instance: String,
    pub number: Option<u32>,
    /// A bit for each wanted counter.
    pub counters: u64,
    /// Comes back with each answer.
    pub data: u64,
    pub takes_all: bool,
}

#[derive(Debug, Default)]
pub struct Query {
    items: BTreeMap<u32, Item>,
    last: u32,
}

fn put_name(bytes: &mut Vec<u8>, name: &str) {
    bytes.extend(name.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
    align(bytes);
}

fn align(bytes: &mut Vec<u8>) {
    bytes.resize(bytes.len().next_multiple_of(size_of::<u64>()), 0);
}

fn put(bytes: &mut Vec<u8>, half: u32) {
    bytes.extend(half.to_le_bytes());
}

fn set(bytes: &mut [u8], at: usize, half: usize) {
    bytes[at..at + size_of::<u32>()].copy_from_slice(&(half as u32).to_le_bytes());
}

fn fits(pattern: &[char], name: &str) -> bool {
    let name: Vec<_> = name.chars().collect();
    let (mut at, mut star) = (0, None);
    let mut seen = 0;
    while seen < name.len() {
        match pattern.get(at) {
            Some('*') => {
                star = Some((at, seen));
                at += 1;
            }
            Some(letter) if *letter == '?' || letter.eq_ignore_ascii_case(&name[seen]) => {
                at += 1;
                seen += 1;
            }
            _ => {
                let Some((place, taken)) = star else {
                    return false;
                };
                star = Some((place, taken + 1));
                (at, seen) = (place + 1, taken + 1);
            }
        }
    }
    pattern[at..].iter().all(|letter| *letter == '*')
}

impl Counter {
    fn write(self, number: u8, bytes: &mut Vec<u8>) {
        const HEADER_LEN: usize = 8;
        let value = match self {
            Self::Half(value) => value.to_le_bytes().to_vec(),
            Self::Word(value) => value.to_le_bytes().to_vec(),
        };
        let len = (HEADER_LEN + value.len()).next_multiple_of(size_of::<u64>());
        put(bytes, len as u32);
        bytes.extend(u16::from(number).to_le_bytes());
        bytes.extend((value.len() as u16).to_le_bytes());
        bytes.extend(value);
        align(bytes);
    }
}

impl Instance {
    fn write(&self, wanted: u64, bytes: &mut Vec<u8>) {
        let start = bytes.len();
        put(bytes, 0);
        put(bytes, self.number);
        put(bytes, 0);
        put(bytes, 0);
        put_name(bytes, &self.name);
        let first = bytes.len() - start;
        let mut count = 0;
        for (number, counter) in &self.counters {
            if wanted >> number & 1 != 0 {
                counter.write(*number, bytes);
                count += 1;
            }
        }
        let len = bytes.len() - start;
        set(bytes, start, len);
        set(bytes, start + 8, first);
        set(bytes, start + 12, count);
    }
}

impl Item {
    fn write(&self, instances: &[Instance], bytes: &mut Vec<u8>) {
        const HEADER_LEN: u32 = 0x20;
        let start = bytes.len();
        put(bytes, 0);
        put(bytes, HEADER_LEN);
        put(bytes, 0);
        put(bytes, 0);
        bytes.extend(self.counters.to_le_bytes());
        bytes.extend(self.data.to_le_bytes());
        let pattern: Vec<_> = self.instance.chars().collect();
        let is_wanted = |instance: &&Instance| {
            self.number.is_none_or(|number| number == instance.number)
                && fits(&pattern, &instance.name)
        };
        let most = if self.takes_all { usize::MAX } else { 1 };
        let mut count = 0;
        for instance in instances.iter().filter(is_wanted).take(most) {
            instance.write(self.counters, bytes);
            count += 1;
        }
        let len = bytes.len() - start;
        set(bytes, start, len);
        set(bytes, start + 8, count);
    }
}

impl Query {
    pub fn add(&mut self, item: Item) -> u32 {
        self.last += 1;
        self.items.insert(self.last, item);
        self.last
    }

    pub fn remove(&mut self, item: u32) -> bool {
        self.items.remove(&item).is_some()
    }

    pub fn item(&mut self, item: u32) -> Option<&mut Item> {
        self.items.get_mut(&item)
    }

    /// The answer to the whole query, for which `instances` tells what is
    /// counted in a set. Each set is asked for once, so that all its items tell
    /// of the same moment.
    pub fn collect(&self, mut instances: impl FnMut(&str) -> Vec<Instance>) -> Vec<u8> {
        const HEADER_LEN: u32 = 0x10;
        let mut bytes = Vec::new();
        put(&mut bytes, 0);
        put(&mut bytes, HEADER_LEN);
        put(&mut bytes, self.items.len() as u32);
        put(&mut bytes, 0);
        let mut known = BTreeMap::new();
        for item in self.items.values() {
            let counted = known
                .entry(item.set.to_ascii_lowercase())
                .or_insert_with(|| instances(&item.set));
            item.write(counted, &mut bytes);
        }
        let len = bytes.len();
        set(&mut bytes, 0, len);
        bytes
    }
}

/// The answer to who is counted in a set.
pub fn names(instances: &[Instance], pattern: &str) -> Vec<u8> {
    const HEADER_LEN: u32 = 8;
    let mut bytes = Vec::new();
    put(&mut bytes, 0);
    put(&mut bytes, HEADER_LEN);
    let pattern: Vec<_> = pattern.chars().collect();
    let mut count = 0;
    for instance in instances {
        if !fits(&pattern, &instance.name) {
            continue;
        }
        let start = bytes.len();
        put(&mut bytes, 0);
        put(&mut bytes, instance.number);
        put_name(&mut bytes, &instance.name);
        let len = bytes.len() - start;
        set(&mut bytes, start, len);
        count += 1;
    }
    set(&mut bytes, 0, count);
    bytes
}
