use std::collections::HashMap;
use std::fs::File;
use std::os::fd::AsFd;
use std::path::PathBuf;

use rikka_nt_abi::NtStatus;
use rikka_nt_abi::layout::peb;
use rikka_nt_executive::CodePage;
use rikka_nt_shared::Mutex;

use crate::cpu::User;
use crate::memory::{AddressSpace, Kind, Placement, Protect, Source, View};
use crate::preferences::{Language, preferences};
use crate::registry::{Key, KeyValue, Registry};
use crate::session::Session;
use crate::text::{from_utf16_bytes, to_utf16_bytes, units_of};
use crate::volume::Volume;
use crate::{Error, Result};

const SETTINGS: &str = "\\REGISTRY\\MACHINE\\SYSTEM\\CurrentControlSet\\Control\\Nls";
const ANSI: &str = "ACP";
const OEM: &str = "OEMCP";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Table {
    Locale,
    Case,
    Sorting,
    CodePage(u16),
    Normalization(u32),
}

impl Table {
    fn path(self) -> Option<String> {
        let file = match self {
            Self::Sorting => {
                return Some("Windows\\Globalization\\Sorting\\SortDefault.nls".into());
            }
            Self::Locale => "locale.nls".to_owned(),
            Self::Case => "l_intl.nls".to_owned(),
            Self::CodePage(page) => format!("C_{page:03}.NLS"),
            Self::Normalization(1) => "normnfc.nls".to_owned(),
            Self::Normalization(2) => "normnfd.nls".to_owned(),
            Self::Normalization(5) => "normnfkc.nls".to_owned(),
            Self::Normalization(6) => "normnfkd.nls".to_owned(),
            Self::Normalization(13) => "normidna.nls".to_owned(),
            Self::Normalization(_) => return None,
        };
        Some(format!("Windows\\System32\\{file}"))
    }

    fn place(self, volume: &Volume) -> Result<PathBuf, NtStatus> {
        let path = self.path().ok_or(NtStatus::OBJECT_NAME_NOT_FOUND)?;
        Ok(volume.resolve(&path))
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Mapping {
    pub(crate) address: u64,
    pub(crate) len: u64,
}

#[derive(Debug, Default)]
pub(crate) struct CodePages(Mutex<HashMap<u16, CodePage<'static>>>);

impl CodePages {
    fn get(&self, volume: &Volume, number: u16) -> Result<CodePage<'static>> {
        if number == CodePage::UTF8.number() {
            return Ok(CodePage::UTF8);
        }
        let mut known = self.0.lock();
        if let Some(page) = known.get(&number) {
            return Ok(*page);
        }
        let path = Table::CodePage(number).place(volume)?;
        let bytes = std::fs::read(volume.layers().actual(&path));
        let bytes = bytes.map_err(|source| Error::Read {
            path: path.clone(),
            source,
        })?;
        let page = CodePage::of(units_of(&bytes).leak()).ok_or(Error::CodePage(path))?;
        known.insert(number, page);
        Ok(page)
    }
}

#[derive(Debug)]
pub(crate) struct Nls {
    person: u32,
    system: Language,
    of_texts: Option<Language>,
    is_as_installed: bool,
    letters: CodePage<'static>,
    mapped: Mutex<HashMap<Table, Mapping>>,
}

impl Language {
    fn installed(registry: &Registry) -> Result<Self> {
        let setting = |key: &str, name: &'static str, radix: u32| -> Result<u32> {
            let value = registry
                .open(None, &format!("{SETTINGS}\\{key}"))?
                .value(name)
                .ok_or(Error::Setting(name))?;
            let digits = from_utf16_bytes(&value.data)?;
            u32::from_str_radix(digits.trim_end_matches('\0'), radix)
                .map_err(|_| Error::Setting(name))
        };
        let code_page = |name: &'static str| -> Result<u16> {
            u16::try_from(setting("CodePage", name, 10)?).map_err(|_| Error::Setting(name))
        };
        Ok(Self {
            locale: setting("Language", "InstallLanguage", 16)?,
            ansi: code_page(ANSI)?,
            oem: code_page(OEM)?,
        })
    }
}

impl Nls {
    pub(crate) fn of_session(session: &Session) -> Result<Self> {
        let installed = Language::installed(&session.registry)?;
        Self::new(session, installed, installed, None)
    }

