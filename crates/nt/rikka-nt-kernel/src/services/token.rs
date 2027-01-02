use std::sync::Arc;

use rikka_nt_abi::{Handle, NtStatus, ObjectAttributes, Plain, UnicodeString};
use rikka_nt_protection::Trust;

use super::arguments::{DONE, Flag, Reply};
use super::fields::Fields;
use super::room;
use crate::claims::Claims;
use crate::cpu::User;
use crate::objects::{Name, Object, read_text};
use crate::process::Process;
use crate::security::{
    Container, IMPERSONATES, Identity, Sid, Token, TokenKind, default_access, group,
};

const USER: u32 = 1;
const GROUPS: u32 = 2;
const PRIVILEGES: u32 = 3;
const OWNER: u32 = 4;
const PRIMARY_GROUP: u32 = 5;
const DEFAULT_DACL: u32 = 6;
const SOURCE: u32 = 7;
const TYPE: u32 = 8;
const IMPERSONATION_LEVEL: u32 = 9;
const STATISTICS: u32 = 10;
const RESTRICTED_SIDS: u32 = 11;
const SESSION: u32 = 12;
const GROUPS_AND_PRIVILEGES: u32 = 13;
const IS_INERT: u32 = 15;
const ORIGIN: u32 = 17;
const ELEVATION_TYPE: u32 = 18;
const LINKED_TOKEN: u32 = 19;
const ELEVATION: u32 = 20;
const HAS_RESTRICTIONS: u32 = 21;
const VIRTUALIZATION_ALLOWED: u32 = 23;
const VIRTUALIZATION_ENABLED: u32 = 24;
const INTEGRITY_LEVEL: u32 = 25;
const UI_ACCESS: u32 = 26;
const MANDATORY_POLICY: u32 = 27;
const LOGON_SID: u32 = 28;
const IS_APP_CONTAINER: u32 = 29;
const CAPABILITIES: u32 = 30;
const APP_CONTAINER_SID: u32 = 31;
const APP_CONTAINER_NUMBER: u32 = 32;
const USER_CLAIMS: u32 = 33;
const DEVICE_CLAIMS: u32 = 34;
const DEVICE_GROUPS: u32 = 37;
const SECURITY_ATTRIBUTES: u32 = 39;
const IS_RESTRICTED: u32 = 40;
const TRUST_LEVEL: u32 = 41;
const PRIVATE_NAME_SPACE: u32 = 42;
const SINGLETON_ATTRIBUTES: u32 = 43;
const OBJECT_ISOLATION: u32 = 44;
const CHILD_PROCESS_FLAGS: u32 = 45;
const IS_LESS_PRIVILEGED: u32 = 46;
const IS_SANDBOXED: u32 = 47;
const IS_APP_SILO: u32 = 48;

const PRIMARY: u32 = 1;
const IMPERSONATION: u32 = 2;
const ELEVATION_DEFAULT: u32 = 1;
const NO_WRITE_UP: u32 = 1;
const PRIVILEGE_CHECK_ALL: u32 = 1;
const PRIVILEGE_ENABLED: u32 = 2;
const TRUSTED: u32 = 7;
const COUNT_LIMIT: u32 = 1024;

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(super) struct Member {
    sid: u64,
    attributes: u32,
    padding: u32,
}

unsafe impl Plain for Member {}

pub(super) fn token(handle: Handle) -> Result<Arc<Object>, NtStatus> {
    let process = Process::current();
    match handle {
        Handle::CURRENT_THREAD_TOKEN | Handle::CURRENT_EFFECTIVE_TOKEN
            if let Some(token) = process.threads.current()?.impersonated() =>
        {
            Ok(token)
        }
        Handle::CURRENT_PROCESS_TOKEN | Handle::CURRENT_EFFECTIVE_TOKEN => Ok(process.token()),
        Handle::CURRENT_THREAD_TOKEN => Err(NtStatus::NO_TOKEN),
        handle => process.handles.get(handle),
    }
}

