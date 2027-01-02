use rikka_nt_abi::NtStatus;
use rikka_nt_domains::{Invalid, Rules};
use rikka_nt_machine::Machine;

use super::host::failed;

const INVALID_NAME: NtStatus = NtStatus(0xc000_0716);

mod flag {
    pub(super) const ALLOWS_UNASSIGNED: u32 = 1;
    pub(super) const IS_STRICT: u32 = 2;
}

pub(super) fn convert(
    machine: &Machine,
    [from, len, to, rest]: [u64; 4],
    convert: impl Fn(&[u16], Rules) -> Result<Vec<u16>, Invalid>,
) -> Result<u64, NtStatus> {
    const LETTER_LEN: usize = size_of::<u16>();
    let (room, flags) = (rest as u32, (rest >> 32) as u32);
    if flags & !(flag::ALLOWS_UNASSIGNED | flag::IS_STRICT) != 0 {
        return Err(NtStatus::INVALID_PARAMETER);
    }
    let rules = Rules {
        is_strict: flags & flag::IS_STRICT != 0,
    };
    let bytes = machine.read(from, len as usize * LETTER_LEN);
    let bytes = bytes.map_err(failed)?;
    let (letters, _) = bytes.as_chunks::<LETTER_LEN>();
    let name: Vec<u16> = letters.iter().copied().map(u16::from_le_bytes).collect();
    let converted = convert(&name, rules).map_err(|Invalid| INVALID_NAME)?;
    if room != 0 {
        if converted.len() > room as usize {
            return Err(NtStatus::BUFFER_TOO_SMALL);
        }
        let bytes: Vec<u8> = converted
            .iter()
            .copied()
            .flat_map(u16::to_le_bytes)
            .collect();
        machine.write(to, &bytes).map_err(failed)?;
    }
    Ok(converted.len() as u64)
}
