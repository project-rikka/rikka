use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use rikka_nt_abi::NtStatus;
use rikka_nt_protection::Trust;
use rikka_nt_shared::Mutex;

use crate::claims::Claims;
use crate::objects::Object;
use crate::session::Session;

const NT_AUTHORITY: u8 = 5;
const PACKAGE_AUTHORITY: u8 = 15;
const MANDATORY_LABEL: u8 = 16;
const TRUST_AUTHORITY: u8 = 19;

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Sid {
    authority: [u8; 6],
    parts: Vec<u32>,
}

impl std::fmt::Debug for Sid {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.to_text())
    }
}

impl Sid {
    pub(crate) fn new(authority: u8, parts: &[u32]) -> Self {
        Self {
            authority: [0, 0, 0, 0, 0, authority],
            parts: parts.to_vec(),
        }
    }

    pub(crate) fn user() -> Self {
        let person = Session::current().person.get();
        person.cloned().unwrap_or_else(Self::administrators)
    }

    pub(crate) fn system() -> Self {
        Self::new(NT_AUTHORITY, &[18])
    }

    pub(crate) fn administrators() -> Self {
        Self::new(NT_AUTHORITY, &[32, 544])
    }

    pub(crate) fn itself() -> Self {
        Self::new(NT_AUTHORITY, &[10])
    }

    fn all_packages() -> Self {
        Self::new(PACKAGE_AUTHORITY, &[2, 1])
    }

    fn all_restricted_packages() -> Self {
        Self::new(PACKAGE_AUTHORITY, &[2, 2])
    }

    fn is_package(&self) -> bool {
        const PACKAGE: u32 = 2;
        self.authority == [0, 0, 0, 0, 0, PACKAGE_AUTHORITY] && self.parts.first() == Some(&PACKAGE)
    }

    pub(crate) fn of_trust(trust: Trust) -> Self {
        Self::new(TRUST_AUTHORITY, &trust.to_parts())
    }

    pub(crate) fn trust(&self) -> Option<Trust> {
        let parts = self.parts.as_slice().try_into().ok()?;
        (self.authority == [0, 0, 0, 0, 0, TRUST_AUTHORITY]).then(|| Trust::from_parts(parts))
    }

    pub(crate) fn last_part(&self) -> Option<u32> {
        self.parts.last().copied()
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        let mut parts = text.strip_prefix("S-1-")?.split('-');
        let authority = parts.next()?.parse().ok()?;
        let parts = parts.map(str::parse).collect::<Result<Vec<_>, _>>().ok()?;
        Some(Self::new(authority, &parts))
    }

    pub(crate) fn to_text(&self) -> String {
        let authority = self.authority.iter();
        let authority = authority.fold(0, |value, byte| value << 8 | u64::from(*byte));
        let parts = self.parts.iter().map(|part| format!("-{part}"));
        format!("S-1-{authority}{}", parts.collect::<String>())
    }

    pub(crate) fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = vec![1, self.parts.len() as u8];
        bytes.extend(self.authority);
        for part in &self.parts {
            bytes.extend(part.to_le_bytes());
        }
        bytes
    }

    pub(crate) fn len_of(header: [u8; 2]) -> usize {
        8 + usize::from(header[1]) * 4
    }

    pub(crate) fn from_bytes(bytes: &[u8]) -> Result<Self, NtStatus> {
        let header = bytes.first_chunk().ok_or(NtStatus::INVALID_SID)?;
        let bytes = bytes
            .get(..Self::len_of(*header))
            .ok_or(NtStatus::INVALID_SID)?;
        let authority = bytes[2..8].try_into().map_err(|_| NtStatus::INVALID_SID)?;
        let parts = bytes[8..].as_chunks().0;
        Ok(Self {
            authority,
            parts: parts.iter().map(|part| u32::from_le_bytes(*part)).collect(),
        })
    }
}

pub(crate) mod group {
    pub(crate) const MANDATORY: u32 = 0x1;
    pub(crate) const ENABLED_BY_DEFAULT: u32 = 0x2;
    pub(crate) const ENABLED: u32 = 0x4;
    pub(crate) const OWNER: u32 = 0x8;
    pub(crate) const DENY_ONLY: u32 = 0x10;
    pub(crate) const INTEGRITY: u32 = 0x20;
    pub(crate) const INTEGRITY_ENABLED: u32 = 0x40;
    pub(crate) const LOGON: u32 = 0xc000_0000;
    pub(crate) const MEMBER: u32 = MANDATORY | ENABLED_BY_DEFAULT | ENABLED;
}