fn attributed(to: User<u8>, has_count: bool, entries: &[(Sid, u32)]) -> Fields {
    let header = if has_count { 8 } else { 0 };
    let mut fields = Fields::default();
    if has_count {
        fields = fields.half(entries.len() as u32).half(0);
    }
    let mut at = to.address() + header + entries.len() as u64 * size_of::<Member>() as u64;
    let mut tail = Vec::new();
    for (sid, attributes) in entries {
        let bytes = sid.to_bytes();
        fields = fields.word(at).half(*attributes).half(0);
        at += bytes.len() as u64;
        tail.extend(bytes);
    }
    fields.bytes(&tail)
}

fn pointed(to: User<u8>, bytes: &[u8]) -> Fields {
    Fields::default().word(to.address() + 8).bytes(bytes)
}

fn privileges_of(fields: Fields, identity: &Identity) -> Fields {
    identity
        .privileges
        .iter()
        .fold(fields, |fields, &(number, state)| {
            fields.half(number).half(0).half(state)
        })
}

fn groups_and_privileges(to: User<u8>, token: &Token, identity: &Identity) -> Fields {
    const HEADER_LEN: u64 = 0x38;
    const PRIVILEGE_LEN: usize = 12;
    let mut lists = Vec::new();
    let mut header = Fields::default();
    let mut everyone = vec![(identity.user.clone(), 0)];
    everyone.extend(identity.groups.iter().cloned());
    for list in [&everyone, &identity.restricted] {
        lists.resize(lists.len().next_multiple_of(8), 0);
        let at = User::new(to.address() + HEADER_LEN + lists.len() as u64);
        let bytes = attributed(at, false, list).into_bytes();
        let address = if list.is_empty() { 0 } else { at.address() };
        header = header
            .half(list.len() as u32)
            .half(bytes.len() as u32)
            .word(address);
        lists.extend(bytes);
    }
    lists.resize(lists.len().next_multiple_of(8), 0);
    header
        .half(identity.privileges.len() as u32)
        .half((identity.privileges.len() * PRIVILEGE_LEN) as u32)
        .word(to.address() + HEADER_LEN + lists.len() as u64)
        .word(token.logon())
        .bytes(&lists)
        .bytes(&privileges_of(Fields::default(), identity).into_bytes())
}

