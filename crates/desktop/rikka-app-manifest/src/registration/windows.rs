use std::path::Path;

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_OPTION_NON_VOLATILE,
    REG_SZ, RRF_RT_REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteKeyValueW, RegDeleteTreeW,
    RegGetValueW, RegOpenKeyExW, RegSetValueExW,
};
use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
use windows::core::{HSTRING, PCWSTR};

use super::{MANIFESTS, Registration};
use crate::error::{Error, Result};

const ICON_SIZE: u32 = 256;
const CLASSES: &str = r"Software\Classes";
const REGISTERED_APPLICATIONS: &str = r"Software\RegisteredApplications";
const OWNER: &str = "RikkaApplication";

struct Key(HKEY);

impl Key {
    fn open(root: HKEY, path: &str) -> Result<Option<Key>> {
        let mut opened = HKEY::default();
        let status =
            unsafe { RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ, &raw mut opened) };
        match status {
            ERROR_FILE_NOT_FOUND => Ok(None),
            status => {
                status.ok()?;
                Ok(Some(Key(opened)))
            }
        }
    }

    fn create(path: &str) -> Result<Key> {
        let mut created = HKEY::default();
        unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                &HSTRING::from(path),
                None,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_READ | KEY_WRITE,
                None,
                &raw mut created,
                None,
            )
        }
        .ok()?;
        Ok(Key(created))
    }

    fn set(&self, name: &str, value: &str) -> Result<bool> {
        if self.get(name).as_deref() == Some(value) {
            return Ok(false);
        }
        let wide: Vec<u16> = value.encode_utf16().chain(Some(0)).collect();
        let bytes: Vec<u8> = wide.iter().flat_map(|unit| unit.to_le_bytes()).collect();
        let name = HSTRING::from(name);
        unsafe { RegSetValueExW(self.0, value_name(&name), None, REG_SZ, Some(&bytes)) }.ok()?;
        Ok(true)
    }

    fn get(&self, name: &str) -> Option<String> {
        let name = HSTRING::from(name);
        let mut size = 0u32;
        unsafe {
            RegGetValueW(
                self.0,
                PCWSTR::null(),
                value_name(&name),
                RRF_RT_REG_SZ,
                None,
                None,
                Some(&raw mut size),
            )
        }
        .ok()
        .ok()?;
        let mut buffer = vec![0u16; (size as usize).div_ceil(2)];
        unsafe {
            RegGetValueW(
                self.0,
                PCWSTR::null(),
                value_name(&name),
                RRF_RT_REG_SZ,
                None,
                Some(buffer.as_mut_ptr().cast()),
                Some(&raw mut size),
            )
        }
        .ok()
        .ok()?;
        let length = buffer
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(buffer.len());
        Some(String::from_utf16_lossy(&buffer[..length]))
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        if let Err(error) = unsafe { RegCloseKey(self.0) }.ok() {
            tracing::warn!("failed to close a registry key: {error}");
        }
    }
}

fn value_name(name: &HSTRING) -> PCWSTR {
    match name.is_empty() {
        true => PCWSTR::null(),
        false => PCWSTR(name.as_ptr()),
    }
}

