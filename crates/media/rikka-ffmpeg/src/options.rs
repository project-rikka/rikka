use std::ffi::{CStr, CString};
use std::ptr;

use crate::avutil::{self, AVDictionary};
use crate::error::{Error, Result, check};

#[derive(Debug)]
#[repr(transparent)]
pub(crate) struct Options(*mut AVDictionary);

impl Options {
    pub(crate) const fn new() -> Self {
        Self(ptr::null_mut())
    }

    pub(crate) fn set(&mut self, key: &CStr, value: &CStr) -> Result<()> {
        let status = unsafe { avutil::av_dict_set(&mut self.0, key.as_ptr(), value.as_ptr(), 0) };
        check("av_dict_set", status).map(drop)
    }

    pub(crate) fn set_text(&mut self, key: &CStr, value: String) -> Result<()> {
        let value = CString::new(value)
            .map_err(|_| Error::Unsupported(format!("option {key:?} contains NUL")))?;
        self.set(key, &value)
    }

    pub(crate) fn as_mut_ptr(&mut self) -> *mut *mut AVDictionary {
        &mut self.0
    }

    pub(crate) fn slice_as_mut_ptr(options: &mut [Self]) -> *mut *mut AVDictionary {
        options.as_mut_ptr().cast()
    }
}

impl Drop for Options {
    fn drop(&mut self) {
        unsafe { avutil::av_dict_free(&mut self.0) };
    }
}
