use std::path::Path;
use std::sync::Arc;

use rikka_nt_abi::NtStatus;
use rikka_nt_assembly::{Error, Identity, Manifest, Program, Store, activation_context};
use rikka_nt_image::Machine;

use rikka_nt_shared::OnceLock;

use crate::cpu::copy_out;
use crate::memory::{AddressSpace, Placement, Protect};
use crate::session::Session;
use crate::volume::Volume;

pub(crate) use rikka_nt_assembly::{Tested, probed_folders};

pub(crate) const MANIFEST_KIND: u16 = 24;
const CANNOT_GENERATE: NtStatus = NtStatus(0xc015_0002);
const ASSEMBLY_NOT_FOUND: NtStatus = NtStatus(0xc015_000c);
const MANIFEST_IS_BROKEN: NtStatus = NtStatus(0xc015_0004);

fn architecture_name(machine: Machine) -> &'static str {
    match machine {
        Machine::X64 => "amd64",
        Machine::X86 => "x86",
    }
}

fn store(volume: &Volume) -> Store {
    let folder = volume.resolve("Windows\\WinSxS");
    let store = Store::new(volume.layers().places(&folder));
    store.indexed_in(Session::current().cache.join("assemblies"))
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Origin<'a> {
    pub(crate) manifest_path: &'a str,
    pub(crate) directory: &'a Path,
    pub(crate) shown_directory: &'a str,
    pub(crate) probed_folders: &'a [String],
}

pub(crate) fn read_manifest(text: &[u8]) -> Result<Manifest, Error> {
    Manifest::parse(&String::from_utf8_lossy(text))
}

pub(crate) fn context_for(
    manifest: &Manifest,
    origin: Origin<'_>,
    machine: Machine,
    volume: &Volume,
) -> Result<Vec<u8>, Error> {
    let program = Program {
        manifest,
        manifest_path: origin.manifest_path,
        directory: origin.directory,
        shown_directory: origin.shown_directory,
        probed_folders: origin.probed_folders,
        architecture: architecture_name(machine),
    };
    activation_context(program, &store(volume))
}

#[derive(Debug, Default)]
pub(crate) struct DefaultContexts([OnceLock<Option<Arc<[u8]>>>; 2]);

impl DefaultContexts {
    pub(crate) fn get(&self, machine: Machine, volume: &Volume) -> Option<Arc<[u8]>> {
        let slot = match machine {
            Machine::X64 => 0,
            Machine::X86 => 1,
        };
        let make = || match Self::make(machine, volume) {
            Ok(context) => Some(context.into()),
            Err(error) => {
                tracing::warn!(%error, ?machine, "failed to make default activation context");
                None
            }
        };
        self.0[slot].get_or_init(make).clone()
    }

    fn make(machine: Machine, volume: &Volume) -> Result<Vec<u8>, Error> {
        let architecture = architecture_name(machine);
        let store = store(volume);
        let compatible = store.find(&Identity::system_compatible(), architecture)?;
        let program = Program {
            manifest: &compatible.manifest,
            manifest_path: &compatible.manifest_path,
            directory: &volume.place("Windows"),
            shown_directory: "C:\\Windows\\",
            probed_folders: &[],
            architecture,
        };
        activation_context(program, &store)
    }
}

pub(crate) fn publish(memory: &AddressSpace, context: &[u8]) -> Result<u64, NtStatus> {
    let range = memory.allocate(context.len(), Placement::ANYWHERE, Protect::READ_WRITE)?;
    copy_out(range.start as u64, context)?;
    memory.protect(range.start, range.len(), Protect::READ_ONLY)?;
    Ok(range.start as u64)
}

pub(crate) fn status_of(error: &Error) -> NtStatus {
    match error {
        Error::NotInstalled(_) => ASSEMBLY_NOT_FOUND,
        Error::NoAssembly | Error::NoName | Error::Version(_) => MANIFEST_IS_BROKEN,
        _ => CANNOT_GENERATE,
    }
}
