use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::CStr;
use std::ops::Range;
use std::path::Path;
use std::rc::Rc;

use rikka_nt_executive::unwind::Function;
use rikka_nt_image::{Directory, FlatImage, Headers, Machine};

use crate::target::Target;

/// An image a process has loaded.
pub(crate) struct Module {
    pub(crate) range: Range<u64>,
    pub(crate) machine: Machine,
    name: String,
    exports: Vec<(u32, String)>,
    calls: HashMap<u32, String>,
    functions: Vec<Function>,
}

fn word(bytes: &[u8], at: usize) -> Option<u32> {
    let found = bytes.get(at..)?.first_chunk()?;
    Some(u32::from_le_bytes(*found))
}

fn text(bytes: &[u8], at: usize) -> Option<String> {
    let found = CStr::from_bytes_until_nul(bytes.get(at..)?).ok()?;
    Some(found.to_string_lossy().into_owned())
}

fn exported_name(image: &FlatImage) -> Option<String> {
    const NAME: usize = 12;
    let (at, _) = image.headers().directory(Directory::Export)?;
    text(
        image.bytes(),
        word(image.bytes(), at as usize + NAME)? as usize,
    )
}

fn symbols_name(image: &FlatImage) -> Option<String> {
    const ENTRY_LEN: usize = 28;
    const KIND: usize = 12;
    const ADDRESS: usize = 20;
    const CODE_VIEW: u32 = 2;
    const PATH: usize = 24;
    let bytes = image.bytes();
    let (at, len) = image.headers().directory(Directory::Debug)?;
    let mut entries = (at as usize..(at + len) as usize).step_by(ENTRY_LEN);
    let entry = entries.find(|entry| word(bytes, entry + KIND) == Some(CODE_VIEW))?;
    let path = text(bytes, word(bytes, entry + ADDRESS)? as usize + PATH)?;
    let name = path.rsplit(['\\', '/']).next()?;
    Some(name.trim_end_matches(".pdb").to_owned())
}

fn functions(image: &FlatImage) -> Vec<Function> {
    const ENTRY_LEN: usize = 12;
    let Some((at, len)) = image.headers().directory(Directory::Exception) else {
        return Vec::new();
    };
    let bytes = image.bytes();
    (at as usize..(at + len) as usize)
        .step_by(ENTRY_LEN)
        .map_while(|entry| {
            Some(Function {
                begin: word(bytes, entry)?,
                end: word(bytes, entry + 4)?,
                unwinding: word(bytes, entry + 8)?,
            })
        })
        .collect()
}

impl Module {
    fn read(target: &Target, base: u64, headers: &Headers, file: &str) -> Option<Self> {
        let range = base..base + headers.mapped_size() as u64;
        let image = FlatImage::from_bytes(target.read(range.clone())).ok()?;
        let named = exported_name(&image).or_else(|| symbols_name(&image));
        let of_file = || {
            let name = Path::new(file).file_name().unwrap_or_default();
            name.to_string_lossy().into_owned()
        };
        let mut exports: Vec<_> = image
            .exports()
            .ok()?
            .iter()
            .filter_map(|export| {
                let export = export.ok()?;
                let name = String::from_utf8_lossy(export.name).into_owned();
                Some((export.address, name))
            })
            .collect();
        exports.sort_unstable();
        let calls = image.system_calls().unwrap_or_default();
        Some(Self {
            range,
            machine: headers.machine,
            name: named.unwrap_or_else(of_file),
            calls: calls
                .into_iter()
                .map(|call| (call.number, call.name.to_owned()))
                .collect(),
            exports,
            functions: functions(&image),
        })
    }

    pub(crate) fn functions(&self) -> &[Function] {
        &self.functions
    }

    /// An address the way debuggers write it.
    pub(crate) fn describe(&self, address: u64) -> String {
        let within = (address - self.range.start) as u32;
        let after = self.exports.partition_point(|(at, _)| *at <= within);
        let nearest = after.checked_sub(1).map(|index| &self.exports[index]);
        let place = format!("{}+{within:#x}", self.name);
        match nearest {
            Some((at, name)) => format!("{place} ({name}+{:#x})", within - at),
            None => place,
        }
    }
}

/// The images of a process, read as they are met.
pub(crate) struct Modules<'a> {
    target: &'a Target,
    known: RefCell<Vec<Rc<Module>>>,
}

impl<'a> Modules<'a> {
    pub(crate) fn of(target: &'a Target) -> Self {
        Self {
            target,
            known: RefCell::default(),
        }
    }

    pub(crate) fn find(&self, address: u64) -> Option<Rc<Module>> {
        const FURTHEST: u64 = 1 << 30;
        const HEADERS: u64 = 0x1000;
        let has = |module: &&Rc<Module>| module.range.contains(&address);
        if let Some(known) = self.known.borrow().iter().find(has) {
            return Some(known.clone());
        }
        self.target.mapping(address)?;
        for mapping in self.target.mappings_below(address) {
            let base = mapping.range.start;
            if address - base > FURTHEST {
                return None;
            }
            if self.target.bytes(base) != Some(*b"MZ") {
                continue;
            }
            let Ok(headers) = Headers::parse(&self.target.read(base..base + HEADERS)) else {
                continue;
            };
            if address - base >= headers.mapped_size() as u64 {
                return None;
            }
            let module = Module::read(self.target, base, &headers, &mapping.file)?;
            let module = Rc::new(module);
            self.known.borrow_mut().push(module.clone());
            return Some(module);
        }
        None
    }

    pub(crate) fn call(&self, number: u32) -> Option<String> {
        self.known_call(number).or_else(|| {
            for mapping in self.target.mappings() {
                self.find(mapping.range.start);
            }
            self.known_call(number)
        })
    }

    fn known_call(&self, number: u32) -> Option<String> {
        let known = self.known.borrow();
        let mut names = known.iter().filter_map(|module| module.calls.get(&number));
        names.next().cloned()
    }
}
