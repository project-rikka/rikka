use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::Path;

use libc::{c_long, c_uint, sock_filter, sock_fprog};
use rustix::process::{Resource, Rlimit, setrlimit};

const MOST_MEMORY: u64 = 3 << 30;

const ARCHITECTURE_AT: u32 = 4;
const CALL_AT: u32 = 0;
const X86_64: u32 = 0xC000_003E;
const X32_CALLS: u32 = 0x4000_0000;
const DENIED: c_uint = libc::SECCOMP_RET_ERRNO | libc::EPERM as c_uint;
const DENIED_CALLS: &[c_long] = &[
    libc::SYS_socket,
    libc::SYS_socketpair,
    libc::SYS_connect,
    libc::SYS_execve,
    libc::SYS_execveat,
    libc::SYS_ptrace,
    libc::SYS_process_vm_readv,
    libc::SYS_process_vm_writev,
    libc::SYS_pidfd_getfd,
    libc::SYS_io_uring_setup,
    libc::SYS_bpf,
    libc::SYS_perf_event_open,
    libc::SYS_userfaultfd,
    libc::SYS_keyctl,
    libc::SYS_add_key,
    libc::SYS_request_key,
    libc::SYS_unshare,
    libc::SYS_setns,
    libc::SYS_mount,
];

const LANDLOCK_VERSION: c_uint = 1;
const LANDLOCK_BENEATH_PATH: c_uint = 1;
const EXECUTE: u64 = 1 << 0;
const WRITE_FILE: u64 = 1 << 1;
const REMOVE_AND_MAKE: u64 = 0b1_1111_1111 << 4;
const MAKE_REGULAR: u64 = 1 << 8;
const TRUNCATE: u64 = 1 << 14;
const TRUNCATE_SINCE: c_long = 3;

#[repr(C)]
struct Ruleset {
    handled: u64,
}

#[repr(C, packed)]
struct Beneath {
    allowed: u64,
    folder: i32,
}

pub(crate) fn enter(output: &Path) -> io::Result<()> {
    let memory = Rlimit {
        current: Some(MOST_MEMORY),
        maximum: Some(MOST_MEMORY),
    };
    setrlimit(Resource::Data, memory)?;
    rustix::thread::set_no_new_privs(true)?;
    write_only_beside(output)?;
    deny_calls()
}

fn write_only_beside(output: &Path) -> io::Result<()> {
    let version = unsafe {
        libc::syscall(
            libc::SYS_landlock_create_ruleset,
            std::ptr::null::<Ruleset>(),
            0,
            LANDLOCK_VERSION,
        )
    };
    if version < 1 {
        return Ok(());
    }
    let truncate = match version >= TRUNCATE_SINCE {
        true => TRUNCATE,
        false => 0,
    };
    let ruleset = Ruleset {
        handled: EXECUTE | WRITE_FILE | REMOVE_AND_MAKE | truncate,
    };
    let made = checked(unsafe {
        libc::syscall(
            libc::SYS_landlock_create_ruleset,
            &raw const ruleset,
            size_of::<Ruleset>(),
            0,
        )
    })?;
    let rules = unsafe { OwnedFd::from_raw_fd(made as i32) };
    let folder = match output.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder,
        _ => Path::new("."),
    };
    let folder = File::open(folder)?;
    let beneath = Beneath {
        allowed: WRITE_FILE | MAKE_REGULAR | truncate,
        folder: folder.as_raw_fd(),
    };
    checked(unsafe {
        libc::syscall(
            libc::SYS_landlock_add_rule,
            rules.as_raw_fd(),
            LANDLOCK_BENEATH_PATH,
            &raw const beneath,
            0,
        )
    })?;
    checked(unsafe { libc::syscall(libc::SYS_landlock_restrict_self, rules.as_raw_fd(), 0) })
        .map(drop)
}

fn deny_calls() -> io::Result<()> {
    let mut filter = program();
    let program = sock_fprog {
        len: filter.len() as u16,
        filter: filter.as_mut_ptr(),
    };
    checked(c_long::from(unsafe {
        libc::prctl(
            libc::PR_SET_SECCOMP,
            libc::SECCOMP_MODE_FILTER,
            &raw const program,
        )
    }))
    .map(drop)
}

fn program() -> Vec<sock_filter> {
    let load = |at| step(libc::BPF_LD | libc::BPF_W | libc::BPF_ABS, at, 0, 0);
    let answer = |verdict| step(libc::BPF_RET | libc::BPF_K, verdict, 0, 0);
    let equal = |value, yes, no| step(libc::BPF_JMP | libc::BPF_JEQ | libc::BPF_K, value, yes, no);
    let denied_after = |checks: usize| checks as u8 + 1;

    let mut filter = vec![
        load(ARCHITECTURE_AT),
        equal(X86_64, 1, 0),
        answer(libc::SECCOMP_RET_KILL_PROCESS),
        load(CALL_AT),
        step(
            libc::BPF_JMP | libc::BPF_JGE | libc::BPF_K,
            X32_CALLS,
            denied_after(DENIED_CALLS.len()),
            0,
        ),
    ];
    for (index, call) in DENIED_CALLS.iter().enumerate() {
        let left = DENIED_CALLS.len() - index - 1;
        filter.push(equal(*call as u32, denied_after(left), 0));
    }
    filter.extend([answer(libc::SECCOMP_RET_ALLOW), answer(DENIED)]);
    filter
}

fn step(code: u32, k: u32, jt: u8, jf: u8) -> sock_filter {
    sock_filter {
        code: code as u16,
        jt,
        jf,
        k,
    }
}

fn checked(result: c_long) -> io::Result<c_long> {
    match result < 0 {
        true => Err(io::Error::last_os_error()),
        false => Ok(result),
    }
}