pub(super) fn query(
    handle: Handle,
    class: u32,
    to: User<u8>,
    len: u32,
    returned: User<u32>,
) -> Reply {
    room::touch(to, len.into(), 4)?;
    returned.write(returned.read()?)?;
    let object = token(handle)?;
    let token = object.expect::<Token>()?;
    let identity = token.identity();
    let flag = |value: bool| Fields::default().half(value.into());
    let with = |wanted: u32| {
        identity
            .groups
            .iter()
            .filter(|(_, attributes)| attributes & wanted == wanted)
            .cloned()
            .collect::<Vec<_>>()
    };
    let fields = match class {
        USER => attributed(to, false, &[(identity.user.clone(), 0)]),
        GROUPS => attributed(to, true, &identity.groups),
        PRIVILEGES => {
            let count = Fields::default().half(identity.privileges.len() as u32);
            privileges_of(count, &identity)
        }
        OWNER => pointed(to, &identity.owner.to_bytes()),
        PRIMARY_GROUP => pointed(to, &identity.primary_group.to_bytes()),
        DEFAULT_DACL => pointed(to, &identity.default_access),
        SOURCE => Fields::default().bytes(b"User32 \0").word(token.logon()),
        TYPE => Fields::default().half(match token.kind {
            TokenKind::Primary => PRIMARY,
            TokenKind::Impersonation(_) => IMPERSONATION,
        }),
        IMPERSONATION_LEVEL => match token.kind {
            TokenKind::Primary => return Err(NtStatus::INVALID_PARAMETER),
            TokenKind::Impersonation(level) => Fields::default().half(level),
        },
        STATISTICS => {
            let (kind, level) = match token.kind {
                TokenKind::Primary => (PRIMARY, 0),
                TokenKind::Impersonation(level) => (IMPERSONATION, level),
            };
            Fields::default()
                .word(token.id)
                .word(token.logon())
                .word(i64::MAX as u64)
                .half(kind)
                .half(level)
                .half(0)
                .half(0)
                .half(identity.groups.len() as u32)
                .half(identity.privileges.len() as u32)
                .word(token.modified())
        }
        SESSION => Fields::default().half(token.session()),
        GROUPS_AND_PRIVILEGES => groups_and_privileges(to, token, &identity),
        ORIGIN => Fields::default().word(0),
        ELEVATION_TYPE => Fields::default().half(ELEVATION_DEFAULT),
        LINKED_TOKEN => return Err(NtStatus::NO_SUCH_LOGON_SESSION),
        ELEVATION => flag(identity.is_elevated()),
        HAS_RESTRICTIONS | IS_RESTRICTED => flag(!identity.restricted.is_empty()),
        IS_LESS_PRIVILEGED => flag(identity.is_less_privileged()),
        IS_APP_CONTAINER => flag(identity.container.is_some()),
        APP_CONTAINER_NUMBER => {
            let number = identity.container.as_ref().map(Container::number);
            Fields::default().half(number.unwrap_or_default())
        }
        IS_INERT
        | IS_SANDBOXED
        | VIRTUALIZATION_ALLOWED
        | VIRTUALIZATION_ENABLED
        | UI_ACCESS
        | PRIVATE_NAME_SPACE
        | CHILD_PROCESS_FLAGS
        | IS_APP_SILO => flag(false),
        INTEGRITY_LEVEL => attributed(to, false, &with(group::INTEGRITY)),
        MANDATORY_POLICY => Fields::default().half(NO_WRITE_UP),
        LOGON_SID => attributed(to, true, &with(group::LOGON)),
        RESTRICTED_SIDS => attributed(to, true, &identity.restricted),
        CAPABILITIES => {
            let container = identity.container.as_ref();
            let capabilities = container.map(|container| container.capabilities.as_slice());
            attributed(to, true, capabilities.unwrap_or_default())
        }
        DEVICE_GROUPS => attributed(to, true, &[]),
        APP_CONTAINER_SID if let Some(container) = &identity.container => {
            pointed(to, &container.package.to_bytes())
        }
        TRUST_LEVEL if identity.trust != Trust::default() => {
            pointed(to, &Sid::of_trust(identity.trust).to_bytes())
        }
        APP_CONTAINER_SID | TRUST_LEVEL => Fields::default().word(0),
        OBJECT_ISOLATION => Fields::default().word(0).word(0),
        SECURITY_ATTRIBUTES => Fields::default().bytes(&identity.claims.to_bytes(to.address())?),
        USER_CLAIMS | DEVICE_CLAIMS | SINGLETON_ATTRIBUTES => {
            Fields::default().short(1).short(0).half(0).word(0)
        }
        class => {
            tracing::warn!(class, "unknown token information");
            return Err(NtStatus::INVALID_INFO_CLASS);
        }
    };
    match fields.reply(to, len, returned) {
        Err(NtStatus::INFO_LENGTH_MISMATCH) => Err(NtStatus::BUFFER_TOO_SMALL),
        reply => reply,
    }
}

