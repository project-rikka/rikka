use std::collections::BTreeSet;

use rikka_nixos_layout::input::Addon;

use crate::{
    FALLBACK_RELEASE,
    catalog::{Catalog, Offer},
    gpu::{Gpu, GpuVendor, NvidiaDriver},
    keyboard::{KEYBOARDS, Keyboard},
    locale::{LOCALES, Locale},
    restore::{Restored, Start},
    rikka::suggested_addons,
    secret::Secret,
    storage::Storage,
};

#[derive(Clone, Debug)]
pub struct Answers {
    pub start: Start,
    pub backup_path: String,
    pub backup_passphrase: Secret,
    pub repository: String,
    pub restored: Option<Restored>,
    pub restore_problem: Option<String>,

    pub locale: &'static Locale,
    pub english_messages: bool,
    pub keyboard: &'static Keyboard,
    pub addons: Vec<String>,
    pub timezone: String,

    pub storage: Storage,

    pub hostname: String,
    pub username: String,
    pub full_name: String,
    pub password: Secret,
    pub password_confirm: Secret,
    pub set_root_password: bool,
    pub root_password: Secret,
    pub root_password_confirm: Secret,

    pub allow_unfree: bool,
    pub openssh: bool,
    pub ssh_password_auth: bool,
    pub nvidia: bool,
    pub sudo_rs: bool,

    pub catalog: Catalog,
    pub apps: BTreeSet<String>,

    pub release: String,
    pub gpus: Vec<Gpu>,
}

impl Default for Answers {
    fn default() -> Self {
        Self {
            start: Start::default(),
            backup_path: String::new(),
            backup_passphrase: Secret::new(),
            repository: String::new(),
            restored: None,
            restore_problem: None,

            locale: &LOCALES[0],
            english_messages: false,
            keyboard: &KEYBOARDS[0],
            addons: Vec::new(),
            timezone: "UTC".to_owned(),

            storage: Storage::default(),

            hostname: "nixos".to_owned(),
            username: String::new(),
            full_name: String::new(),
            password: Secret::new(),
            password_confirm: Secret::new(),
            set_root_password: false,
            root_password: Secret::new(),
            root_password_confirm: Secret::new(),

            allow_unfree: false,
            openssh: true,
            ssh_password_auth: false,
            nvidia: false,
            sudo_rs: false,

            catalog: Catalog::default(),
            apps: BTreeSet::new(),

            release: FALLBACK_RELEASE.to_owned(),
            gpus: Vec::new(),
        }
    }
}

impl Answers {
    #[must_use]
    pub fn password_file(&self) -> String {
        format!("{}/{}", crate::SECRETS_DIR, self.username)
    }

    #[must_use]
    pub fn root_password_file() -> String {
        format!("{}/root", crate::SECRETS_DIR)
    }

    pub fn choose_locale(&mut self, locale: &'static Locale) {
        if locale == self.locale {
            return;
        }
        self.locale = locale;
        self.keyboard = Keyboard::for_locale(locale);
        self.addons = suggested_addons(locale);
    }

    pub fn choose_input_method(&mut self, addon: &Addon, chosen: bool) {
        let listed = self.addons.iter().any(|package| package == addon.package);
        match (chosen, listed) {
            (true, false) => self.addons.push(addon.package.to_owned()),
            (false, true) => self.addons.retain(|package| package != addon.package),
            _ => {}
        }
    }

    pub fn input_methods(&self) -> impl Iterator<Item = &'static Addon> + '_ {
        self.addons
            .iter()
            .filter_map(|package| Addon::packaged(package))
            .filter(|addon| addon.method.is_some())
    }

    pub fn offer(&mut self, catalog: Catalog) {
        self.apps = catalog
            .optional()
            .filter(|component| component.offer == Offer::Selected)
            .map(|component| component.id.clone())
            .collect();
        self.catalog = catalog;
    }

    pub fn choose_app(&mut self, id: &str, chosen: bool) {
        let optional = self
            .catalog
            .find(id)
            .is_some_and(|component| component.offer != Offer::Required);
        if !optional {
            return;
        }
        match chosen {
            true => self.apps.insert(id.to_owned()),
            false => self.apps.remove(id),
        };
    }

    #[must_use]
    pub fn has_gpu(&self, vendor: GpuVendor) -> bool {
        self.gpus.iter().any(|gpu| gpu.vendor == vendor)
    }

    #[must_use]
    pub fn nvidia_offer(&self) -> Option<NvidiaDriver> {
        let drivers: Option<Vec<NvidiaDriver>> = self
            .gpus
            .iter()
            .filter(|gpu| gpu.vendor == GpuVendor::Nvidia)
            .map(|gpu| NvidiaDriver::for_device(gpu.device))
            .collect();
        drivers?.into_iter().reduce(NvidiaDriver::older)
    }

    #[must_use]
    pub fn nvidia_driver(&self) -> Option<NvidiaDriver> {
        self.nvidia.then(|| self.nvidia_offer()).flatten()
    }

    #[must_use]
    pub fn early_kms(&self) -> Vec<&str> {
        let mut modules: Vec<&str> = self.gpus.iter().filter_map(Gpu::early_kms).collect();
        modules.sort_unstable();
        modules.dedup();
        modules
    }

    #[must_use]
    pub fn graphics(&self) -> Vec<String> {
        let nvidia = self.nvidia_driver();
        self.gpus
            .iter()
            .map(|gpu| {
                let with = match gpu.vendor {
                    GpuVendor::Nvidia => nvidia.map_or("nouveau", NvidiaDriver::label),
                    GpuVendor::Intel => "Mesa, intel-media-driver",
                    GpuVendor::Amd | GpuVendor::Other => "Mesa",
                };
                format!("{}: {with}", gpu.model)
            })
            .collect()
    }
}