const IS_ON: u32 = 0x3;
const PERSON_PRIVILEGES: [(u32, u32); 24] = [
    (5, 0),
    (8, 0),
    (9, 0),
    (10, 0),
    (11, 0),
    (12, 0),
    (13, 0),
    (14, 0),
    (15, 0),
    (17, 0),
    (18, 0),
    (19, 0),
    (20, 0),
    (22, 0),
    (23, IS_ON),
    (24, 0),
    (25, 0),
    (28, 0),
    (29, IS_ON),
    (30, IS_ON),
    (33, 0),
    (34, 0),
    (35, 0),
    (36, 0),
];
const SYSTEM_PRIVILEGES: std::ops::RangeInclusive<u32> = 2..=36;

const PERSON_LOGON: u64 = 0x3e7f1;
const SYSTEM_LOGON: u64 = 0x3e7;
pub(crate) const PERSON_SESSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TokenKind {
    Primary,
    Impersonation(u32),
}

pub(crate) const IMPERSONATES: u32 = 2;

#[derive(Clone, Debug)]
pub(crate) struct Container {
    pub(crate) package: Sid,
    pub(crate) capabilities: Vec<(Sid, u32)>,
    pub(crate) _held: Vec<Arc<Object>>,
}

impl Container {
    pub(crate) fn number(&self) -> u32 {
        const SPREAD: u32 = 0x0100_0193;
        let parts = self.package.parts.iter();
        parts
            .fold(0, |number: u32, part| (number ^ part).wrapping_mul(SPREAD))
            .max(1)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Identity {
    pub(crate) user: Sid,
    pub(crate) groups: Vec<(Sid, u32)>,
    pub(crate) restricted: Vec<(Sid, u32)>,
    pub(crate) is_restricted_in_writing: bool,
    pub(crate) primary_group: Sid,
    pub(crate) owner: Sid,
    pub(crate) privileges: Vec<(u32, u32)>,
    pub(crate) default_access: Vec<u8>,
    pub(crate) container: Option<Container>,
    pub(crate) claims: Claims,
    pub(crate) trust: Trust,
}

#[derive(Debug)]
pub(crate) struct Token {
    pub(crate) id: u64,
    logon: u64,
    modified: AtomicU64,
    pub(crate) kind: TokenKind,
    session: AtomicU32,
    identity: Mutex<Identity>,
}

pub(crate) fn unique_id() -> u64 {
    const FIRST: u64 = 0x1_0000;
    static NEXT: AtomicU64 = AtomicU64::new(FIRST);
    const PROCESS_SHIFT: u32 = 28;
    u64::from(rikka_nt_shared::process_id()) << PROCESS_SHIFT | NEXT.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone, Copy, Debug)]
struct Allowance {
    rights: u32,
    inheritance: u8,
}

fn access_list(entries: &[(Sid, Allowance)]) -> Vec<u8> {
    const REVISION: u8 = 2;
    let mut body = Vec::new();
    for (sid, allowance) in entries {
        let sid = sid.to_bytes();
        body.extend([0, allowance.inheritance]);
        body.extend((sid.len() as u16 + 8).to_le_bytes());
        body.extend(allowance.rights.to_le_bytes());
        body.extend(sid);
    }
    let mut list = vec![REVISION, 0];
    list.extend((body.len() as u16 + 8).to_le_bytes());
    list.extend((entries.len() as u16).to_le_bytes());
    list.extend(0u16.to_le_bytes());
    list.extend(body);
    list
}

const GENERIC_ALL: u32 = 0x1000_0000;

fn access_for(everyone: &[Sid]) -> Vec<u8> {
    let all = Allowance {
        rights: GENERIC_ALL,
        inheritance: 0,
    };
    let entries: Vec<_> = everyone.iter().map(|sid| (sid.clone(), all)).collect();
    access_list(&entries)
}

pub(crate) fn port_folder_access() -> Vec<u8> {
    const WORLD: u8 = 1;
    const FOR_WHAT_IS_BELOW: u8 = 0xb;
    const READ_AND_RUN: u32 = 0xa000_0000;
    const LOOK_AND_PASS: u32 = 0x2_0003;
    const ALL_OF_FOLDER: u32 = 0xf_000f;
    let callers = [Sid::new(WORLD, &[0]), nt(&[12]), Sid::all_packages()];
    let owners = [Sid::system(), Sid::administrators()];
    let entry = |rights, inheritance| {
        move |sid: &Sid| {
            let allowance = Allowance {
                rights,
                inheritance,
            };
            (sid.clone(), allowance)
        }
    };
    let entries: Vec<_> = (callers.iter().map(entry(LOOK_AND_PASS, 0)))
        .chain(owners.iter().map(entry(ALL_OF_FOLDER, 0)))
        .chain(callers.iter().map(entry(READ_AND_RUN, FOR_WHAT_IS_BELOW)))
        .chain(owners.iter().map(entry(GENERIC_ALL, FOR_WHAT_IS_BELOW)))
        .collect();
    access_list(&entries)
}

pub(crate) fn trace_access() -> Vec<u8> {
    const BUILT_IN: u32 = 32;
    const PERFORMANCE_LOGGERS: u32 = 559;
    const LOCAL_SERVICE: u32 = 19;
    const NETWORK_SERVICE: u32 = 20;
    const EVERYTHING: u32 = 0x12_0fff;
    let all = Allowance {
        rights: EVERYTHING,
        inheritance: 0,
    };
    let everyone = [
        Sid::system(),
        Sid::administrators(),
        nt(&[LOCAL_SERVICE]),
        nt(&[NETWORK_SERVICE]),
        nt(&[BUILT_IN, PERFORMANCE_LOGGERS]),
    ];
    access_list(&everyone.map(|sid| (sid, all)))
}

fn nt(parts: &[u32]) -> Sid {
    Sid::new(NT_AUTHORITY, parts)
}

pub(crate) fn default_access() -> Vec<u8> {
    access_for(&[Sid::user(), Sid::administrators()])
}

impl Identity {
    pub(crate) fn integrity(&self) -> Option<u32> {
        self.integrity_label().and_then(Sid::last_part)
    }

