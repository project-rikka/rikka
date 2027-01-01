use core::mem::{offset_of, size_of};
use core::{ptr, slice};

use rikka_nt_executive::{Mistake, write_descriptor, write_sid};

use crate::status::{BUFFER_TOO_SMALL, INSUFFICIENT_RESOURCES, SUCCESS};
use crate::text::letters_until_end;

const UNKNOWN_REVISION: u32 = 0xc000_0058;
const ALLOTTED_SPACE_EXCEEDED: u32 = 0xc000_0099;
const BAD_DESCRIPTOR_FORMAT: u32 = 0xc000_00e7;
const REVISION: u8 = 1;

mod control {
    pub(super) const OWNER_BY_DEFAULT: u16 = 1;
    pub(super) const GROUP_BY_DEFAULT: u16 = 2;
    pub(super) const HAS_ACCESS_LIST: u16 = 4;
    pub(super) const ACCESS_LIST_BY_DEFAULT: u16 = 8;
    pub(super) const HAS_AUDIT_LIST: u16 = 0x10;
    pub(super) const AUDIT_LIST_BY_DEFAULT: u16 = 0x20;
    pub(super) const IS_PROTECTED: u16 = 0x1000;
    pub(super) const IS_RELATIVE: u16 = 0x8000;
}

const OWNER: usize = 0;
const GROUP: usize = 1;
const AUDIT_LIST: usize = 2;
const ACCESS_LIST: usize = 3;
const PARTS: usize = 4;

#[repr(C)]
pub(crate) struct Descriptor {
    revision: u8,
    reserved: u8,
    control: u16,
    parts: [*mut u8; PARTS],
}

unsafe impl Sync for Descriptor {}

#[repr(C)]
struct Relative {
    revision: u8,
    reserved: u8,
    control: u16,
    parts: [u32; PARTS],
}

#[repr(C)]
pub(super) struct AccessList {
    revision: u8,
    reserved: u8,
    len: u16,
    count: u16,
    more: u16,
}

unsafe fn part(descriptor: *const Descriptor, index: usize) -> *mut u8 {
    unsafe {
        if (*descriptor).control & control::IS_RELATIVE == 0 {
            return (*descriptor).parts[index];
        }
        match (*descriptor.cast::<Relative>()).parts[index] {
            0 => ptr::null_mut(),
            at => descriptor.cast::<u8>().add(at as usize).cast_mut(),
        }
    }
}

pub(super) unsafe extern "win64" fn sid_len(sid: *const u8) -> u32 {
    const HEADER_LEN: u32 = 8;
    HEADER_LEN + u32::from(unsafe { sid.add(1).read() }) * 4
}

unsafe fn len_of_part(part: *const u8, index: usize) -> u32 {
    if part.is_null() {
        return 0;
    }
    let len = unsafe {
        match index {
            OWNER | GROUP => sid_len(part),
            _ => (*part.cast::<AccessList>()).len.into(),
        }
    };
    len.next_multiple_of(4)
}

pub(super) unsafe extern "win64" fn begin(descriptor: *mut Descriptor, revision: u32) -> u32 {
    if revision != REVISION.into() {
        return UNKNOWN_REVISION;
    }
    unsafe {
        descriptor.write(Descriptor {
            revision: REVISION,
            reserved: 0,
            control: 0,
            parts: [ptr::null_mut(); PARTS],
        });
    }
    SUCCESS
}

pub(super) unsafe extern "win64" fn set_access_list(
    descriptor: *mut Descriptor,
    is_present: u8,
    list: *mut u8,
    is_default: u8,
) -> u32 {
    unsafe {
        let flags = &mut (*descriptor).control;
        *flags &= !(control::HAS_ACCESS_LIST | control::ACCESS_LIST_BY_DEFAULT);
        if is_present != 0 {
            *flags |= control::HAS_ACCESS_LIST;
            if is_default != 0 {
                *flags |= control::ACCESS_LIST_BY_DEFAULT;
            }
            (*descriptor).parts[ACCESS_LIST] = list;
        }
    }
    SUCCESS
}

unsafe fn tell_sid(
    descriptor: *const Descriptor,
    index: usize,
    flag: u16,
    to: *mut *mut u8,
    is_default: *mut u8,
) -> u32 {
    unsafe {
        to.write(part(descriptor, index));
        is_default.write(((*descriptor).control & flag != 0).into());
    }
    SUCCESS
}

pub(super) unsafe extern "win64" fn owner(
    descriptor: *const Descriptor,
    to: *mut *mut u8,
    is_default: *mut u8,
) -> u32 {
    unsafe { tell_sid(descriptor, OWNER, control::OWNER_BY_DEFAULT, to, is_default) }
}