pub(super) fn set(handle: Handle, class: u32, from: User<u8>, _len: u32) -> Reply {
    let object = token(handle)?;
    let token = object.expect::<Token>()?;
    match class {
        OWNER => {
            let owner = read_sid(from.cast().read()?)?;
            token.change(|identity| identity.owner = owner);
        }
        PRIMARY_GROUP => {
            let group = read_sid(from.cast().read()?)?;
            token.change(|identity| identity.primary_group = group);
        }
        DEFAULT_DACL => {
            let access = read_access_list(from.cast().read()?)?;
            token.change(|identity| identity.default_access = access);
        }
        SESSION => token.set_session(from.cast().read()?),
        INTEGRITY_LEVEL => {
            let member = from.cast::<Member>().read()?;
            let level = read_sid(member.sid)?;
            token.change(|identity| {
                let is_level = |attributes: u32| attributes & group::INTEGRITY != 0;
                for (sid, attributes) in &mut identity.groups {
                    if is_level(*attributes) {
                        *sid = level.clone();
                    }
                }
            });
        }
        SECURITY_ATTRIBUTES => {
            let caller = Process::current().acting_token();
            caller.expect::<Token>()?.uses_privilege(TRUSTED)?;
            let claims = token.identity().claims.changed(from)?;
            token.change(|identity| identity.claims = claims);
        }
        class => tracing::debug!(class, "token setting has no effect"),
    }
    DONE
}

pub(super) fn read_sid(at: u64) -> Result<Sid, NtStatus> {
    let at = User::<u8>::new(at);
    let header = at.cast::<[u8; 2]>().read()?;
    Sid::from_bytes(&at.read_all(Sid::len_of(header))?)
}

fn read_access_list(at: u64) -> Result<Vec<u8>, NtStatus> {
    let Some(at) = User::<u8>::new(at).given() else {
        return Ok(default_access());
    };
    let [_, len] = at.cast::<[u16; 2]>().read()?;
    at.read_all(len.into())
}