    pub(crate) fn integrity_label(&self) -> Option<&Sid> {
        let mut groups = self.groups.iter();
        let label = groups.find(|(_, attributes)| attributes & group::INTEGRITY != 0);
        label.map(|(sid, _)| sid)
    }

    pub(crate) fn uses(&self, privilege: u32) -> bool {
        const ENABLED: u32 = 2;
        let mut privileges = self.privileges.iter();
        privileges.any(|(number, state)| *number == privilege && state & ENABLED != 0)
    }

    pub(crate) fn is_equivalent(&self, other: &Self) -> bool {
        let denies = |attributes: u32| attributes & group::DENY_ONLY != 0;
        let lists = |list: &[(Sid, u32)], (sid, attributes): &(Sid, u32)| {
            list.iter()
                .any(|(known, own)| known == sid && denies(*own) == denies(*attributes))
        };
        let holds = |list: &[(u32, u32)], (number, _): &(u32, u32)| {
            list.iter().any(|(known, _)| known == number)
        };
        let covers = |one: &Self, other: &Self| {
            other.groups.iter().all(|entry| lists(&one.groups, entry))
                && other
                    .restricted
                    .iter()
                    .all(|entry| lists(&one.restricted, entry))
                && other
                    .privileges
                    .iter()
                    .all(|entry| holds(&one.privileges, entry))
        };
        self.user == other.user
            && self.package() == other.package()
            && covers(self, other)
            && covers(other, self)
    }

    pub(crate) fn is_elevated(&self) -> bool {
        let administrators = Sid::administrators();
        self.groups
            .iter()
            .any(|(sid, attributes)| *sid == administrators && attributes & group::DENY_ONLY == 0)
    }

    pub(crate) fn package(&self) -> Option<&Sid> {
        self.container.as_ref().map(|container| &container.package)
    }

    pub(crate) fn is_less_privileged(&self) -> bool {
        const SHUNS_ALL_PACKAGES: &str = "WIN://NOALLAPPPKG";
        self.container.is_some() && self.claims.has(SHUNS_ALL_PACKAGES)
    }

