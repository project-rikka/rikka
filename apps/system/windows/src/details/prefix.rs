use std::path::PathBuf;

use rikka_app::prelude::*;
use rikka_dialog::{Chooser, ChooserResponse};
use rikka_widgets::{column, row};
use windows_prefix::{
    Access, DllMode, DriveLetter, Grant, GrantTarget, Metadata, PrefixId, UserFolder,
    WindowsSettings, WindowsVersion,
};

use crate::load::{Load, loading};
use crate::manager::Manager;
use crate::services::failed;
use crate::widgets::{failure, icon_button, labelled, note};

const PICKER: f32 = 200.0;
const DLL_NAME: f32 = 220.0;
const DEFAULT_DPI: u32 = 96;
const DPI_RANGE: std::ops::RangeInclusive<f32> = 72.0..=480.0;
const RESERVED_DRIVES: [char; 4] = ['c', 's', 't', 'z'];
const MODES: [DllMode; 5] = [
    DllMode::Native,
    DllMode::Builtin,
    DllMode::NativeBuiltin,
    DllMode::BuiltinNative,
    DllMode::Disabled,
];
const VERSIONS: [Option<WindowsVersion>; 3] = [
    None,
    Some(WindowsVersion::Windows10),
    Some(WindowsVersion::Windows11),
];
const ACCESS: [Access; 2] = [Access::ReadOnly, Access::ReadWrite];

struct Dll {
    name: TextDocument,
    mode: DllMode,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Loaded {
    metadata: Metadata,
    initialized: bool,
}

pub(crate) struct PrefixForm {
    pub(crate) id: PrefixId,
    loaded: Load<Loaded>,
    version: Option<WindowsVersion>,
    dpi: Option<u32>,
    dlls: Vec<Dll>,
    grants: Vec<Grant>,
    pending: bool,
    applying: bool,
    error: Option<String>,
}

impl std::fmt::Debug for PrefixForm {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PrefixForm")
            .field("id", &self.id)
            .field("pending", &self.pending)
            .finish_non_exhaustive()
    }
}

impl PrefixForm {
    pub(crate) fn new(id: PrefixId) -> PrefixForm {
        PrefixForm {
            id,
            loaded: Load::Loading,
            version: None,
            dpi: None,
            dlls: Vec::new(),
            grants: Vec::new(),
            pending: false,
            applying: false,
            error: None,
        }
    }

    fn fill(&mut self, loaded: Loaded) {
        let settings = &loaded.metadata.settings;
        self.version = settings.version;
        self.dpi = settings.dpi;
        self.dlls = settings
            .dll_overrides
            .iter()
            .map(|(name, mode)| Dll {
                name: TextDocument::new(name),
                mode: *mode,
            })
            .collect();
        self.grants = loaded.metadata.grants.clone();
        self.loaded = Load::Ready(loaded);
    }

    fn settings(&self) -> WindowsSettings {
        WindowsSettings {
            version: self.version,
            dll_overrides: self
                .dlls
                .iter()
                .map(|dll| (dll.name.text().trim().to_lowercase(), dll.mode))
                .filter(|(name, _)| !name.is_empty())
                .collect(),
            dpi: self.dpi,
        }
    }
}

enum Applied {
    Done(Box<Metadata>),
    Busy,
}

impl Manager {
    fn prefix_form(&mut self) -> Option<&mut PrefixForm> {
        self.details.as_mut().map(|details| &mut details.prefix)
    }

    pub(crate) fn load_prefix_form(&mut self) {
        let (Some(services), Some(id)) = (
            self.services(),
            self.prefix_form().map(|form| form.id.clone()),
        ) else {
            return;
        };
        spawn_blocking(
            move || {
                let prefix = services.prefixes.get(&id).map_err(failed)?;
                Ok(Loaded {
                    metadata: prefix.metadata().map_err(failed)?,
                    initialized: prefix.is_initialized(),
                })
            },
            |manager: &mut Manager, loaded: Result<Loaded, String>| {
                if let Some(form) = manager.prefix_form() {
                    match loaded {
                        Ok(loaded) => form.fill(loaded),
                        Err(error) => form.loaded = Load::Failed(error),
                    }
                }
            },
        );
    }

    pub(crate) fn prefix_stopped(&mut self, prefix: &PrefixId) {
        let waiting = self
            .details
            .as_ref()
            .is_some_and(|details| &details.prefix.id == prefix && details.prefix.pending);
        if waiting && !self.sessions.is_prefix_running(prefix) {
            self.apply_prefix();
        }
        self.reload_prefixes();
    }

