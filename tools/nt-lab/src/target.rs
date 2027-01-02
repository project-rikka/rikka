use std::fs::{self, File};
use std::io;
use std::ops::Range;
use std::os::unix::fs::FileExt as _;
use std::ptr;

use anyhow::{Context as _, Result};
use rikka_nt_executive::unwind::Memory;

const PAGE: u64 = 0x1000;

#[derive(Debug)]
pub(crate) struct Mapping {
    pub(crate) range: Range<u64>,
    pub(crate) file: String,
}

pub(crate) struct Target {
    memory: File,
    mappings: Vec<Mapping>,
}

impl Memory for Target {
    type Error = io::Error;

    fn bytes<const N: usize>(&self, address: u64) -> io::Result<[u8; N]> {
        let mut bytes = [0; N];
        self.memory.read_exact_at(&mut bytes, address)?;
        Ok(bytes)
    }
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
        })
    }

    pub(crate) fn mappings(&self) -> &[Mapping] {
        &self.mappings
    }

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

    pub(crate) fn word(&self, address: u64) -> Option<u64> {
        self.bytes(address).ok().map(u64::from_le_bytes)
    }

    pub(crate) fn narrow_word(&self, address: u64) -> Option<u64> {
        self.bytes(address)
            .ok()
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
}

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
