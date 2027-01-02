use rikka_nt_abi::NtStatus;
use rikka_nt_protection::Trust;

use crate::cpu::User;
use crate::security::Sid;

pub(crate) mod part {
    pub(crate) const OWNER: u32 = 1;
    pub(crate) const GROUP: u32 = 2;
    pub(crate) const ACCESS: u32 = 4;
    pub(crate) const AUDIT: u32 = 8;
    pub(crate) const LABEL: u32 = 0x10;
    const ATTRIBUTE: u32 = 0x20;
    const SCOPE: u32 = 0x40;
    pub(crate) const TRUST: u32 = 0x80;
    const FILTER: u32 = 0x100;
    pub(crate) const AUDITS: u32 = AUDIT | LABEL | ATTRIBUTE | SCOPE | TRUST | FILTER;
    pub(crate) const PROTECTED_ACCESS: u32 = 0x8000_0000;
    pub(crate) const UNPROTECTED_ACCESS: u32 = 0x2000_0000;

    pub(crate) fn of_entry(kind: u8) -> u32 {
        match kind {
            0x11 => LABEL,
            0x12 => ATTRIBUTE,
            0x13 => SCOPE,
            0x14 => TRUST,
            0x15 => FILTER,
            _ => AUDIT,
        }
    }
}

const HAS_ACCESS: u16 = 0x0004;
const HAS_AUDIT: u16 = 0x0010;
const ACCESS_IS_INHERITED: u16 = 0x0400;
const ACCESS_IS_PROTECTED: u16 = 0x1000;
const IS_RELATIVE: u16 = 0x8000;
const HEADER_LEN: usize = 20;

#[derive(Clone, Debug, Default)]
pub(crate) struct Parts {
    owner: Option<Vec<u8>>,
    group: Option<Vec<u8>>,
    audit: Option<Vec<u8>>,
    access: Option<Vec<u8>>,
    marks: u16,
}

const LIST_HEADER_LEN: usize = 8;

fn list_len(header: [u16; 4]) -> usize {
    header[1].into()
}

fn list_of(entries: &[&[u8]]) -> Vec<u8> {
    const REVISION: u16 = 2;
    let len = LIST_HEADER_LEN + entries.iter().map(|entry| entry.len()).sum::<usize>();
    let header = [REVISION, len as u16, entries.len() as u16, 0];
    let header = header.into_iter().flat_map(u16::to_le_bytes);
    header
        .chain(entries.iter().copied().flatten().copied())
        .collect()
}

fn entries_of(list: Option<&Vec<u8>>, parts: u32) -> Vec<&[u8]> {
    let mut rest = list
        .and_then(|list| list.get(LIST_HEADER_LEN..))
        .unwrap_or_default();
    let mut entries = Vec::new();
    while let [kind, _, low, high, ..] = *rest {
        let len = usize::from(u16::from_le_bytes([low, high]));
        let Some((entry, after)) = rest.split_at_checked(len).filter(|_| len != 0) else {
            break;
        };
        if part::of_entry(kind) & parts != 0 {
            entries.push(entry);
        }
        rest = after;
    }
    entries
}

impl Parts {
    pub(crate) fn usual(owner: &Sid, group: &Sid, access: Vec<u8>) -> Self {
        Self {
            owner: Some(owner.to_bytes()),
            group: Some(group.to_bytes()),
            audit: None,
            access: Some(access),
            marks: 0,
        }
    }

    pub(crate) fn with_label(self, integrity: &Sid, policy: u32) -> Self {
        const HEADER_LEN: usize = 8;
        const IS_LABEL: u16 = 0x11;
        let sid = integrity.to_bytes();
        let mut entry: Vec<u8> = [IS_LABEL, (HEADER_LEN + sid.len()) as u16]
            .into_iter()
            .flat_map(u16::to_le_bytes)
            .collect();
        entry.extend(policy.to_le_bytes());
        entry.extend(sid);
        Self {
            audit: Some(list_of(&[&entry])),
            ..self
        }
    }

    pub(crate) fn trust(&self) -> Option<Trust> {
        const SID_AT: usize = 8;
        let entries = entries_of(self.audit.as_ref(), part::TRUST);
        Sid::from_bytes(entries.first()?.get(SID_AT..)?)
            .ok()?
            .trust()
    }