pub(super) unsafe extern "win64" fn group(
    descriptor: *const Descriptor,
    to: *mut *mut u8,
    is_default: *mut u8,
) -> u32 {
    unsafe { tell_sid(descriptor, GROUP, control::GROUP_BY_DEFAULT, to, is_default) }
}

unsafe fn tell_list(
    descriptor: *const Descriptor,
    index: usize,
    [has, by_default]: [u16; 2],
    is_present: *mut u8,
    to: *mut *mut u8,
    is_default: *mut u8,
) -> u32 {
    unsafe {
        let flags = (*descriptor).control;
        is_present.write((flags & has != 0).into());
        if flags & has != 0 {
            to.write(part(descriptor, index));
            is_default.write((flags & by_default != 0).into());
        }
    }
    SUCCESS
}

pub(super) unsafe extern "win64" fn access_list(
    descriptor: *const Descriptor,
    is_present: *mut u8,
    to: *mut *mut u8,
    is_default: *mut u8,
) -> u32 {
    let flags = [control::HAS_ACCESS_LIST, control::ACCESS_LIST_BY_DEFAULT];
    unsafe { tell_list(descriptor, ACCESS_LIST, flags, is_present, to, is_default) }
}

pub(super) unsafe extern "win64" fn audit_list(
    descriptor: *const Descriptor,
    is_present: *mut u8,
    to: *mut *mut u8,
    is_default: *mut u8,
) -> u32 {
    let flags = [control::HAS_AUDIT_LIST, control::AUDIT_LIST_BY_DEFAULT];
    unsafe { tell_list(descriptor, AUDIT_LIST, flags, is_present, to, is_default) }
}

pub(super) unsafe extern "win64" fn len(descriptor: *const Descriptor) -> u32 {
    unsafe {
        let is_relative = (*descriptor).control & control::IS_RELATIVE != 0;
        let header = if is_relative {
            size_of::<Relative>()
        } else {
            size_of::<Descriptor>()
        };
        let parts = (0..PARTS).map(|index| len_of_part(part(descriptor, index), index));
        header as u32 + parts.sum::<u32>()
    }
}

pub(super) unsafe extern "win64" fn make_relative(
    from: *const Descriptor,
    to: *mut u8,
    room: *mut u32,
) -> u32 {
    unsafe {
        if (*from).control & control::IS_RELATIVE != 0 {
            return BAD_DESCRIPTOR_FORMAT;
        }
        let parts = (0..PARTS).map(|index| len_of_part(part(from, index), index));
        let needed = size_of::<Relative>() as u32 + parts.sum::<u32>();
        if to.is_null() || room.read() < needed {
            room.write(needed);
            return BUFFER_TOO_SMALL;
        }
        let mut made = Relative {
            revision: REVISION,
            reserved: 0,
            control: (*from).control | control::IS_RELATIVE,
            parts: [0; PARTS],
        };
        let mut at = size_of::<Relative>() as u32;
        for (index, place) in made.parts.iter_mut().enumerate() {
            let own = part(from, index);
            let len = len_of_part(own, index);
            if len != 0 {
                ptr::copy_nonoverlapping(own, to.add(at as usize), len as usize);
                *place = at;
                at += len;
            }
        }
        to.cast::<Relative>().write(made);
        room.write(needed);
    }
    SUCCESS
}

pub(super) unsafe extern "win64" fn begin_list(
    list: *mut AccessList,
    len: u32,
    revision: u32,
) -> u32 {
    if (len as usize) < size_of::<AccessList>() {
        return BUFFER_TOO_SMALL;
    }
    unsafe {
        list.write(AccessList {
            revision: revision as u8,
            reserved: 0,
            len: len as u16 & !3,
            count: 0,
            more: 0,
        });
    }
    SUCCESS
}

pub(super) unsafe extern "win64" fn allow(
    list: *mut AccessList,
    _revision: u32,
    access: u32,
    sid: *const u8,
) -> u32 {
    const HEADER_LEN: usize = 8;
    const LEN_AT: usize = 2;
    unsafe {
        let start = list.cast::<u8>();
        let mut at = size_of::<AccessList>();
        for _ in 0..(*list).count {
            at += usize::from(start.add(at + LEN_AT).cast::<u16>().read());
        }
        let sid_len = sid_len(sid) as usize;
        let len = HEADER_LEN + sid_len;
        if at + len > usize::from((*list).len) {
            return ALLOTTED_SPACE_EXCEEDED;
        }
        let entry = start.add(at);
        entry.cast::<[u16; 2]>().write([0, len as u16]);
        entry.add(4).cast::<u32>().write(access);
        ptr::copy_nonoverlapping(sid, entry.add(HEADER_LEN), sid_len);
        (*list).count += 1;
    }
    SUCCESS
}

