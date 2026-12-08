use std::io::{self, Read, Seek, SeekFrom};

pub(crate) const HEAD: usize = 64 * 1024;

const ISO_SECTOR: u64 = 2048;
const FIRST_DESCRIPTOR: u64 = 16;
const MOST_DESCRIPTORS: u64 = 32;
const STANDARD_ID: &[u8] = b"CD001";
const EL_TORITO: &[u8] = b"EL TORITO SPECIFICATION";
const PRIMARY: u8 = 1;
const BOOT_RECORD: u8 = 0;
const TERMINATOR: u8 = 255;
const VOLUME_ID: std::ops::Range<usize> = 40..72;
const CATALOG_POINTER: std::ops::Range<usize> = 71..75;
const CATALOG_ENTRY: usize = 32;
const VALIDATION_HEADER: u8 = 0x01;
const SECTION_MORE: u8 = 0x90;
const SECTION_LAST: u8 = 0x91;
const PLATFORM_EFI: u8 = 0xEF;
const MBR_SIGNATURE: [u8; 2] = [0x55, 0xAA];
const MBR_TABLE: usize = 446;
const MBR_ENTRY: usize = 16;
const GPT_SIGNATURE: &[u8] = b"EFI PART";
const GPT_OFFSETS: [usize; 2] = [512, 4096];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Partitioned,
    Iso { uefi: bool },
    Raw,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Probe {
    pub(crate) layout: Layout,
    pub(crate) label: Option<String>,
}

pub(crate) fn probe(head: &[u8], source: &mut (impl Read + Seek)) -> io::Result<Probe> {
    let mut found = probe_head(head);
    if let Layout::Iso { uefi: false } = found.layout
        && let Some(catalog) = catalog_sector(head)
        && (catalog + 1) * ISO_SECTOR > head.len() as u64
    {
        source.seek(SeekFrom::Start(catalog * ISO_SECTOR))?;
        let mut sector = vec![0; ISO_SECTOR as usize];
        source.read_exact(&mut sector)?;
        found.layout = Layout::Iso {
            uefi: boots_uefi(&sector),
        };
    }
    Ok(found)
}

pub(crate) fn probe_head(head: &[u8]) -> Probe {
    let label = primary_label(head);
    let layout = if is_partitioned(head) {
        Layout::Partitioned
    } else if label.is_some() || descriptor(head, FIRST_DESCRIPTOR).is_some() {
        Layout::Iso {
            uefi: catalog_in_head(head),
        }
    } else {
        Layout::Raw
    };
    Probe { layout, label }
}

pub(crate) fn read_head(source: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut head = Vec::with_capacity(HEAD);
    source.take(HEAD as u64).read_to_end(&mut head)?;
    Ok(head)
}

fn is_partitioned(head: &[u8]) -> bool {
    let gpt = GPT_OFFSETS
        .iter()
        .any(|offset| head.get(*offset..*offset + GPT_SIGNATURE.len()) == Some(GPT_SIGNATURE));
    let mbr = head.get(510..512) == Some(&MBR_SIGNATURE[..])
        && (0..4).any(|index| {
            let entry = MBR_TABLE + index * MBR_ENTRY;
            head.get(entry + 4).is_some_and(|kind| *kind != 0)
                && head
                    .get(entry + 12..entry + 16)
                    .is_some_and(|sectors| sectors.iter().any(|byte| *byte != 0))
        });
    gpt || mbr
}

fn descriptor(head: &[u8], index: u64) -> Option<&[u8]> {
    let start = usize::try_from(index * ISO_SECTOR).ok()?;
    let sector = head.get(start..start + ISO_SECTOR as usize)?;
    (sector.get(1..6) == Some(STANDARD_ID)).then_some(sector)
}

fn descriptors(head: &[u8]) -> impl Iterator<Item = &[u8]> {
    (FIRST_DESCRIPTOR..FIRST_DESCRIPTOR + MOST_DESCRIPTORS)
        .map_while(|index| descriptor(head, index))
        .take_while(|sector| sector[0] != TERMINATOR)
}

fn primary_label(head: &[u8]) -> Option<String> {
    let primary = descriptors(head).find(|sector| sector[0] == PRIMARY)?;
    let label = String::from_utf8_lossy(&primary[VOLUME_ID])
        .trim()
        .to_owned();
    (!label.is_empty()).then_some(label)
}

fn catalog_sector(head: &[u8]) -> Option<u64> {
    let record = descriptors(head)
        .find(|sector| sector[0] == BOOT_RECORD && sector[7..].starts_with(EL_TORITO))?;
    let pointer: [u8; 4] = record[CATALOG_POINTER].try_into().ok()?;
    Some(u64::from(u32::from_le_bytes(pointer)))
}

fn catalog_in_head(head: &[u8]) -> bool {
    let Some(catalog) = catalog_sector(head) else {
        return false;
    };
    let Ok(start) = usize::try_from(catalog * ISO_SECTOR) else {
        return false;
    };
    head.get(start..start + ISO_SECTOR as usize)
        .is_some_and(boots_uefi)
}

fn boots_uefi(catalog: &[u8]) -> bool {
    let mut entries = catalog.as_chunks::<CATALOG_ENTRY>().0.iter();
    let Some(validation) = entries.next() else {
        return false;
    };
    if validation[0] != VALIDATION_HEADER || validation[30..32] != MBR_SIGNATURE {
        return false;
    }
    if validation[1] == PLATFORM_EFI {
        return true;
    }
    entries
        .filter(|entry| matches!(entry[0], SECTION_MORE | SECTION_LAST))
        .any(|section| section[1] == PLATFORM_EFI)
}