fn read_groups(at: User<u32>) -> Result<Vec<(Sid, u32)>, NtStatus> {
    let Some(at) = at.given() else {
        return Ok(Vec::new());
    };
    let count = at.read()?;
    if count > COUNT_LIMIT {
        return Err(NtStatus::INVALID_PARAMETER);
    }
    at.at(2)
        .cast::<Member>()
        .read_all(count as usize)?
        .into_iter()
        .map(|member| Ok((read_sid(member.sid)?, member.attributes)))
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn create_contained(
    handle: User<Handle>,
    existing: Handle,
    access: u32,
    attributes: User<ObjectAttributes>,
    package: u64,
    capability_count: u32,
    capabilities: User<Member>,
    held_count: u32,
    held: User<Handle>,
) -> Reply {
    if capability_count > COUNT_LIMIT || held_count > COUNT_LIMIT {
        return Err(NtStatus::INVALID_PARAMETER);
    }
    let object = token(existing)?;
    let capabilities = capabilities.read_all(capability_count as usize)?;
    let capabilities = capabilities
        .into_iter()
        .map(|member| Ok((read_sid(member.sid)?, member.attributes)));
    let handles = &Process::current().handles;
    let held = held.read_all(held_count as usize)?;
    let container = Container {
        package: read_sid(package)?,
        capabilities: capabilities.collect::<Result<_, NtStatus>>()?,
        _held: held
            .into_iter()
            .map(|handle| handles.get(handle))
            .collect::<Result<_, _>>()?,
    };
    let is_inherited = Name::read(attributes)?.is_inherited();
    let made = object.expect::<Token>()?.contained(container)?;
    hand_out(made, access, is_inherited, handle)
}

fn read_privileges(at: User<u32>) -> Result<Vec<(u32, u32)>, NtStatus> {
    let Some(at) = at.given() else {
        return Ok(Vec::new());
    };
    let count = at.read()?;
    if count > COUNT_LIMIT {
        return Err(NtStatus::INVALID_PARAMETER);
    }
    let entries = at.at(1).cast::<[u32; 3]>().read_all(count as usize)?;
    Ok(entries
        .into_iter()
        .map(|[number, _, state]| (number, state))
        .collect())
}

fn hand_out(token: Token, access: u32, is_inherited: bool, handle: User<Handle>) -> Reply {
    let token = Arc::new(Object::Token(token));
    handle.write(
        Process::current()
            .handles
            .insert(token, access, is_inherited),
    )?;
    DONE
}

#[allow(clippy::too_many_arguments)]
pub(super) fn create(
    handle: User<Handle>,
    access: u32,
    attributes: User<ObjectAttributes>,
    kind: u32,
    logon: User<u64>,
    _expires: u64,
    user: User<Member>,
    groups: User<u32>,
    privileges: User<u32>,
    owner: User<u64>,
    primary_group: User<u64>,
    default_dacl: User<u64>,
    _source: u64,
) -> Reply {
    let user = read_sid(user.read()?.sid)?;
    let owner = match owner.given() {
        Some(owner) => read_sid(owner.read()?)?,
        None => user.clone(),
    };
    let identity = Identity {
        groups: read_groups(groups)?,
        restricted: Vec::new(),
        is_restricted_in_writing: false,
        primary_group: read_sid(primary_group.read()?)?,
        owner,
        user,
        privileges: read_privileges(privileges)?,
        default_access: match default_dacl.given() {
            Some(list) => read_access_list(list.read()?)?,
            None => default_access(),
        },
        container: None,
        claims: Claims::default(),
        trust: Trust::default(),
    };
    let (kind, is_inherited) = kind_from(kind, attributes)?;
    let token = Token::described(identity, logon.read()?, kind);
    hand_out(token, access, is_inherited, handle)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn create_extended(
    handle: User<Handle>,
    access: u32,
    attributes: User<ObjectAttributes>,
    kind: u32,
    logon: User<u64>,
    expires: u64,
    user: User<Member>,
    groups: User<u32>,
    privileges: User<u32>,
    _user_attributes: u64,
    _device_attributes: u64,
    _device_groups: u64,
    _policy: u64,
    owner: User<u64>,
    primary_group: User<u64>,
    default_dacl: User<u64>,
    source: u64,
) -> Reply {
    create(
        handle,
        access,
        attributes,
        kind,
        logon,
        expires,
        user,
        groups,
        privileges,
        owner,
        primary_group,
        default_dacl,
        source,
    )
}

fn kind_from(kind: u32, attributes: User<ObjectAttributes>) -> Result<(TokenKind, bool), NtStatus> {
    const LEVEL_AT: usize = 4;
    let is_inherited = Name::read(attributes)?.is_inherited();
    if kind == PRIMARY {
        return Ok((TokenKind::Primary, is_inherited));
    }
    let quality = match attributes.given() {
        Some(attributes) => attributes.read()?.security_quality_of_service,
        None => 0,
    };
    let level = match User::<u8>::new(quality).given() {
        Some(quality) => quality.byte_offset(LEVEL_AT).cast().read()?,
        None => IMPERSONATES,
    };
    Ok((TokenKind::Impersonation(level), is_inherited))
}

pub(super) fn open_process(process: Handle, access: u32, handle: User<Handle>) -> Reply {
    let token = super::object::process_of(process)?.token();
    handle.write(Process::current().handles.insert(token, access, false))?;
    DONE
}

pub(super) fn open_process_extended(
    process: Handle,
    access: u32,
    _attributes: u32,
    handle: User<Handle>,
) -> Reply {
    open_process(process, access, handle)
}

pub(super) fn open_thread(
    thread: Handle,
    access: u32,
    _as_self: Flag,
    handle: User<Handle>,
) -> Reply {
    let token = super::thread::thread_of(thread)?
        .impersonated()
        .ok_or(NtStatus::NO_TOKEN)?;
    handle.write(Process::current().handles.insert(token, access, false))?;
    DONE
}

pub(super) fn open_thread_extended(
    thread: Handle,
    access: u32,
    as_self: Flag,
    _attributes: u32,
    handle: User<Handle>,
) -> Reply {
    open_thread(thread, access, as_self, handle)
}

pub(super) fn duplicate(
    handle: Handle,
    access: u32,
    attributes: User<ObjectAttributes>,
    _is_effective_only: Flag,
    kind: u32,
    copy: User<Handle>,
) -> Reply {
    let object = token(handle)?;
    let (kind, is_inherited) = kind_from(kind, attributes)?;
    let made = object.expect::<Token>()?.duplicate(kind);
    hand_out(made, access, is_inherited, copy)
}

pub(super) fn filter(
    handle: Handle,
    flags: u32,
    disabled: User<u32>,
    dropped: User<u32>,
    restricted: User<u32>,
    made: User<Handle>,
) -> Reply {
    const DISABLES_MOST_PRIVILEGES: u32 = 1;
    const RESTRICTS_WRITING: u32 = 8;
    const TRAVERSES: u32 = 23;
    let object = token(handle)?;
    let (access, _) = Process::current().handles.grant(handle).unwrap_or_default();
    let disabled = read_groups(disabled)?
        .into_iter()
        .map(|(sid, _)| sid)
        .collect::<Vec<_>>();
    let dropped = read_privileges(dropped)?;
    let drops_most = flags & DISABLES_MOST_PRIVILEGES != 0;
    let is_dropped = |number: u32| {
        (drops_most && number != TRAVERSES) || dropped.iter().any(|(known, _)| *known == number)
    };
    let restricted = read_groups(restricted)?
        .into_iter()
        .map(|(sid, _)| (sid, group::MEMBER))
        .collect();
    let filtered = object.expect::<Token>()?.filtered(
        &disabled,
        is_dropped,
        restricted,
        flags & RESTRICTS_WRITING != 0,
    );
    hand_out(filtered, access, false, made)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn filter_extended(
    handle: Handle,
    flags: u32,
    disabled: User<u32>,
    dropped: User<u32>,
    restricted: User<u32>,
    _user_claims_count: u32,
    _user_claims: u64,
    _device_claims_count: u32,
    _device_claims: u64,
    _device_groups: u64,
    _user_attributes: u64,
    _device_attributes: u64,
    _restricted_device_groups: u64,
    made: User<Handle>,
) -> Reply {
    filter(handle, flags, disabled, dropped, restricted, made)
}

pub(super) fn compare(first: Handle, second: Handle, are_equal: User<u8>) -> Reply {
    let (first, second) = (token(first)?, token(second)?);
    let (first, second) = (
        first.expect::<Token>()?.identity(),
        second.expect::<Token>()?.identity(),
    );
    let same = first.is_equivalent(&second);
    if !same {
        tracing::debug!(?first, ?second, "tokens differ");
    }
    are_equal.write(same.into())?;
    DONE
}

pub(super) fn adjust_privileges(
    handle: Handle,
    Flag(disables_all): Flag,
    wanted: User<u32>,
    previous_len: u32,
    previous: User<u8>,
    returned: User<u32>,
) -> Reply {
    const NOT_ALL_ASSIGNED: NtStatus = NtStatus(0x0000_0106);
    const REMOVED: u32 = 4;
    let object = token(handle)?;
    let token = object.expect::<Token>()?;
    let wanted = read_privileges(wanted)?;
    let held = token.identity().privileges;
    let change_of = |number: u32| {
        if disables_all {
            Some(0)
        } else {
            wanted
                .iter()
                .find(|(known, _)| *known == number)
                .map(|(_, state)| *state)
        }
    };
    let changed = held
        .iter()
        .filter(|&&(number, state)| {
            change_of(number)
                .is_some_and(|wanted| (wanted ^ state) & (PRIVILEGE_ENABLED | REMOVED) != 0)
        })
        .copied()
        .collect::<Vec<_>>();
    if let Some(previous) = previous.given() {
        let list = changed.iter().fold(
            Fields::default().half(changed.len() as u32),
            |fields, &(number, state)| fields.half(number).half(0).half(state),
        );
        match list.reply(previous, previous_len, returned) {
            Err(NtStatus::INFO_LENGTH_MISMATCH) => return Err(NtStatus::BUFFER_TOO_SMALL),
            reply => reply?,
        };
    }
    if !changed.is_empty() {
        token.change(|identity| {
            for (number, state) in &mut identity.privileges {
                if let Some(wanted) = change_of(*number) {
                    *state = *state & !PRIVILEGE_ENABLED | wanted & (PRIVILEGE_ENABLED | REMOVED);
                }
            }
            identity
                .privileges
                .retain(|(_, state)| state & REMOVED == 0);
        });
    }
    let has_all = wanted
        .iter()
        .all(|(number, _)| held.iter().any(|(known, _)| known == number));
    Ok(if has_all || disables_all {
        NtStatus::SUCCESS
    } else {
        NOT_ALL_ASSIGNED
    })
}

pub(super) fn adjust_groups(
    handle: Handle,
    Flag(resets): Flag,
    wanted: User<u32>,
    _previous_len: u32,
    _previous: u64,
    returned: User<u32>,
) -> Reply {
    let object = token(handle)?;
    let token = object.expect::<Token>()?;
    let wanted = read_groups(wanted)?;
    token.change(|identity| {
        for (sid, attributes) in &mut identity.groups {
            let state = if resets {
                Some(*attributes & group::ENABLED_BY_DEFAULT != 0)
            } else {
                wanted
                    .iter()
                    .find(|(known, _)| known == sid)
                    .map(|(_, state)| state & group::ENABLED != 0)
            };
            match state {
                Some(true) => *attributes |= group::ENABLED,
                Some(false) if *attributes & group::MANDATORY == 0 => {
                    *attributes &= !group::ENABLED;
                }
                _ => {}
            }
        }
    });
    if let Some(returned) = returned.given() {
        returned.write(0)?;
    }
    DONE
}

pub(super) fn impersonate_anonymous(thread: Handle) -> Reply {
    let token = Token::anonymous();
    super::thread::thread_of(thread)?.impersonate(Some(Arc::new(Object::Token(token))));
    DONE
}

pub(super) fn query_attributes(
    handle: Handle,
    names: User<UnicodeString>,
    count: u32,
    to: User<u8>,
    len: u32,
    returned: User<u32>,
) -> Reply {
    if count > COUNT_LIMIT {
        return Err(NtStatus::INVALID_PARAMETER);
    }
    let mut claims = token(handle)?.expect::<Token>()?.identity().claims;
    if count != 0 {
        let names = (0..count as usize).map(|index| read_text(names.at(index)));
        claims = claims.named(&names.collect::<Result<Vec<_>, _>>()?);
        if claims.is_empty() {
            returned.write(0)?;
            return Err(NtStatus::NOT_FOUND);
        }
    }
    let list = claims.to_bytes(to.address())?;
    returned.write(list.len() as u32)?;
    if (len as usize) < list.len() {
        return Err(NtStatus::BUFFER_TOO_SMALL);
    }
    to.write_all(&list)?;
    DONE
}

pub(super) fn check_privileges(handle: Handle, set: User<u32>, result: User<u8>) -> Reply {
    let object = token(handle)?;
    let token = object.expect::<Token>()?;
    let [count, control] = set.cast::<[u32; 2]>().read()?;
    let mut held = 0;
    for index in 0..count as usize {
        let [low, high, _] = set.at(2).cast::<[u32; 3]>().at(index).read()?;
        if token
            .has_privilege(u64::from(high) << 32 | u64::from(low))
            .is_ok()
        {
            held += 1;
        }
    }
    let is_held = if control & PRIVILEGE_CHECK_ALL != 0 {
        held == count
    } else {
        held > 0
    };
    result.write(is_held.into())?;
    DONE
}