#[repr(C)]
struct Allowed<const PARTS: usize> {
    kind: u16,
    len: u16,
    access: u32,
    sid: Sid<PARTS>,
}

impl<const PARTS: usize> Allowed<PARTS> {
    const fn new(access: u32, sid: Sid<PARTS>) -> Self {
        Self {
            kind: 0,
            len: size_of::<Self>() as u16,
            access,
            sid,
        }
    }
}

#[repr(C, align(8))]
pub(super) struct DefaultDescriptor {
    head: Relative,
    owner: Sid<2>,
    group: Sid<1>,
    list: AccessList,
    system: Allowed<1>,
    world: Allowed<1>,
    administrators: Allowed<2>,
    restricted: Allowed<1>,
}

const ACCESS_LIST_REVISION: u8 = 2;
const ALL: u32 = 0x001f_01ff;
const READ_WRITE_EXECUTE: u32 = 0x0012_01bf;
const READ_EXECUTE: u32 = 0x0012_00a9;

pub(super) static BY_DEFAULT: DefaultDescriptor = {
    let list = offset_of!(DefaultDescriptor, list);
    DefaultDescriptor {
        head: Relative {
            revision: REVISION,
            reserved: 0,
            control: control::IS_RELATIVE | control::HAS_ACCESS_LIST | control::IS_PROTECTED,
            parts: [
                offset_of!(DefaultDescriptor, owner) as u32,
                offset_of!(DefaultDescriptor, group) as u32,
                0,
                list as u32,
            ],
        },
        owner: sid(NT, [BUILT_IN, 544]),
        group: sid(NT, [18]),
        list: AccessList {
            revision: ACCESS_LIST_REVISION,
            reserved: 0,
            len: (size_of::<DefaultDescriptor>() - list) as u16,
            count: 4,
            more: 0,
        },
        system: Allowed::new(ALL, sid(NT, [18])),
        world: Allowed::new(READ_WRITE_EXECUTE, sid(WORLD, [0])),
        administrators: Allowed::new(ALL, sid(NT, [BUILT_IN, 544])),
        restricted: Allowed::new(READ_EXECUTE, sid(NT, [12])),
    }
};

#[repr(C, align(4))]
struct Sid<const PARTS: usize> {
    revision: u8,
    count: u8,
    authority: [u8; 6],
    parts: [u32; PARTS],
}

const fn sid<const PARTS: usize>(authority: u8, parts: [u32; PARTS]) -> Sid<PARTS> {
    Sid {
        revision: REVISION,
        count: PARTS as u8,
        authority: [0, 0, 0, 0, 0, authority],
        parts,
    }
}

const WORLD: u8 = 1;
const CREATOR: u8 = 3;
const NT: u8 = 5;
const PACKAGES: u8 = 15;
const MANDATORY: u8 = 16;
const PROCESS_TRUST: u8 = 19;
const BUILT_IN: u32 = 32;

static NULL_SID: Sid<1> = sid(0, [0]);
static WORLD_SID: Sid<1> = sid(WORLD, [0]);
static LOCAL_SID: Sid<1> = sid(2, [0]);
static CREATOR_OWNER: Sid<1> = sid(CREATOR, [0]);
static CREATOR_GROUP: Sid<1> = sid(CREATOR, [1]);
static NT_AUTHORITY: Sid<0> = sid(NT, []);
static DIALUP: Sid<1> = sid(NT, [1]);
static NETWORK: Sid<1> = sid(NT, [2]);
static BATCH: Sid<1> = sid(NT, [3]);
static INTERACTIVE: Sid<1> = sid(NT, [4]);
static SYSTEM: Sid<1> = sid(NT, [18]);
static ADMINISTRATORS: Sid<2> = sid(NT, [BUILT_IN, 544]);
static USERS: Sid<2> = sid(NT, [BUILT_IN, 545]);
static GUESTS: Sid<2> = sid(NT, [BUILT_IN, 546]);
static POWER_USERS: Sid<2> = sid(NT, [BUILT_IN, 547]);
static ACCOUNT_OPERATORS: Sid<2> = sid(NT, [BUILT_IN, 548]);
static SYSTEM_OPERATORS: Sid<2> = sid(NT, [BUILT_IN, 549]);
static PRINT_OPERATORS: Sid<2> = sid(NT, [BUILT_IN, 550]);
static BACKUP_OPERATORS: Sid<2> = sid(NT, [BUILT_IN, 551]);
static AUTHENTICATED: Sid<1> = sid(NT, [11]);
static RESTRICTED: Sid<1> = sid(NT, [12]);
static ANONYMOUS: Sid<1> = sid(NT, [7]);
static LOCAL_SERVICE: Sid<1> = sid(NT, [19]);
static NETWORK_SERVICE: Sid<1> = sid(NT, [20]);
static UNTRUSTED: Sid<1> = sid(MANDATORY, [0]);
static LOW: Sid<1> = sid(MANDATORY, [0x1000]);
static MEDIUM: Sid<1> = sid(MANDATORY, [0x2000]);
static HIGH: Sid<1> = sid(MANDATORY, [0x3000]);
static SYSTEM_LEVEL: Sid<1> = sid(MANDATORY, [0x4000]);

