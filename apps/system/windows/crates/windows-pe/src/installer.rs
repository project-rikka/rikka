use crate::bytes::contains;
use crate::pe::Pe;
use crate::resources::{RT_RCDATA, ResourceName, Resources};

const OLE_SIGNATURE: &[u8] = &[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];
const NSIS_FIRST_HEADER: &[u8] = b"\xef\xbe\xad\xdeNullsoftInst";
const NSIS_BANNER: &[u8] = b"Nullsoft Install System";
const INNO_SETUP_DATA: &[u8] = b"Inno Setup Setup Data";
const INNO_OFFSET_TABLE: &[u8] = b"rDlPtS";
const INNO_OFFSET_TABLE_RESOURCE: u32 = 11111;
const INSTALL_SHIELD: &str = "InstallShield";
const WIX_BURN_SECTION: &str = ".wixburn";
const SEVEN_ZIP_SIGNATURE: &[u8] = b"7z\xbc\xaf\x27\x1c";
const SEVEN_ZIP_SFX_CONFIG: &[u8] = b";!@Install@!UTF-8!";
const ZIP_SIGNATURE: &[u8] = b"PK\x03\x04";
const CAB_SIGNATURE: &[u8] = b"MSCF\0\0\0\0";
const IEXPRESS_CABINET: &str = "CABINET";
const SCAN_LIMIT: usize = 4 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum InstallerKind {
    #[default]
    Unknown,
    Nsis,
    InnoSetup,
    InstallShield,
    WixBurn,
    Msi,
    MsiWrapper,
    SevenZipSfx,
    ZipSfx,
    CabSfx,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Launcher {
    Executable,
    Msiexec,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SilentInstall {
    pub launcher: Launcher,
    pub arguments: &'static [&'static str],
}

impl InstallerKind {
    #[must_use]
    pub fn detect(bytes: &[u8]) -> InstallerKind {
        if bytes.starts_with(OLE_SIGNATURE) {
            return InstallerKind::Msi;
        }
        Pe::parse(bytes).map_or(InstallerKind::Unknown, |pe| pe.installer())
    }

    #[must_use]
    pub fn silent_install(self) -> Option<SilentInstall> {
        let executable = |arguments| {
            Some(SilentInstall {
                launcher: Launcher::Executable,
                arguments,
            })
        };
        match self {
            InstallerKind::Nsis => executable(&["/S"]),
            InstallerKind::InnoSetup => {
                executable(&["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-"])
            }
            InstallerKind::InstallShield => executable(&["/s", "/v/qn"]),
            InstallerKind::WixBurn => executable(&["/quiet", "/norestart"]),
            InstallerKind::SevenZipSfx => executable(&["-y"]),
            InstallerKind::CabSfx => executable(&["/Q", "/R:N"]),
            InstallerKind::Msi => Some(SilentInstall {
                launcher: Launcher::Msiexec,
                arguments: &["/qn", "/norestart"],
            }),
            InstallerKind::Unknown | InstallerKind::MsiWrapper | InstallerKind::ZipSfx => None,
        }
    }

    pub(crate) fn of_pe(pe: &Pe<'_>) -> InstallerKind {
        if pe.section(WIX_BURN_SECTION).is_some() {
            return InstallerKind::WixBurn;
        }
        let overlay = pe.overlay().map_or(&[][..], |overlay| head(overlay.data));
        let sections: Vec<&[u8]> = pe
            .sections()
            .iter()
            .map(|section| head(pe.section_data(section)))
            .collect();
        let anywhere = |needle: &[u8]| {
            contains(overlay, needle) || sections.iter().any(|data| contains(data, needle))
        };
        let resources = pe.resources().unwrap_or_default();
        if contains(overlay, NSIS_FIRST_HEADER) || anywhere(NSIS_BANNER) {
            InstallerKind::Nsis
        } else if has_inno_table(&resources) || anywhere(INNO_SETUP_DATA) {
            InstallerKind::InnoSetup
        } else if mentions(INSTALL_SHIELD, overlay, &sections) {
            InstallerKind::InstallShield
        } else if contains(overlay, OLE_SIGNATURE) {
            InstallerKind::MsiWrapper
        } else if contains(overlay, SEVEN_ZIP_SIGNATURE) || contains(overlay, SEVEN_ZIP_SFX_CONFIG)
        {
            InstallerKind::SevenZipSfx
        } else if contains(overlay, CAB_SIGNATURE) || has_cabinet(&resources) {
            InstallerKind::CabSfx
        } else if contains(overlay, ZIP_SIGNATURE) {
            InstallerKind::ZipSfx
        } else {
            InstallerKind::Unknown
        }
    }
}

fn head(data: &[u8]) -> &[u8] {
    &data[..data.len().min(SCAN_LIMIT)]
}

fn mentions(text: &str, overlay: &[u8], sections: &[&[u8]]) -> bool {
    let wide: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    [text.as_bytes(), wide.as_slice()]
        .into_iter()
        .any(|needle| {
            contains(overlay, needle) || sections.iter().any(|data| contains(data, needle))
        })
}

fn has_inno_table(resources: &Resources<'_>) -> bool {
    resources
        .of_kind(RT_RCDATA)
        .filter(|resource| resource.name.id() == Some(INNO_OFFSET_TABLE_RESOURCE))
        .any(|resource| resource.data.starts_with(INNO_OFFSET_TABLE))
}

fn has_cabinet(resources: &Resources<'_>) -> bool {
    resources
        .of_kind(RT_RCDATA)
        .any(|resource| matches!(&resource.name, ResourceName::Text(name) if name.eq_ignore_ascii_case(IEXPRESS_CABINET)))
}