    fn apply_prefix(&mut self) {
        motion::reshape();
        let Some(services) = self.services() else {
            return;
        };
        let Some(form) = self.details.as_ref().map(|details| &details.prefix) else {
            return;
        };
        let id = form.id.clone();
        let settings = form.settings();
        let grants = form.grants.clone();
        let running = self.sessions.is_prefix_running(&id);
        let Some(form) = self.prefix_form() else {
            return;
        };
        form.error = None;
        if running {
            form.pending = true;
            return;
        }
        form.applying = true;
        spawn_blocking(
            move || -> Result<Applied, String> {
                let prefix = services.prefixes.get(&id).map_err(failed)?;
                let Some(lock) = prefix.try_lock_exclusive().map_err(failed)? else {
                    return Ok(Applied::Busy);
                };
                lock.set_grants(grants).map_err(failed)?;
                if prefix.is_initialized() {
                    lock.apply_settings(&settings).map_err(failed)?;
                }
                Ok(Applied::Done(Box::new(prefix.metadata().map_err(failed)?)))
            },
            |manager: &mut Manager, applied: Result<Applied, String>| {
                let Some(form) = manager.prefix_form() else {
                    return;
                };
                form.applying = false;
                match applied {
                    Ok(Applied::Done(metadata)) => {
                        form.pending = false;
                        if let Load::Ready(loaded) = &mut form.loaded {
                            loaded.metadata = *metadata;
                        }
                    }
                    Ok(Applied::Busy) => form.pending = true,
                    Err(error) => form.error = Some(error),
                }
            },
        );
    }

    fn set_windows_version(&mut self, at: usize) {
        if let Some(form) = self.prefix_form() {
            form.version = VERSIONS.get(at).copied().flatten();
        }
        self.apply_prefix();
    }

    fn set_custom_dpi(&mut self, on: bool) {
        if let Some(form) = self.prefix_form() {
            form.dpi = on.then_some(DEFAULT_DPI);
        }
        self.apply_prefix();
    }

    fn set_dpi(&mut self, value: f32) {
        if let Some(form) = self.prefix_form() {
            form.dpi = Some(value.round() as u32);
        }
        self.apply_prefix();
    }

    fn add_dll(&mut self) {
        motion::reshape();
        if let Some(form) = self.prefix_form() {
            form.dlls.push(Dll {
                name: TextDocument::new(""),
                mode: DllMode::NativeBuiltin,
            });
        }
    }

    fn set_dll_mode(&mut self, at: usize, mode: DllMode) {
        if let Some(dll) = self.prefix_form().and_then(|form| form.dlls.get_mut(at)) {
            dll.mode = mode;
        }
        self.commit_dlls();
    }

    fn remove_dll(&mut self, at: usize) {
        motion::reshape();
        if let Some(form) = self.prefix_form()
            && at < form.dlls.len()
        {
            form.dlls.remove(at);
        }
        self.commit_dlls();
    }

    fn commit_dlls(&mut self) {
        let changed = self.details.as_ref().is_some_and(|details| {
            let form = &details.prefix;
            form.loaded.ready().is_none_or(|loaded| {
                loaded.metadata.settings.dll_overrides != form.settings().dll_overrides
            })
        });
        if changed {
            self.apply_prefix();
        }
    }

    fn add_grant(&mut self) {
        let chooser = Chooser::open(tr!("windows.prefix.grant-title").to_string())
            .parent(window_identifier())
            .directory(true);
        spawn_blocking(
            move || chooser.run().map_err(failed),
            |manager: &mut Manager, picked: Result<ChooserResponse, String>| match picked {
                Ok(ChooserResponse::Files(folders)) => {
                    if let Some(folder) = folders.into_iter().next() {
                        manager.grant(folder);
                    }
                }
                Ok(ChooserResponse::Cancelled) => {}
                Err(error) => {
                    if let Some(form) = manager.prefix_form() {
                        form.error = Some(error);
                    }
                }
            },
        );
    }

    fn grant(&mut self, folder: PathBuf) {
        motion::reshape();
        let Some(form) = self.prefix_form() else {
            return;
        };
        let Some(letter) = free_drive(&form.grants) else {
            form.error = Some(tr!("windows.prefix.no-drive").to_string());
            return;
        };
        form.grants.push(Grant {
            host_path: folder,
            access: Access::ReadWrite,
            target: GrantTarget::Drive(letter),
        });
        self.apply_prefix();
    }