static INTERNET_USER: Sid<1> = sid(NT, [17]);
static OWNER_RIGHTS: Sid<1> = sid(CREATOR, [4]);
static ALL_PACKAGES: Sid<2> = sid(PACKAGES, [2, 1]);
static USER_MODE_DRIVERS: Sid<6> = sid(NT, [84, 0, 0, 0, 0, 0]);
static TRUSTED_PROCESS: Sid<2> = sid(PROCESS_TRUST, [1024, 8192]);
static TRUSTED_INSTALLER: Sid<6> = sid(
    NT,
    [
        80,
        956_008_885,
        3_418_522_649,
        1_831_038_044,
        1_853_292_631,
        2_271_478_464,
    ],
);

const PRIVILEGES: usize = 23;
const SIDS: usize = 22;
const UNKNOWN_SIDS: usize = 5;

#[repr(C)]
pub(super) struct Exports {
    privileges: [u64; PRIVILEGES],
    sids: [*const u8; SIDS],
    privileges_of_domains: [u64; 3],
    services: [*const u8; 2],
    newer_privileges: [u64; 8],
    newer_sids: [*const u8; 11],
    delegation: u64,
    unknown_sids: [*const u8; UNKNOWN_SIDS],
}

unsafe impl Sync for Exports {}

macro_rules! addresses {
    ($($sid:ident),* $(,)?) => {
        [$((&raw const $sid).cast::<u8>()),*]
    };
}

pub(super) static EXPORTS: &Exports = &Exports {
    privileges: [
        2, 3, 4, 5, 6, 7, 8, 9, 10, 15, 14, 11, 12, 13, 16, 17, 18, 19, 20, 21, 22, 23, 24,
    ],
    sids: addresses![
        NULL_SID,
        WORLD_SID,
        LOCAL_SID,
        CREATOR_OWNER,
        CREATOR_GROUP,
        NT_AUTHORITY,
        DIALUP,
        NETWORK,
        BATCH,
        INTERACTIVE,
        SYSTEM,
        ADMINISTRATORS,
        USERS,
        GUESTS,
        POWER_USERS,
        ACCOUNT_OPERATORS,
        SYSTEM_OPERATORS,
        PRINT_OPERATORS,
        BACKUP_OPERATORS,
        AUTHENTICATED,
        RESTRICTED,
        ANONYMOUS,
    ],
    privileges_of_domains: [25, 26, 27],
    services: addresses![LOCAL_SERVICE, NETWORK_SERVICE],
    newer_privileges: [28, 29, 30, 31, 32, 33, 34, 35],
    newer_sids: addresses![
        INTERNET_USER,
        UNTRUSTED,
        LOW,
        MEDIUM,
        HIGH,
        SYSTEM_LEVEL,
        OWNER_RIGHTS,
        ALL_PACKAGES,
        USER_MODE_DRIVERS,
        TRUSTED_PROCESS,
        TRUSTED_INSTALLER,
    ],
    delegation: 36,
    unknown_sids: addresses![NULL_SID, NULL_SID, NULL_SID, NULL_SID, NULL_SID],
};

pub(super) unsafe extern "win64" fn capture(
    from: *const Descriptor,
    _mode: u8,
    _pool: u32,
    _always: u8,
    to: *mut *mut u8,
) -> u32 {
    const TAG: u32 = u32::from_le_bytes(*b"SeSd");
    unsafe {
        if from.is_null() {
            to.write(ptr::null_mut());
            return SUCCESS;
        }
        let is_relative = (*from).control & control::IS_RELATIVE != 0;
        let mut room = 0;
        let len = if is_relative {
            len(from)
        } else {
            make_relative(from, ptr::null_mut(), &raw mut room);
            room
        };
        let made = super::pool::allocate_tagged(0, len as usize, TAG);
        if made.is_null() {
            return INSUFFICIENT_RESOURCES;
        }
        to.write(made);
        if is_relative {
            ptr::copy_nonoverlapping(from.cast(), made, len as usize);
            return SUCCESS;
        }
        make_relative(from, made, &raw mut room)
    }
}