impl Registration<'_> {
    /// Registers the application for the person and says whether anything changed; the shell
    /// is told only then.
    pub fn install(&self, data_dir: &Path) -> Result<bool> {
        let manifest = self.manifest;
        let id = manifest.id();
        let folder = data_dir.join(MANIFESTS);
        std::fs::create_dir_all(&folder).map_err(|source| Error::Write {
            path: folder.clone(),
            source,
        })?;
        let icon = folder.join(format!("{id}.png"));
        let icon_path = icon.to_string_lossy().into_owned();
        let mut changed = write(&icon, &manifest.icon().png(ICON_SIZE)?)?;
        changed |= write(
            &data_dir.join(self.manifest_path()),
            manifest.text().as_bytes(),
        )?;

        let identity = Key::create(&format!(r"{CLASSES}\AppUserModelId\{id}"))?;
        changed |= identity.set("DisplayName", manifest.name().default_text())?;
        changed |= identity.set("IconUri", &icon_path)?;
        let [red, green, blue] = manifest.icon().color();
        changed |= identity.set(
            "IconBackgroundColor",
            &format!("FF{red:02X}{green:02X}{blue:02X}"),
        )?;

        let open = self.open_command();
        let capabilities = format!(r"Software\{id}\Capabilities");
        let described = Key::create(&capabilities)?;
        changed |= described.set("ApplicationName", manifest.name().default_text())?;
        changed |= described.set(
            "ApplicationDescription",
            manifest
                .summary()
                .map_or(manifest.name().default_text(), |summary| {
                    summary.default_text()
                }),
        )?;
        for (index, file_type) in manifest.file_types().iter().enumerate() {
            if file_type.extensions().is_empty() {
                continue;
            }
            let program = file_program(id, index);
            let name = file_type
                .name()
                .map_or(file_type.mime_type(), |name| name.default_text());
            changed |= Key::create(&format!(r"{CLASSES}\{program}"))?.set("", name)?;
            changed |=
                Key::create(&format!(r"{CLASSES}\{program}\DefaultIcon"))?.set("", &icon_path)?;
            changed |=
                Key::create(&format!(r"{CLASSES}\{program}\shell\open\command"))?.set("", &open)?;
            let associations = Key::create(&format!(r"{capabilities}\FileAssociations"))?;
            for extension in file_type.extensions() {
                changed |= Key::create(&format!(r"{CLASSES}\.{extension}\OpenWithProgids"))?
                    .set(&program, "")?;
                changed |= associations.set(&format!(".{extension}"), &program)?;
            }
        }
        let protocol = format!("URL:{}", manifest.name().default_text());
        for (index, scheme) in manifest.uri_schemes().iter().enumerate() {
            let program = url_program(id, index);
            changed |= register_protocol(&format!(r"{CLASSES}\{program}"), &protocol, &open)?;
            changed |=
                Key::create(&format!(r"{capabilities}\URLAssociations"))?.set(scheme, &program)?;
            if owns_or_lacks(scheme, id)? {
                let shared = format!(r"{CLASSES}\{scheme}");
                changed |= register_protocol(&shared, &protocol, &open)?;
                changed |= Key::create(&shared)?.set(OWNER, id)?;
            }
        }
        changed |= Key::create(REGISTERED_APPLICATIONS)?.set(id, &capabilities)?;
        if changed {
            unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
        }
        Ok(changed)
    }

    pub fn uninstall(&self, data_dir: &Path) -> Result<()> {
        let manifest = self.manifest;
        let id = manifest.id();
        let mut trees = vec![
            format!(r"{CLASSES}\AppUserModelId\{id}"),
            format!(r"Software\{id}"),
        ];
        for (index, scheme) in manifest.uri_schemes().iter().enumerate() {
            trees.push(format!(r"{CLASSES}\{}", url_program(id, index)));
            let shared = format!(r"{CLASSES}\{scheme}");
            if Key::open(HKEY_CURRENT_USER, &shared)?
                .is_some_and(|key| key.get(OWNER).as_deref() == Some(id))
            {
                trees.push(shared);
            }
        }
        let mut values = vec![(REGISTERED_APPLICATIONS.to_owned(), id.to_owned())];
        for (index, file_type) in manifest.file_types().iter().enumerate() {
            let program = file_program(id, index);
            trees.push(format!(r"{CLASSES}\{program}"));
            values.extend(file_type.extensions().iter().map(|extension| {
                (
                    format!(r"{CLASSES}\.{extension}\OpenWithProgids"),
                    program.clone(),
                )
            }));
        }
        for tree in trees {
            absent_is_fine(unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(tree)) })?;
        }
        for (key, value) in values {
            absent_is_fine(unsafe {
                RegDeleteKeyValueW(
                    HKEY_CURRENT_USER,
                    &HSTRING::from(key),
                    &HSTRING::from(value),
                )
            })?;
        }
        let icon = data_dir.join(MANIFESTS).join(format!("{id}.png"));
        for path in [icon, data_dir.join(self.manifest_path())] {
            match std::fs::remove_file(&path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(source) => return Err(Error::Write { path, source }),
            }
        }
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
        Ok(())
    }

    fn open_command(&self) -> String {
        let mut line: Vec<String> = self
            .command
            .iter()
            .map(|argument| quoted(argument))
            .collect();
        line.push("\"%1\"".to_owned());
        line.join(" ")
    }
}

fn file_program(id: &str, index: usize) -> String {
    format!("{id}.file{index}")
}

fn url_program(id: &str, index: usize) -> String {
    format!("{id}.url{index}")
}

fn register_protocol(path: &str, name: &str, open: &str) -> Result<bool> {
    let key = Key::create(path)?;
    let mut changed = key.set("", name)?;
    changed |= key.set("URL Protocol", "")?;
    changed |= Key::create(&format!(r"{path}\shell\open\command"))?.set("", open)?;
    Ok(changed)
}

fn owns_or_lacks(scheme: &str, id: &str) -> Result<bool> {
    Ok(match Key::open(HKEY_CLASSES_ROOT, scheme)? {
        None => true,
        Some(key) => key.get(OWNER).as_deref() == Some(id),
    })
}

fn absent_is_fine(status: WIN32_ERROR) -> Result<()> {
    match status {
        ERROR_FILE_NOT_FOUND => Ok(()),
        status => Ok(status.ok()?),
    }
}

fn write(path: &Path, bytes: &[u8]) -> Result<bool> {
    if std::fs::read(path).is_ok_and(|current| current == bytes) {
        return Ok(false);
    }
    rikka_fs::replace(path, bytes).map_err(|source| Error::Write {
        path: path.to_path_buf(),
        source,
    })?;
    Ok(true)
}

fn quoted(argument: &str) -> String {
    format!("\"{}\"", argument.replace('"', "\\\""))
}