    fn set_grant_access(&mut self, at: usize, access: Access) {
        if let Some(grant) = self.prefix_form().and_then(|form| form.grants.get_mut(at)) {
            grant.access = access;
        }
        self.apply_prefix();
    }

    fn set_grant_target(&mut self, at: usize, target: GrantTarget) {
        if let Some(grant) = self.prefix_form().and_then(|form| form.grants.get_mut(at)) {
            grant.target = target;
        }
        self.apply_prefix();
    }

    fn remove_grant(&mut self, at: usize) {
        motion::reshape();
        if let Some(form) = self.prefix_form()
            && at < form.grants.len()
        {
            form.grants.remove(at);
        }
        self.apply_prefix();
    }
}

fn drives() -> Vec<DriveLetter> {
    ('d'..='y')
        .filter(|letter| !RESERVED_DRIVES.contains(letter))
        .filter_map(|letter| DriveLetter::new(letter).ok())
        .collect()
}

fn free_drive(grants: &[Grant]) -> Option<DriveLetter> {
    drives().into_iter().find(|letter| {
        !grants
            .iter()
            .any(|grant| grant.target == GrantTarget::Drive(*letter))
    })
}

fn targets() -> Vec<GrantTarget> {
    UserFolder::ALL
        .into_iter()
        .map(GrantTarget::UserFolder)
        .chain(drives().into_iter().map(GrantTarget::Drive))
        .collect()
}

fn target_label(target: GrantTarget) -> Label {
    match target {
        GrantTarget::Drive(letter) => {
            tr!("windows.prefix.drive", letter = letter.to_string().as_str())
        }
        GrantTarget::UserFolder(folder) => match folder {
            UserFolder::AppData => tr!("windows.prefix.folder-appdata"),
            UserFolder::Desktop => tr!("windows.prefix.folder-desktop"),
            UserFolder::Documents => tr!("windows.prefix.folder-documents"),
            UserFolder::Downloads => tr!("windows.prefix.folder-downloads"),
            UserFolder::Music => tr!("windows.prefix.folder-music"),
            UserFolder::Pictures => tr!("windows.prefix.folder-pictures"),
            UserFolder::Videos => tr!("windows.prefix.folder-videos"),
            UserFolder::Templates => tr!("windows.prefix.folder-templates"),
        },
    }
}

fn version_label(version: Option<WindowsVersion>) -> Label {
    match version {
        None => tr!("windows.prefix.version-default"),
        Some(WindowsVersion::Windows10) => tr!("windows.prefix.version-10"),
        Some(WindowsVersion::Windows11) => tr!("windows.prefix.version-11"),
    }
}

fn mode_label(mode: DllMode) -> Label {
    match mode {
        DllMode::Native => tr!("windows.prefix.dll-native"),
        DllMode::Builtin => tr!("windows.prefix.dll-builtin"),
        DllMode::NativeBuiltin => tr!("windows.prefix.dll-native-builtin"),
        DllMode::BuiltinNative => tr!("windows.prefix.dll-builtin-native"),
        DllMode::Disabled => tr!("windows.prefix.dll-disabled"),
    }
}

fn access_label(access: Access) -> Label {
    match access {
        Access::ReadOnly => tr!("windows.prefix.read-only"),
        Access::ReadWrite => tr!("windows.prefix.read-write"),
    }
}

