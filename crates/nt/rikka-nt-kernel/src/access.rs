use rikka_nt_abi::{NtStatus, ObjectAttributes};

use crate::cpu::User;
use crate::descriptor::part;
use crate::saved_theme::{Parts, split_part};
use crate::security::{Identity, Sid, group};

pub(crate) mod right {
    pub(crate) const READ_CONTROL: u32 = 0x0002_0000;
    pub(crate) const WRITE_DAC: u32 = 0x0004_0000;
    pub(crate) const WRITE_OWNER: u32 = 0x0008_0000;
    pub(crate) const SYSTEM_SECURITY: u32 = 0x0100_0000;
    pub(crate) const MAXIMUM_ALLOWED: u32 = 0x0200_0000;

    pub(crate) const PROCESS_TERMINATE: u32 = 0x1;
    pub(crate) const PROCESS_CREATE_THREAD: u32 = 0x2;
    pub(crate) const PROCESS_CHANGE_MEMORY: u32 = 0x8;
    pub(crate) const PROCESS_READ_MEMORY: u32 = 0x10;
    pub(crate) const PROCESS_WRITE_MEMORY: u32 = 0x20;
    pub(crate) const PROCESS_COPY_HANDLES: u32 = 0x40;
    pub(crate) const PROCESS_CREATE_PROCESS: u32 = 0x80;
    pub(crate) const PROCESS_SET_QUOTA: u32 = 0x100;
    pub(crate) const PROCESS_SET_INFORMATION: u32 = 0x200;
    pub(crate) const PROCESS_SUSPEND_RESUME: u32 = 0x800;
    pub(crate) const PROCESS_SET_LIMITED_INFORMATION: u32 = 0x2000;

    pub(crate) const THREAD_TERMINATE: u32 = 0x1;
    pub(crate) const THREAD_GET_CONTEXT: u32 = 0x8;
    pub(crate) const THREAD_SET_CONTEXT: u32 = 0x10;
}

const TAKE_OWNERSHIP: u32 = 9;
const SECURITY: u32 = 8;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Mapping {
    read: u32,
    write: u32,
    execute: u32,
    all: u32,
}

impl Mapping {
    pub(crate) const FILE: Self = Self::new([0x12_0089, 0x12_0116, 0x12_00a0, 0x1f_01ff]);

    pub(crate) const fn new([read, write, execute, all]: [u32; 4]) -> Self {
        Self {
            read,
            write,
            execute,
            all,
        }
    }

    pub(crate) fn granted(&self, rights: u32) -> u32 {
        let all = if rights & right::MAXIMUM_ALLOWED == 0 {
            0
        } else {
            self.all
        };
        self.specific(rights & !right::MAXIMUM_ALLOWED) | all
    }

