use windows_prefix::DllMode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dependency {
    pub id: &'static str,
    pub name: &'static str,
    pub category: Category,
    pub version: &'static str,
    pub requires: &'static [&'static str],
    pub conflicts: &'static [&'static str],
    pub steps: &'static [Step],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    Runtimes,
    DotNet,
    Fonts,
    Media,
    Web,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Download(Download),
    RunInstaller(RunInstaller),
    Extract(Extract),
    Register(Register),
    RemoveFiles {
        folder: Folder,
        files: &'static [&'static str],
    },
    Registry(&'static [RegistryValue]),
    DllOverrides {
        dlls: &'static [&'static str],
        mode: DllMode,
    },
    RegisterFonts,
    FontReplacements(&'static [FontReplacement]),
    RemoveWineMono,
    AsWindows {
        version: LegacyWindows,
        steps: &'static [Step],
    },
}

impl Step {
    pub(crate) fn is_offline(&self) -> bool {
        match self {
            Step::Extract(extract) => extract.into != Folder::Work,
            Step::RemoveFiles { .. }
            | Step::Registry(_)
            | Step::DllOverrides { .. }
            | Step::RegisterFonts
            | Step::FontReplacements(_) => true,
            Step::Download(_)
            | Step::RunInstaller(_)
            | Step::Register(_)
            | Step::RemoveWineMono
            | Step::AsWindows { .. } => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Download {
    pub url: &'static str,
    pub sha256: &'static str,
    pub size: u64,
    pub file_name: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunInstaller {
    pub program: Executable,
    pub arguments: &'static [&'static str],
    pub success: &'static [u32],
    pub dll_overrides: &'static [DllOverride],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Executable {
    Downloaded(&'static str),
    Extracted(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DllOverride {
    pub name: &'static str,
    pub mode: DllMode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extract {
    pub from: Source,
    pub members: &'static [Member],
    pub into: Folder,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    File(&'static str),
    Nested {
        file: &'static str,
        archives: &'static [&'static str],
    },
}

impl Source {
    #[must_use]
    pub fn file(&self) -> &'static str {
        match *self {
            Source::File(file) | Source::Nested { file, .. } => file,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Member {
    pub pattern: &'static str,
    pub rename: Option<&'static str>,
}

impl Member {
    #[must_use]
    pub const fn matching(pattern: &'static str) -> Member {
        Member {
            pattern,
            rename: None,
        }
    }

    #[must_use]
    pub const fn renamed(pattern: &'static str, name: &'static str) -> Member {
        Member {
            pattern,
            rename: Some(name),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Folder {
    System32,
    SysWow64,
    Fonts,
    DriveC(&'static str),
    Work,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Register {
    pub architecture: Architecture,
    pub dlls: &'static [&'static str],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Architecture {
    X86,
    X64,
}

impl Architecture {
    pub(crate) fn windows_system_dir(self) -> &'static str {
        match self {
            Architecture::X86 => "C:\\windows\\syswow64",
            Architecture::X64 => "C:\\windows\\system32",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RegistryValue {
    pub key: &'static str,
    pub name: &'static str,
    pub data: Data,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Data {
    String(&'static str),
    Dword(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FontReplacement {
    pub alias: &'static str,
    pub font: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LegacyWindows {
    WindowsXp,
    Windows7,
}

impl LegacyWindows {
    pub(crate) fn winecfg_name(self) -> &'static str {
        match self {
            LegacyWindows::WindowsXp => "winxp64",
            LegacyWindows::Windows7 => "win7",
        }
    }
}