    pub(crate) fn is_contained_as(&self, container: &Container, sid: &Sid) -> bool {
        let has =
            |(known, attributes): &(Sid, u32)| known == sid && attributes & group::ENABLED != 0;
        *sid == container.package
            || *sid == Sid::all_restricted_packages()
            || *sid == Sid::all_packages() && !self.is_less_privileged()
            || container.capabilities.iter().any(has)
    }

    fn person() -> Self {
        let mut domain_users = Sid::user();
        domain_users.parts.pop();
        domain_users.parts.push(513);
        let logon = nt(&[5, 0, PERSON_LOGON as u32]);
        let member = group::MEMBER;
        let integrity = Sid::new(MANDATORY_LABEL, &[0x3000]);
        Self {
            user: Sid::user(),
            groups: vec![
                (domain_users.clone(), member),
                (Sid::new(1, &[0]), member),
                (Sid::administrators(), member | group::OWNER),
                (nt(&[32, 545]), member),
                (nt(&[4]), member),
                (nt(&[11]), member),
                (nt(&[15]), member),
                (logon, member | group::LOGON),
                (Sid::new(2, &[0]), member),
                (integrity, group::INTEGRITY | group::INTEGRITY_ENABLED),
            ],
            restricted: Vec::new(),
            is_restricted_in_writing: false,
            primary_group: domain_users,
            owner: Sid::user(),
            privileges: PERSON_PRIVILEGES.to_vec(),
            default_access: default_access(),
            container: None,
            claims: Claims::default(),
            trust: Trust::default(),
        }
    }

    fn anonymous() -> Self {
        let nobody = nt(&[7]);
        let integrity = Sid::new(MANDATORY_LABEL, &[0]);
        Self {
            user: nobody.clone(),
            groups: vec![
                (Sid::new(1, &[0]), group::MEMBER),
                (integrity, group::INTEGRITY | group::INTEGRITY_ENABLED),
            ],
            restricted: Vec::new(),
            is_restricted_in_writing: false,
            primary_group: nobody.clone(),
            owner: nobody.clone(),
            privileges: Vec::new(),
            default_access: access_for(&[nobody]),
            container: None,
            claims: Claims::default(),
            trust: Trust::default(),
        }
    }

    fn system() -> Self {
        let system = Sid::system();
        let by_default = group::ENABLED_BY_DEFAULT | group::ENABLED;
        let integrity = Sid::new(MANDATORY_LABEL, &[0x4000]);
        Self {
            user: system.clone(),
            groups: vec![
                (Sid::administrators(), by_default | group::OWNER),
                (Sid::new(1, &[0]), group::MEMBER),
                (nt(&[11]), group::MEMBER),
                (integrity, group::INTEGRITY | group::INTEGRITY_ENABLED),
            ],
            restricted: Vec::new(),
            is_restricted_in_writing: false,
            primary_group: system.clone(),
            owner: Sid::administrators(),
            privileges: SYSTEM_PRIVILEGES.map(|number| (number, IS_ON)).collect(),
            default_access: access_for(&[system, Sid::administrators()]),
            container: None,
            claims: Claims::default(),
            trust: Trust::default(),
        }
    }
}

impl Token {
    fn new(identity: Identity, logon: u64, session: u32, kind: TokenKind) -> Self {
        let id = unique_id();
        Self {
            id,
            logon,
            modified: AtomicU64::new(id),
            kind,
            session: AtomicU32::new(session),
            identity: Mutex::new(identity),
        }
    }

    pub(crate) fn person() -> Self {
        let kind = TokenKind::Primary;
        Self::new(Identity::person(), PERSON_LOGON, PERSON_SESSION, kind)
    }

    pub(crate) fn system() -> Self {
        Self::new(Identity::system(), SYSTEM_LOGON, 0, TokenKind::Primary)
    }

    pub(crate) fn system_beside_person() -> Self {
        let kind = TokenKind::Primary;
        Self::new(Identity::system(), SYSTEM_LOGON, PERSON_SESSION, kind)
    }

    pub(crate) fn anonymous() -> Self {
        const LOGON: u64 = 0x3e6;
        let kind = TokenKind::Impersonation(IMPERSONATES);
        Self::new(Identity::anonymous(), LOGON, PERSON_SESSION, kind)
    }

