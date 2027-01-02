use rikka_nt_abi::NtStatus;

use crate::cpu::call_function;
use crate::narrow::Width;
use crate::user_calls::succeeded;

const ADD_REFERENCE: usize = 1;
const RELEASE: usize = 2;

/// An object of the program that the kernel holds a reference to. Its methods
/// can only be called by a thread of the program, and without any lock.
#[derive(Debug)]
pub struct Foreign {
    address: u64,
}

impl Foreign {
    /// Takes a reference to the object at `address`.
    ///
    /// # Errors
    ///
    /// Fails when there is no object.
    pub fn new(address: u64) -> Result<Self, NtStatus> {
        let object = Self { address };
        object.call(ADD_REFERENCE, &[])?;
        Ok(object)
    }

    /// Takes over a reference the program gave away.
    #[must_use]
    pub fn adopt(address: u64) -> Self {
        Self { address }
    }

    #[must_use]
    pub fn address(&self) -> u64 {
        self.address
    }

    /// Calls the method at `index` of its interface.
    ///
    /// # Errors
    ///
    /// Fails when there is no such method.
    pub fn call(&self, index: usize, arguments: &[u64]) -> Result<u32, NtStatus> {
        let width = Width::of_process();
        let table = width.read(self.address)?;
        let method = width.read(width.slot(table, index))?;
        let arguments: Vec<_> = std::iter::once(&self.address)
            .chain(arguments)
            .copied()
            .collect();
        call_function(method, &arguments).map(|answer| answer as u32)
    }

    pub(crate) fn request(&self, index: usize, arguments: &[u64]) -> Result<(), NtStatus> {
        succeeded(self.call(index, arguments)?)
    }

    /// Gives the reference back.
    pub fn release(self) {
        if let Err(status) = self.call(RELEASE, &[]) {
            tracing::debug!(%status, "failed to release object");
        }
    }
}