fn status_of(mistake: Mistake) -> u32 {
    const INVALID_PARAMETER: u32 = 0xc007_0057;
    const INVALID_ACL: u32 = 0xc007_0538;
    const INVALID_SID: u32 = 0xc007_0539;
    match mistake {
        Mistake::Part => INVALID_PARAMETER,
        Mistake::Identifier => INVALID_SID,
        Mistake::List => INVALID_ACL,
    }
}

unsafe fn write_told(
    text: *const u16,
    write: fn(&[u16], &mut [u8]) -> Result<usize, Mistake>,
) -> Result<(*mut u8, usize), u32> {
    const TAG: u32 = u32::from_le_bytes(*b"SeSd");
    unsafe {
        let text = letters_until_end(text);
        let len = write(text, &mut []).map_err(status_of)?;
        let made = super::pool::allocate_tagged(0, len, TAG);
        if made.is_null() {
            return Err(INSUFFICIENT_RESOURCES);
        }
        made.write_bytes(0, len);
        let len = write(text, slice::from_raw_parts_mut(made, len)).map_err(status_of)?;
        Ok((made, len))
    }
}

pub(super) unsafe extern "win64" fn descriptor_of_text(
    text: *const u16,
    revision: u32,
    to: *mut *mut u8,
    len: *mut u32,
) -> u32 {
    const UNKNOWN_TEXT_REVISION: u32 = 0xc007_0519;
    if revision != REVISION.into() {
        return UNKNOWN_TEXT_REVISION;
    }
    unsafe {
        match write_told(text, write_descriptor) {
            Ok((made, made_len)) => {
                to.write(made);
                if let Some(len) = len.as_mut() {
                    *len = made_len as u32;
                }
                SUCCESS
            }
            Err(status) => status,
        }
    }
}

pub(super) unsafe extern "win64" fn sid_of_text(text: *const u16, to: *mut *mut u8) -> u32 {
    unsafe {
        match write_told(text, write_sid) {
            Ok((made, _)) => {
                to.write(made);
                SUCCESS
            }
            Err(status) => status,
        }
    }
}

pub(super) unsafe extern "win64" fn assign(
    parent: *const Descriptor,
    wanted: *const Descriptor,
    to: *mut *mut u8,
    _is_directory: u8,
    _subject: *const u8,
    _mapping: *const u32,
    pool: u32,
) -> u32 {
    static OPEN: Descriptor = Descriptor {
        revision: REVISION,
        reserved: 0,
        control: 0,
        parts: [ptr::null_mut(); PARTS],
    };
    let given = [wanted, parent];
    let given = given.into_iter().find(|given| !given.is_null());
    unsafe { capture(given.unwrap_or(&raw const OPEN), 0, pool, 1, to) }
}

pub(super) unsafe extern "win64" fn change(
    _object: *const u8,
    which: *const u32,
    from: *const Descriptor,
    place: *mut *mut Descriptor,
    pool: u32,
    _mapping: *const u32,
) -> u32 {
    const WISHES: [u32; PARTS] = [1, 2, 8, 4];
    const LIST_CONTROLS: [(usize, u16); 2] = [
        (AUDIT_LIST, control::HAS_AUDIT_LIST),
        (ACCESS_LIST, control::HAS_ACCESS_LIST),
    ];
    const NO_SECURITY: u32 = 0xc000_00d7;
    unsafe {
        let (which, before) = (which.read(), place.read());
        if before.is_null() {
            return NO_SECURITY;
        }
        let source = |index: usize| {
            if which & WISHES[index] != 0 {
                from
            } else {
                before.cast_const()
            }
        };
        let mut joined = Descriptor {
            revision: REVISION,
            reserved: 0,
            control: 0,
            parts: core::array::from_fn(|index| part(source(index), index)),
        };
        for (index, flag) in LIST_CONTROLS {
            joined.control |= (*source(index)).control & flag;
        }
        let mut made = ptr::null_mut();
        let status = capture(&raw const joined, 0, pool, 1, &raw mut made);
        if status == SUCCESS {
            place.write(made.cast());
        }
        status
    }
}