    pub(crate) fn described(identity: Identity, logon: u64, kind: TokenKind) -> Self {
        Self::new(identity, logon, 0, kind)
    }

    pub(crate) fn duplicate(&self, kind: TokenKind) -> Self {
        Self::new(self.identity(), self.logon, self.session(), kind)
    }

    pub(crate) fn trusted(self, trust: Trust) -> Self {
        self.identity.lock().trust = trust;
        self
    }

    pub(crate) fn inherited(&self) -> Self {
        let mut identity = self.identity();
        identity.claims = identity.claims.inherited();
        Self::new(identity, self.logon, self.session(), TokenKind::Primary)
    }

    pub(crate) fn contained(&self, container: Container) -> Result<Self, NtStatus> {
        const LOW: u32 = 0x1000;
        const KEPT_PRIVILEGES: [u32; 5] = [19, 23, 25, 33, 34];
        let mut identity = self.identity();
        if !container.package.is_package() {
            return Err(NtStatus::INVALID_PARAMETER);
        }
        if identity.container.is_some() {
            return Err(NtStatus::ACCESS_DENIED);
        }
        for (sid, attributes) in &mut identity.groups {
            if *attributes & group::INTEGRITY != 0 {
                *sid = Sid::new(MANDATORY_LABEL, &[LOW]);
            } else if *sid == Sid::administrators() {
                *attributes = group::DENY_ONLY;
            }
        }
        identity
            .privileges
            .retain(|(number, _)| KEPT_PRIVILEGES.contains(number));
        identity.default_access = access_for(&[
            identity.user.clone(),
            Sid::system(),
            container.package.clone(),
        ]);
        identity.container = Some(container);
        Ok(Self::new(identity, self.logon, self.session(), self.kind))
    }

    pub(crate) fn filtered(
        &self,
        disabled: &[Sid],
        dropped: impl Fn(u32) -> bool,
        restricted: Vec<(Sid, u32)>,
        in_writing: bool,
    ) -> Self {
        let mut identity = self.identity();
        if !restricted.is_empty() {
            let was_free = identity.restricted.is_empty();
            identity.is_restricted_in_writing =
                in_writing && (was_free || identity.is_restricted_in_writing);
        }
        for (sid, attributes) in &mut identity.groups {
            if disabled.contains(sid) {
                *attributes &= !(group::ENABLED | group::ENABLED_BY_DEFAULT);
                *attributes |= group::DENY_ONLY;
            }
        }
        identity.privileges.retain(|(number, _)| !dropped(*number));
        identity.restricted.extend(restricted);
        Self::new(identity, self.logon, self.session(), self.kind)
    }

    pub(crate) fn logon(&self) -> u64 {
        if self.logon == PERSON_LOGON {
            Session::current().logon.id().unwrap_or(PERSON_LOGON)
        } else {
            self.logon
        }
    }

    pub(crate) fn identity(&self) -> Identity {
        self.identity.lock().clone()
    }

    pub(crate) fn change(&self, change: impl FnOnce(&mut Identity)) {
        change(&mut self.identity.lock());
        self.modified.store(unique_id(), Ordering::Release);
    }

    pub(crate) fn modified(&self) -> u64 {
        self.modified.load(Ordering::Acquire)
    }

    pub(crate) fn session(&self) -> u32 {
        self.session.load(Ordering::Relaxed)
    }

    pub(crate) fn set_session(&self, session: u32) {
        self.session.store(session, Ordering::Relaxed);
    }

    pub(crate) fn user(&self) -> Sid {
        self.identity.lock().user.clone()
    }

    pub(crate) fn uses_privilege(&self, number: u32) -> Result<(), NtStatus> {
        const ENABLED: u32 = 0x2;
        self.identity
            .lock()
            .privileges
            .iter()
            .any(|&(known, state)| known == number && state & ENABLED != 0)
            .then_some(())
            .ok_or(NtStatus::PRIVILEGE_NOT_HELD)
    }

    pub(crate) fn has_privilege(&self, number: u64) -> Result<(), NtStatus> {
        self.identity
            .lock()
            .privileges
            .iter()
            .any(|&(known, _)| u64::from(known) == number)
            .then_some(())
            .ok_or(NtStatus::PRIVILEGE_NOT_HELD)
    }
}
