use std::cell::RefCell;
use std::fs::{self, File};
use std::io;
use std::ops::Range;
use std::os::unix::fs::FileExt as _;
use std::ptr;

use anyhow::{Context as _, Result};

const PAGE: u64 = 0x1000;

/// Part of the address space of a process.
#[derive(Debug)]
pub(crate) struct Mapping {
    pub(crate) range: Range<u64>,
    pub(crate) file: String,
}

/// The memory of another process, parts of which can be borrowed: they then
/// lie in this process at the same address.
pub(crate) struct Target {
    memory: File,
    mappings: Vec<Mapping>,
    borrowed: RefCell<Vec<Range<u64>>>,
}

fn mapping(line: &str) -> Option<Mapping> {
    let mut words = line.split_ascii_whitespace();
    let (start, end) = words.next()?.split_once('-')?;
    let address = |text| u64::from_str_radix(text, 16).ok();
    Some(Mapping {
        range: address(start)?..address(end)?,
        file: words.nth(4).unwrap_or_default().to_owned(),
    })
}

impl Target {
    pub(crate) fn open(process: i32) -> Result<Self> {
        let folder = format!("/proc/{process}");
        let maps = fs::read_to_string(format!("{folder}/maps"))?;
        Ok(Self {
            memory: File::open(format!("{folder}/mem")).context("failed to open its memory")?,
            mappings: maps.lines().filter_map(mapping).collect(),
            borrowed: RefCell::default(),
        })
    }

    pub(crate) fn mappings(&self) -> &[Mapping] {
        &self.mappings
    }

    /// The mappings from that of an address downwards.
    pub(crate) fn mappings_below(&self, address: u64) -> impl Iterator<Item = &Mapping> {
        let after = self
            .mappings
            .partition_point(|mapping| mapping.range.start <= address);
        self.mappings[..after].iter().rev()
    }

    pub(crate) fn mapping(&self, address: u64) -> Option<&Mapping> {
        let found = self.mappings_below(address).next()?;
        found.range.contains(&address).then_some(found)
    }

    pub(crate) fn bytes<const N: usize>(&self, address: u64) -> Option<[u8; N]> {
        let mut bytes = [0; N];
        self.memory.read_exact_at(&mut bytes, address).ok()?;
        Some(bytes)
    }

    pub(crate) fn word(&self, address: u64) -> Option<u64> {
        self.bytes(address).map(u64::from_le_bytes)
    }

    pub(crate) fn narrow_word(&self, address: u64) -> Option<u64> {
        self.bytes(address)
            .map(|bytes| u32::from_le_bytes(bytes).into())
    }

    pub(crate) fn read(&self, range: Range<u64>) -> Vec<u8> {
        let mut bytes = vec![0; (range.end - range.start) as usize];
        for (page, at) in bytes
            .chunks_mut(PAGE as usize)
            .zip((range.start..).step_by(PAGE as usize))
        {
            let _ = self.memory.read_exact_at(page, at);
        }
        bytes
    }

    /// Whether the range lies in this process now. Pages nobody can read are
    /// zero.
    pub(crate) fn borrow(&self, range: Range<u64>) -> bool {
        let range = range.start & !(PAGE - 1)..range.end.next_multiple_of(PAGE);
        let mut borrowed = self.borrowed.borrow_mut();
        let has = |known: &Range<u64>| known.start <= range.start && known.end >= range.end;
        if borrowed.iter().any(has) {
            return true;
        }
        let len = (range.end - range.start) as usize;
        let place = unsafe {
            libc::mmap(
                range.start as *mut _,
                len,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_PRIVATE | libc::MAP_ANONYMOUS | libc::MAP_FIXED_NOREPLACE,
                -1,
                0,
            )
        };
        if place == libc::MAP_FAILED {
            return false;
        }
        let bytes = self.read(range.clone());
        unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), place.cast(), len) };
        borrowed.push(range);
        true
    }
}

impl Drop for Target {
    fn drop(&mut self) {
        for range in self.borrowed.get_mut() {
            unsafe { libc::munmap(range.start as *mut _, (range.end - range.start) as usize) };
        }
    }
}

/// A thread that is held still.
pub(crate) struct Held(i32);

fn traced(request: libc::c_uint, thread: i32, data: *mut libc::c_void) -> io::Result<()> {
    let nowhere = ptr::null_mut::<libc::c_void>();
    match unsafe { libc::ptrace(request, thread, nowhere, data) } {
        -1 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

impl Held {
    pub(crate) fn hold(thread: i32) -> io::Result<Self> {
        traced(libc::PTRACE_SEIZE, thread, ptr::null_mut())?;
        let held = Self(thread);
        traced(libc::PTRACE_INTERRUPT, thread, ptr::null_mut())?;
        let mut status = 0;
        match unsafe { libc::waitpid(thread, &raw mut status, libc::__WALL) } {
            -1 => Err(io::Error::last_os_error()),
            _ => Ok(held),
        }
    }

    pub(crate) fn registers(&self) -> io::Result<libc::user_regs_struct> {
        let mut registers = unsafe { std::mem::zeroed::<libc::user_regs_struct>() };
        traced(
            libc::PTRACE_GETREGS,
            self.0,
            (&raw mut registers).cast::<libc::c_void>(),
        )?;
        Ok(registers)
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        let _ = traced(libc::PTRACE_DETACH, self.0, ptr::null_mut());
    }
}
