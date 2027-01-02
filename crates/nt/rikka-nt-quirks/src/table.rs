use crate::database::Quirk;

const HEADER_LEN: usize = 0x8;
const COMPONENT_LEN: usize = 0x10;
const ENTRY_LEN: usize = 0x22c;
const SPARE_LEN: usize = 0x10;
const TEXT_LEN: usize = 0x100;
const IS_GIVEN_OUT_SPARINGLY: u32 = 4;

fn put(text: &str) -> [u8; TEXT_LEN] {
    let mut bytes = [0; TEXT_LEN];
    let (units, _) = bytes[..TEXT_LEN - size_of::<u16>()].as_chunks_mut();
    for (place, unit) in units.iter_mut().zip(text.encode_utf16()) {
        *place = unit.to_le_bytes();
    }
    bytes
}

fn hash(name: &str) -> u32 {
    const FACTOR: u32 = 65599;
    name.to_uppercase()
        .encode_utf16()
        .fold(0, |hash: u32, unit| {
            hash.wrapping_mul(FACTOR).wrapping_add(unit.into())
        })
}

fn entry(quirk: &Quirk) -> Vec<u8> {
    let flags = if quirk.is_general {
        0
    } else {
        IS_GIVEN_OUT_SPARINGLY
    };
    let mut bytes = Vec::with_capacity(ENTRY_LEN);
    bytes.extend(put(&quirk.name));
    bytes.extend(hash(&quirk.name).to_le_bytes());
    bytes.extend(quirk.fixed_in.to_le_bytes());
    bytes.extend(u64::from(quirk.editions).to_le_bytes());
    bytes.extend(quirk.index.to_le_bytes());
    bytes.extend(quirk.component.to_le_bytes());
    bytes.extend(quirk.identifier);
    bytes.extend(put(&quirk.command));
    bytes.extend(flags.to_le_bytes());
    bytes
}

/// Lays quirks out the way `kernel32.dll` looks them up.
#[must_use]
pub fn table(mut quirks: Vec<Quirk>) -> Vec<u8> {
    quirks.sort_by_key(|quirk| (quirk.component, quirk.index));
    let components = quirks.last().map_or(0, |last| last.component + 1);
    let entries_at = HEADER_LEN + usize::from(components) * COMPONENT_LEN;
    let len = entries_at + quirks.len() * ENTRY_LEN + SPARE_LEN;
    let mut bytes = Vec::with_capacity(len);
    bytes.extend((quirks.len() as u16).to_le_bytes());
    bytes.extend(components.to_le_bytes());
    bytes.extend((len as u32).to_le_bytes());
    let mut first = 0;
    for component in 0..components {
        let rest = &quirks[first..];
        let count = rest.partition_point(|quirk| quirk.component == component);
        bytes.extend((count as u16).to_le_bytes());
        bytes.extend(((count * ENTRY_LEN) as u32).to_le_bytes());
        bytes.extend(component.to_le_bytes());
        bytes.extend(((entries_at + first * ENTRY_LEN) as u64).to_le_bytes());
        first += count;
    }
    bytes.extend(quirks.iter().flat_map(entry));
    bytes.resize(len, 0);
    bytes
}