    pub(crate) fn read(at: User<u8>) -> Result<Self, NtStatus> {
        let at = at.given().ok_or(NtStatus::INVALID_SECURITY_DESCR)?;
        let [_, control] = at.cast::<[u16; 2]>().read()?;
        let [owner, group, audit, access] = if control & IS_RELATIVE != 0 {
            let offsets = at.byte_offset(4).cast::<[u32; 4]>().read()?;
            offsets.map(|offset| match offset {
                0 => User::new(0),
                offset => at.byte_offset(offset as usize),
            })
        } else {
            at.byte_offset(8).cast::<[u64; 4]>().read()?.map(User::new)
        };
        let account = |at: User<u8>| {
            let at = at.given()?;
            Some(
                at.cast()
                    .read()
                    .and_then(|head| at.read_all(Sid::len_of(head))),
            )
        };
        let list = |mark: u16, at: User<u8>| {
            (control & mark != 0).then(|| match at.given() {
                Some(at) => at.read_all(list_len(at.cast().read()?)),
                None => Ok(Vec::new()),
            })
        };
        Ok(Self {
            owner: account(owner).transpose()?,
            group: account(group).transpose()?,
            audit: list(HAS_AUDIT, audit).transpose()?,
            access: list(HAS_ACCESS, access).transpose()?,
            marks: control & (ACCESS_IS_INHERITED | ACCESS_IS_PROTECTED),
        })
    }

    pub(crate) fn decode(bytes: &[u8]) -> Option<Self> {
        let header = bytes.get(..HEADER_LEN)?;
        let control = u16::from_le_bytes([header[2], header[3]]);
        let (offsets, _) = header[4..].as_chunks();
        let rest = |index: usize| match u32::from_le_bytes(offsets[index]) {
            0 => None,
            offset => bytes.get(offset as usize..),
        };
        let account = |index: usize| {
            let bytes = rest(index)?;
            let len = Sid::len_of(bytes.first_chunk().copied()?);
            Some(bytes.get(..len)?.to_vec())
        };
        let list = |mark: u16, index: usize| {
            (control & mark != 0).then(|| {
                let list = rest(index).and_then(|bytes| {
                    let len = u16::from_le_bytes([*bytes.get(2)?, *bytes.get(3)?]);
                    bytes.get(..len.into())
                });
                list.unwrap_or_default().to_vec()
            })
        };
        Some(Self {
            owner: account(0),
            group: account(1),
            audit: list(HAS_AUDIT, 2),
            access: list(HAS_ACCESS, 3),
            marks: control & (ACCESS_IS_INHERITED | ACCESS_IS_PROTECTED),
        })
    }

    pub(crate) fn present(&self) -> u32 {
        let parts = [
            (part::OWNER, &self.owner),
            (part::GROUP, &self.group),
            (part::ACCESS, &self.access),
            (part::AUDITS, &self.audit),
        ];
        let there = parts.iter().filter(|(_, bytes)| bytes.is_some());
        there.fold(0, |all, (part, _)| all | part)
    }

    pub(crate) fn change(&mut self, given: Self, changed: u32) {
        if changed & part::OWNER != 0 {
            self.owner = given.owner;
        }
        if changed & part::GROUP != 0 {
            self.group = given.group;
        }
        let audits = changed & part::AUDITS;
        if audits != 0 {
            let mut entries = entries_of(self.audit.as_ref(), part::AUDITS & !audits);
            entries.extend(entries_of(given.audit.as_ref(), audits));
            let has_list = given.audit.is_some() || !entries.is_empty();
            self.audit = has_list.then(|| list_of(&entries));
        }
        if changed & part::ACCESS != 0 {
            self.access = given.access;
            self.marks = given.marks;
        }
        if changed & part::PROTECTED_ACCESS != 0 {
            self.marks |= ACCESS_IS_PROTECTED;
        }
        if changed & part::UNPROTECTED_ACCESS != 0 {
            self.marks &= !ACCESS_IS_PROTECTED;
        }
    }

    pub(crate) fn encode(&self, wanted: u32) -> Vec<u8> {
        const REVISION: u8 = 1;
        let mut control = IS_RELATIVE;
        let mut offsets = [0_u32; 4];
        let mut body: Vec<u8> = Vec::new();
        let audits = entries_of(self.audit.as_ref(), wanted);
        let has_audits = self.audit.is_some() && (wanted & part::AUDIT != 0 || !audits.is_empty());
        let audit = has_audits.then(|| list_of(&audits));
        let parts = [
            (part::OWNER, &self.owner, 0),
            (part::GROUP, &self.group, 0),
            (part::AUDITS, &audit, HAS_AUDIT),
            (part::ACCESS, &self.access, HAS_ACCESS | self.marks),
        ];
        for ((bits, part, mark), offset) in parts.into_iter().zip(&mut offsets) {
            let Some(part) = part.as_ref().filter(|_| wanted & bits != 0) else {
                continue;
            };
            control |= mark;
            if !part.is_empty() {
                *offset = (HEADER_LEN + body.len()) as u32;
                body.extend(part);
            }
        }
        let mut bytes = vec![REVISION, 0];
        bytes.extend(control.to_le_bytes());
        bytes.extend(offsets.iter().flat_map(|offset| offset.to_le_bytes()));
        bytes.extend(body);
        bytes
    }
}