    pub(crate) fn of_program(
        session: &Session,
        of_texts: impl FnOnce() -> Option<Language>,
    ) -> Result<Self> {
        let installed = Language::installed(&session.registry)?;
        if let Some(chosen) = preferences().language {
            return Self::new(session, installed, chosen, None);
        }
        let of_texts = of_texts().filter(|language| language.ansi != installed.ansi);
        Self::new(session, installed, installed, of_texts)
    }

    fn new(
        session: &Session,
        installed: Language,
        person: Language,
        of_texts: Option<Language>,
    ) -> Result<Self> {
        let system = of_texts.unwrap_or(person);
        Ok(Self {
            person: person.locale,
            system,
            of_texts,
            is_as_installed: (system.ansi, system.oem) == (installed.ansi, installed.oem),
            letters: session.code_pages.get(&session.volume, system.ansi)?,
            mapped: Mutex::default(),
        })
    }

    pub(crate) fn person_locale(&self) -> u32 {
        self.person
    }

    pub(crate) fn system_locale(&self) -> u32 {
        self.system.locale
    }

    pub(crate) fn language_of_texts(&self) -> Option<Language> {
        self.of_texts
    }

    pub(crate) fn letters(&self) -> CodePage<'static> {
        self.letters
    }

    pub(crate) fn as_told(&self, key: &Key, value: KeyValue) -> KeyValue {
        const CODE_PAGES: &str =
            "\\REGISTRY\\MACHINE\\SYSTEM\\ControlSet001\\Control\\Nls\\CodePage";
        if self.is_as_installed {
            return value;
        }
        let page = match &value.name {
            name if name.eq_ignore_ascii_case(ANSI) => self.system.ansi,
            name if name.eq_ignore_ascii_case(OEM) => self.system.oem,
            _ => return value,
        };
        if !key.path.eq_ignore_ascii_case(CODE_PAGES) {
            return value;
        }
        KeyValue {
            data: to_utf16_bytes(&format!("{page}\0")),
            ..value
        }
    }

    pub(crate) fn files_of_letters(&self, volume: &Volume) -> Result<[PathBuf; 3], NtStatus> {
        let Language { ansi, oem, .. } = self.system;
        let file = |table: Table| {
            let path = table.place(volume)?;
            Ok(volume.layers().actual(&path).into_owned())
        };
        Ok([
            file(Table::CodePage(ansi))?,
            file(Table::CodePage(oem))?,
            file(Table::Case)?,
        ])
    }

    pub(crate) fn map(
        &self,
        memory: &AddressSpace,
        volume: &Volume,
        table: Table,
    ) -> Result<Mapping> {
        let mut mapped = self.mapped.lock();
        if let Some(&mapping) = mapped.get(&table) {
            return Ok(mapping);
        }
        let path = table.place(volume)?;
        let read = |source| Error::Read {
            path: path.clone(),
            source,
        };
        let file = File::open(volume.layers().actual(&path)).map_err(read)?;
        let len = file.metadata().map_err(read)?.len();
        let view = View {
            range: 0..(len as usize).next_multiple_of(0x1000),
            protect: Protect::READ_ONLY,
        };
        let source = Source {
            file: file.as_fd(),
            path: Some(&path),
            offset: 0,
            commitment: None,
        };
        let range = memory.map(
            len as usize,
            Placement::ANYWHERE,
            Kind::Mapped,
            source,
            Protect::READ_ONLY,
            &[view],
        )?;
        let mapping = Mapping {
            address: range.start as u64,
            len,
        };
        mapped.insert(table, mapping);
        Ok(mapping)
    }

    pub(crate) fn describe(
        &self,
        memory: &AddressSpace,
        volume: &Volume,
        block: u64,
    ) -> Result<()> {
        let Language { ansi, oem, .. } = self.system;
        for (offset, table) in [
            (peb::ANSI_CODE_PAGE_DATA, Table::CodePage(ansi)),
            (peb::OEM_CODE_PAGE_DATA, Table::CodePage(oem)),
            (peb::CASE_TABLE_DATA, Table::Case),
        ] {
            let mapping = self.map(memory, volume, table)?;
            User::new(block + offset as u64).write(mapping.address)?;
        }
        for (offset, page) in [(peb::ACTIVE_CODE_PAGE, ansi), (peb::OEM_CODE_PAGE, oem)] {
            User::new(block + offset as u64).write(page)?;
        }
        Ok(())
    }
}