fn dll_rows(form: &PrefixForm) -> Element {
    let rows: Vec<Element> = form
        .dlls
        .iter()
        .enumerate()
        .map(|(at, dll)| {
            row! {
                text_field(&dll.name)
                    .placeholder(tr!("windows.prefix.dll-name"))
                    .on_change(|| {})
                    .on_blur(Manager::commit_dlls)
                    .on_submit(Manager::commit_dlls)
                    .width(Length::px(DLL_NAME));
                combo(MODES.iter().position(|mode| *mode == dll.mode))
                    .options(MODES.map(mode_label))
                    .on_select(move |manager: &mut Manager, chosen: usize| {
                        manager.set_dll_mode(at, MODES.get(chosen).copied().unwrap_or(DllMode::NativeBuiltin));
                    })
                    .grow(1.0);
                icon_button(MaterialSymbol::CLOSE, tr!("windows.action.remove"), move |manager: &mut Manager| manager.remove_dll(at));
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width()
            .build()
            .keyed(("dll", at))
        })
        .collect();
    column! {
        column_of(rows).gap(Space::SNUG).fill_width();
        button(labelled(MaterialSymbol::ADD, tr!("windows.prefix.add-dll")))
            .ghost()
            .small()
            .on_press(Manager::add_dll)
            .align_self(Align::Start);
    }
    .gap(Space::SNUG)
    .fill_width()
    .any()
}

fn grant_rows(form: &PrefixForm) -> Element {
    let choices = targets();
    let rows: Vec<Element> = form
        .grants
        .iter()
        .enumerate()
        .map(|(at, grant)| {
            let offered = choices.clone();
            row! {
                icon(MaterialSymbol::FOLDER).extent(Length::px(18.0)).color(palette().text_muted);
                text(grant.host_path.display().to_string()).label().no_wrap().grow(1.0).min_width(0.0);
                segmented(ACCESS.iter().position(|access| *access == grant.access).unwrap_or_default())
                    .segments(ACCESS.map(access_label))
                    .on_select(move |manager: &mut Manager, chosen: usize| {
                        manager.set_grant_access(at, ACCESS.get(chosen).copied().unwrap_or(Access::ReadOnly));
                    })
                    .width(Length::px(PICKER + 40.0));
                combo(choices.iter().position(|target| *target == grant.target))
                    .options(choices.iter().map(|target| target_label(*target)))
                    .on_select(move |manager: &mut Manager, chosen: usize| {
                        if let Some(target) = offered.get(chosen) {
                            manager.set_grant_target(at, *target);
                        }
                    })
                    .width(Length::px(PICKER));
                icon_button(MaterialSymbol::CLOSE, tr!("windows.action.remove"), move |manager: &mut Manager| manager.remove_grant(at));
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width()
            .build()
            .keyed(("grant", grant.host_path.clone()))
        })
        .collect();
    column! {
        column_of(rows).gap(Space::SNUG).fill_width();
        button(labelled(MaterialSymbol::CREATE_NEW_FOLDER, tr!("windows.prefix.add-grant")))
            .ghost()
            .small()
            .on_press(Manager::add_grant)
            .align_self(Align::Start);
    }
    .gap(Space::SNUG)
    .fill_width()
    .any()
}

pub(crate) fn view(form: &PrefixForm, prefix_name: &str) -> Element {
    loading(&form.loaded, |loaded| {
        let status = match (form.pending, form.applying) {
            (true, _) => Some(motion::unfold(
                "pending",
                note(
                    MaterialSymbol::SCHEDULE,
                    palette().warning,
                    tr!("windows.prefix.pending"),
                ),
            )),
            (false, true) => Some(motion::unfold(
                "applying",
                note(
                    MaterialSymbol::SYNC,
                    palette().text_muted,
                    tr!("windows.prefix.applying"),
                ),
            )),
            (false, false) => None,
        };
        let uninitialized = (!loaded.initialized).then(|| {
            motion::unfold(
                "uninitialized",
                note(
                    MaterialSymbol::INFO,
                    palette().text_muted,
                    tr!("windows.prefix.uninitialized"),
                ),
            )
        });
        let dpi = form.dpi.map(|dpi| {
            container(
                slider(dpi as f32)
                    .range(DPI_RANGE)
                    .step(12.0)
                    .on_commit(Manager::set_dpi)
                    .width(Length::px(PICKER + 80.0)),
            )
            .align_x(Align::End)
            .fill_width()
        });
        column! {
            text(tr!("windows.prefix.about", name = prefix_name)).caption().muted().fill_width();
            status;
            uninitialized;
            failure("prefix-error", form.error.as_deref());
            section(
                tr!("windows.prefix.windows"),
                column! {
                    field(
                        tr!("windows.prefix.version"),
                        segmented(VERSIONS.iter().position(|version| *version == form.version).unwrap_or_default())
                            .segments(VERSIONS.map(version_label))
                            .on_select(Manager::set_windows_version)
                            .width(Length::px(PICKER + 80.0)),
                    );
                    field(
                        tr!("windows.prefix.dpi", dpi = &form.dpi.unwrap_or(DEFAULT_DPI).to_string()),
                        switch(form.dpi.is_some()).on_toggle(Manager::set_custom_dpi),
                    );
                    collapsible(dpi).lead(Space::SNUG).fill_width();
                }
                .gap(Space::NORMAL)
                .fill_width(),
            );
            section(tr!("windows.prefix.dlls"), dll_rows(form));
            section(tr!("windows.prefix.grants"), grant_rows(form));
        }
        .gap(Space::NORMAL)
        .fill_width()
    })
}