    pub(crate) fn specific(&self, rights: u32) -> u32 {
        let generic = [
            (0x8000_0000, self.read),
            (0x4000_0000, self.write),
            (0x2000_0000, self.execute),
            (0x1000_0000, self.all),
        ];
        generic.into_iter().fold(rights, |rights, (bit, specific)| {
            if rights & bit == 0 {
                rights
            } else {
                rights & !bit | specific
            }
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Effect {
    Allows,
    Denies,
    Labels,
    Trusts,
}

#[derive(Debug)]
struct Entry {
    effect: Effect,
    rights: u32,
    sid: Sid,
    kind: Option<[u8; 16]>,
}

impl Entry {
    const RIGHTS_AT: usize = 1;
    const KIND_AT: usize = 5;

    fn to_bytes(&self) -> Vec<u8> {
        let effect = match self.effect {
            Effect::Allows => 0,
            Effect::Denies => 1,
            Effect::Labels => 2,
            Effect::Trusts => 3,
        };
        let mut bytes = vec![effect];
        bytes.extend(self.rights.to_le_bytes());
        bytes.push(self.kind.is_some().into());
        bytes.extend(self.kind.unwrap_or_default());
        bytes.extend(self.sid.to_bytes());
        bytes
    }

    fn from_bytes(bytes: &[u8]) -> Result<Self, NtStatus> {
        let broken = NtStatus::INVALID_ACL;
        let rights = bytes.get(Self::RIGHTS_AT..).and_then(<[u8]>::first_chunk);
        let has_kind = bytes.get(Self::KIND_AT).ok_or(broken)?;
        let rest = &bytes[Self::KIND_AT + 1..];
        let (kind, sid) = rest.split_first_chunk().ok_or(broken)?;
        Ok(Self {
            effect: match bytes[0] {
                0 => Effect::Allows,
                1 => Effect::Denies,
                2 => Effect::Labels,
                _ => Effect::Trusts,
            },
            rights: u32::from_le_bytes(*rights.ok_or(broken)?),
            sid: Sid::from_bytes(sid)?,
            kind: (*has_kind != 0).then_some(*kind),
        })
    }
}

#[derive(Debug)]
pub(crate) struct Descriptor {
    owner: Option<Sid>,
    access: Option<Vec<Entry>>,
    labels: Vec<Entry>,
}

fn read_sid(at: User<u8>) -> Result<Sid, NtStatus> {
    let len = Sid::len_of(at.cast().read()?);
    Sid::from_bytes(&at.read_all(len)?)
}

fn read_entries(at: User<u8>) -> Result<Vec<Entry>, NtStatus> {
    const HEADER_LEN: usize = 8;
    let [_, len, count, _] = at.cast::<[u16; 4]>().read()?;
    let bytes = at.read_all(len.into())?;
    let mut rest = bytes.get(HEADER_LEN..).unwrap_or_default();
    let mut entries = Vec::new();
    for _ in 0..count {
        let [kind, flags, low, high, ..] = *rest else {
            return Err(NtStatus::INVALID_ACL);
        };
        let len = usize::from(u16::from_le_bytes([low, high]));
        let entry = rest.get(..len).ok_or(NtStatus::INVALID_ACL)?;
        rest = &rest[len.max(1).min(rest.len())..];
        entries.extend(entry_of(kind, flags, entry)?);
    }
    Ok(entries)
}

fn entry_of(kind: u8, flags: u8, bytes: &[u8]) -> Result<Option<Entry>, NtStatus> {
    const ONLY_INHERITED: u8 = 0x8;
    const ALLOWED: u8 = 0;
    const DENIED: u8 = 1;
    const AUDITED: u8 = 2;
    const ALLOWED_FOR_PART: u8 = 5;
    const DENIED_FOR_PART: u8 = 6;
    const AUDITED_FOR_PART: u8 = 7;
    const LABEL: u8 = 0x11;
    const TRUST: u8 = 0x14;
    const HAS_KIND: u32 = 1;
    const HAS_INHERITED_KIND: u32 = 2;
    const GUID_LEN: usize = 16;
    let number = |at: usize| {
        let bytes = bytes.get(at..at + 4).ok_or(NtStatus::INVALID_ACL)?;
        Ok::<_, NtStatus>(u32::from_le_bytes(bytes.try_into().unwrap_or_default()))
    };
    let effect = match kind {
        ALLOWED | ALLOWED_FOR_PART => Effect::Allows,
        DENIED | DENIED_FOR_PART => Effect::Denies,
        LABEL => Effect::Labels,
        TRUST => Effect::Trusts,
        kind if part::of_entry(kind) != part::AUDIT => return Ok(None),
        AUDITED | AUDITED_FOR_PART => return Ok(None),
        kind => {
            tracing::debug!(kind, flags, ?bytes, "unknown entry of access list");
            return Ok(None);
        }
    };
    if flags & ONLY_INHERITED != 0 {
        return Ok(None);
    }
    let rights = number(4)?;
    let mut sid_at = 8;
    let mut part = None;
    if matches!(kind, ALLOWED_FOR_PART | DENIED_FOR_PART) {
        let has = number(8)?;
        sid_at = 12;
        if has & HAS_KIND != 0 {
            let guid = bytes.get(sid_at..sid_at + GUID_LEN);
            part = guid.and_then(|guid| guid.try_into().ok());
            sid_at += GUID_LEN;
        }
        if has & HAS_INHERITED_KIND != 0 {
            sid_at += GUID_LEN;
        }
    }
    let sid = Sid::from_bytes(bytes.get(sid_at..).ok_or(NtStatus::INVALID_ACL)?)?;
    Ok(Some(Entry {
        effect,
        rights,
        sid,
        kind: part,
    }))
}

impl Descriptor {
    pub(crate) fn of_new(attributes: User<ObjectAttributes>) -> Result<Option<Self>, NtStatus> {
        let Some(attributes) = attributes.given() else {
            return Ok(None);
        };
        let at = User::new(attributes.read()?.security_descriptor);
        at.given().map(Self::read).transpose()
    }

    pub(crate) fn read(at: User<u8>) -> Result<Self, NtStatus> {
        const HAS_ACCESS_LIST: u16 = 0x4;
        const HAS_AUDIT_LIST: u16 = 0x10;
        const IS_RELATIVE: u16 = 0x8000;
        let at = at.given().ok_or(NtStatus::INVALID_SECURITY_DESCR)?;
        let [_, control] = at.cast::<[u16; 2]>().read()?;
        let [owner, _, audit, access] = if control & IS_RELATIVE != 0 {
            let offsets = at.byte_offset(4).cast::<[u32; 4]>().read()?;
            offsets.map(|offset| match offset {
                0 => User::new(0),
                offset => at.byte_offset(offset as usize),
            })
        } else {
            let pointers = at.byte_offset(8).cast::<[u64; 4]>().read()?;
            pointers.map(User::new)
        };
        let entries = |at: User<u8>| at.given().map(read_entries).transpose();
        Ok(Self {
            owner: owner.given().map(read_sid).transpose()?,
            access: if control & HAS_ACCESS_LIST == 0 {
                None
            } else {
                entries(access)?
            },
            labels: if control & HAS_AUDIT_LIST == 0 {
                Vec::new()
            } else {
                entries(audit)?.unwrap_or_default()
            },
        })
    }

    pub(crate) fn to_bytes(&self) -> Vec<u8> {
        let mut parts = Parts::default();
        let owner = self.owner.as_ref().map(Sid::to_bytes);
        parts.add(&owner.unwrap_or_default());
        parts.add(&[self.access.is_some().into()]);
        for entries in [self.access.as_ref(), Some(&self.labels)] {
            let entries = entries.into_iter().flatten().map(Entry::to_bytes);
            let mut list = Parts::default();
            entries.for_each(|entry| list.add(&entry));
            parts.add(&list.0);
        }
        parts.0
    }

    pub(crate) fn from_bytes(bytes: &[u8]) -> Result<Self, NtStatus> {
        let split = |bytes| split_part(bytes).ok_or(NtStatus::INVALID_SECURITY_DESCR);
        let entries = |mut list: &[u8]| {
            let mut entries = Vec::new();
            while !list.is_empty() {
                let (entry, rest) = split_part(list).ok_or(NtStatus::INVALID_ACL)?;
                entries.push(Entry::from_bytes(entry)?);
                list = rest;
            }
            Ok::<_, NtStatus>(entries)
        };
        let (owner, rest) = split(bytes)?;
        let (has_access, rest) = split(rest)?;
        let (access, rest) = split(rest)?;
        let (labels, _) = split(rest)?;
        Ok(Self {
            owner: (!owner.is_empty())
                .then(|| Sid::from_bytes(owner))
                .transpose()?,
            access: (has_access != [0]).then(|| entries(access)).transpose()?,
            labels: entries(labels)?,
        })
    }

    fn granted(
        &self,
        mapping: &Mapping,
        part: Option<&[u8; 16]>,
        is_meant: impl Fn(&Sid, Effect) -> bool,
    ) -> u32 {
        let Some(entries) = &self.access else {
            return mapping.all | STANDARD_RIGHTS;
        };
        let (mut allowed, mut denied) = (0, 0);
        for entry in entries {
            let is_about = entry.kind.is_none() || entry.kind.as_ref() == part;
            if !is_about || !is_meant(&entry.sid, entry.effect) {
                continue;
            }
            let rights = mapping.specific(entry.rights);
            match entry.effect {
                Effect::Allows => allowed |= rights & !denied,
                Effect::Denies => denied |= rights & !allowed,
                Effect::Labels | Effect::Trusts => {}
            }
        }
        allowed
    }

    fn withheld(&self, identity: &Identity, mapping: &Mapping, contained: u32) -> u32 {
        const NO_WRITING: u32 = 1;
        const NO_READING: u32 = 2;
        const NO_EXECUTING: u32 = 4;
        const MEDIUM: u32 = 0x2000;
        let own = identity.integrity().unwrap_or(MEDIUM);
        let labels = self.labels.iter();
        let label = labels
            .filter(|entry| entry.effect == Effect::Labels)
            .find_map(|entry| Some((entry.sid.last_part()?, entry.rights)));
        let (needed, policy) = label.unwrap_or((MEDIUM, NO_WRITING));
        if own >= needed {
            return 0;
        }
        let withheld = |rule: u32, rights: u32| if policy & rule == 0 { 0 } else { rights };
        let shared = mapping.read | mapping.execute;
        let given = if needed <= MEDIUM { contained } else { 0 };
        let refused = withheld(NO_WRITING, mapping.write & !shared)
            | withheld(NO_READING, mapping.read)
            | withheld(NO_EXECUTING, mapping.execute);
        refused & !given
    }

    fn distrusted(&self, identity: &Identity, mapping: &Mapping) -> u32 {
        let labels = self.labels.iter();
        let label = labels
            .filter(|entry| entry.effect == Effect::Trusts)
            .find_map(|entry| Some((entry.sid.trust()?, entry.rights)));
        match label {
            Some((needed, rights)) if !identity.trust.reaches(needed) => !mapping.specific(rights),
            _ => 0,
        }
    }

    pub(crate) fn check(
        &self,
        identity: &Identity,
        wanted: u32,
        mapping: &Mapping,
        principal: Option<&Sid>,
        part: Option<&[u8; 16]>,
    ) -> Result<u32, NtStatus> {
        let wants_all = wanted & right::MAXIMUM_ALLOWED != 0;
        let wanted = mapping.specific(wanted & !right::MAXIMUM_ALLOWED);
        let itself = Sid::itself();
        let resolved = |sid: &Sid| match principal {
            Some(principal) if *sid == itself => principal.clone(),
            _ => sid.clone(),
        };
        let is_own = |sid: &Sid, effect: Effect| {
            let sid = resolved(sid);
            sid == identity.user
                || identity.groups.iter().any(|(known, attributes)| {
                    let counts = group::ENABLED | group::INTEGRITY_ENABLED;
                    let denies = effect == Effect::Denies && attributes & group::DENY_ONLY != 0;
                    *known == sid && (attributes & counts != 0 || denies)
                })
        };
        let mut granted = self.granted(mapping, part, is_own);
        if !identity.restricted.is_empty() {
            let is_listed = |sid: &Sid, _: Effect| {
                let sid = resolved(sid);
                identity.restricted.iter().any(|(known, _)| *known == sid)
            };
            let free = if identity.is_restricted_in_writing {
                !(mapping.write & !(mapping.read | mapping.execute))
            } else {
                0
            };
            granted &= self.granted(mapping, part, is_listed) | free;
        }
        let contained = identity.container.as_ref().map(|container| {
            self.granted(mapping, part, |sid, _| {
                identity.is_contained_as(container, sid)
            })
        });
        granted &= contained.unwrap_or(u32::MAX);
        if self
            .owner
            .as_ref()
            .is_some_and(|owner| is_own(owner, Effect::Allows))
        {
            granted |= right::READ_CONTROL | right::WRITE_DAC;
        }
        if identity.uses(TAKE_OWNERSHIP) {
            granted |= right::WRITE_OWNER;
        }
        if identity.uses(SECURITY) {
            granted |= right::SYSTEM_SECURITY;
        }
        granted &= !self.withheld(identity, mapping, contained.unwrap_or(0));
        granted &= !self.distrusted(identity, mapping);
        if wanted & !granted != 0 {
            let is_privilege = wanted & !granted == right::SYSTEM_SECURITY;
            return Err(if is_privilege {
                NtStatus::PRIVILEGE_NOT_HELD
            } else {
                NtStatus::ACCESS_DENIED
            });
        }
        if !wants_all {
            return Ok(wanted);
        }
        if granted == 0 {
            Err(NtStatus::ACCESS_DENIED)
        } else {
            Ok(wanted | granted & !right::SYSTEM_SECURITY)
        }
    }
}

const STANDARD_RIGHTS: u32 =
    0x0011_0000 | right::READ_CONTROL | right::WRITE_DAC | right::WRITE_OWNER;
