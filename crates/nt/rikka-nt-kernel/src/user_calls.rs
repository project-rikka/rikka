use std::cell::Cell;

use rikka_nt_abi::{Guid, NtStatus};

use crate::cpu::{User, call_function, current_frame};
use crate::foreign::Foreign;
use crate::memory::{Placement, Protect};
use crate::narrow::Width;
use crate::process::Process;
use crate::session::Session;
use crate::subsystem::last_error;

const ROOM: usize = 0x1_0000;

#[derive(Debug)]
pub(crate) struct UserCalls {
    width: Width,
    end: u64,
    next: Cell<u64>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Library(u64);

impl UserCalls {
    pub(crate) fn new() -> Result<Self, NtStatus> {
        let memory = &Process::current().memory;
        let room = memory.allocate(ROOM, Placement::ANYWHERE, Protect::READ_WRITE)?;
        let is_narrow = current_frame().is_some_and(|frame| frame.is_compat());
        Ok(Self {
            width: if is_narrow {
                Width::Narrow
            } else {
                Width::Wide
            },
            end: room.end as u64,
            next: Cell::new(room.start as u64),
        })
    }

    pub(crate) fn space(&self, len: usize) -> Result<u64, NtStatus> {
        const ALIGNMENT: u64 = 16;
        let at = self.next.get();
        let next = (at + len as u64).next_multiple_of(ALIGNMENT);
        if next > self.end {
            return Err(NtStatus::NO_MEMORY);
        }
        self.next.set(next);
        Ok(at)
    }

    pub(crate) fn bytes(&self, bytes: &[u8]) -> Result<u64, NtStatus> {
        let at = self.space(bytes.len())?;
        User::new(at).write_all(bytes)?;
        Ok(at)
    }

    pub(crate) fn words(&self, words: &[u64]) -> Result<u64, NtStatus> {
        let at = self.space(size_of_val(words))?;
        User::new(at).write_all(words)?;
        Ok(at)
    }

    pub(crate) fn text(&self, text: &str) -> Result<u64, NtStatus> {
        self.bytes(&crate::text::to_utf16_bytes(&format!("{text}\0")))
    }

    pub(crate) fn unicode_string(&self, text: &str) -> Result<[u64; 2], NtStatus> {
        let len = text.encode_utf16().count() as u64 * 2;
        Ok([len | (len + 2) << 16, self.text(text)?])
    }

    fn pointers(&self, words: &[u64]) -> Result<u64, NtStatus> {
        let mut bytes = Vec::new();
        for word in words {
            self.width.append(&mut bytes, *word);
        }
        self.bytes(&bytes)
    }

    fn loader(&self) -> [u64; 2] {
        match Process::current()
            .narrow
            .filter(|_| self.width == Width::Narrow)
        {
            Some(narrow) => [narrow.load_library.into(), narrow.find_function.into()],
            None => {
                let dispatchers = &Session::current().dispatchers;
                [dispatchers.load_library, dispatchers.find_function]
            }
        }
    }

    pub(crate) fn ansi_string(&self, text: &str) -> Result<u64, NtStatus> {
        let len = text.len() as u64;
        let at = self.bytes(format!("{text}\0").as_bytes())?;
        self.pointers(&[len | (len + 1) << 16, at])
    }

    pub(crate) fn load(&self, library: &str) -> Result<Library, NtStatus> {
        let [loader, _] = self.loader();
        let name = self.pointers(&self.unicode_string(library)?)?;
        let base = self.space(8)?;
        checked(call_function(loader, &[0, 0, name, base])?)?;
        self.width.read(base).map(Library)
    }

    pub(crate) fn address(&self, Library(base): Library, function: &str) -> Result<u64, NtStatus> {
        let [_, finder] = self.loader();
        let name = self.ansi_string(function)?;
        let address = self.space(8)?;
        checked(call_function(finder, &[base, name, 0, address])?)?;
        self.width.read(address)
    }

    pub(crate) fn call(
        &self,
        library: Library,
        function: &str,
        arguments: &[u64],
    ) -> Result<u64, NtStatus> {
        call_function(self.address(library, function)?, arguments)
    }

    pub(crate) fn try_call(
        &self,
        library: Library,
        function: &str,
        arguments: &[u64],
    ) -> Result<(), NtStatus> {
        checked(self.call(library, function, arguments)?).inspect_err(|status| {
            tracing::debug!(function, %status, "call into Windows failed");
        })
    }

    pub(crate) fn request(
        &self,
        library: Library,
        function: &str,
        arguments: &[u64],
    ) -> Result<(), NtStatus> {
        succeeded(self.call(library, function, arguments)? as u32)
            .inspect_err(|_| tracing::error!(function, "request to Windows failed"))
    }

    pub(crate) fn expect(
        &self,
        library: Library,
        function: &str,
        arguments: &[u64],
    ) -> Result<u64, NtStatus> {
        let answer = self.call(library, function, arguments)?;
        if answer as u32 == 0 {
            tracing::error!(function, error = last_error(), "request to Windows failed");
            return Err(NtStatus::UNSUCCESSFUL);
        }
        Ok(answer)
    }

    pub(crate) fn instance(&self, class: &Guid, interface: &Guid) -> Result<Foreign, NtStatus> {
        const ANYWHERE: u64 = 0x1 | 0x4;
        let library = self.load("combase.dll")?;
        let (class, interface) = (self.bytes(&class.0)?, self.bytes(&interface.0)?);
        let object = self.space(8)?;
        let arguments = [class, 0, ANYWHERE, interface, object];
        self.request(library, "CoCreateInstance", &arguments)?;
        self.width.read(object).map(Foreign::adopt)
    }
}

pub(crate) fn succeeded(result: u32) -> Result<(), NtStatus> {
    if result as i32 >= 0 {
        return Ok(());
    }
    tracing::error!("Windows answers {result:#010x}");
    Err(NtStatus::UNSUCCESSFUL)
}

fn checked(answer: u64) -> Result<(), NtStatus> {
    let status = NtStatus(answer as u32);
    if status.is_success() {
        Ok(())
    } else {
        Err(status)
    }
}
