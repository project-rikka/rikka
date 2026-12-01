use rikka_settings::catalog::Entry;
use rikka_settings::{Catalog, Layers, Source, Store, Value};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SettingId {
    pub domain: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Setting {
    pub id: SettingId,
    pub instance: Option<String>,
    pub key: String,
    pub source: Source,
    pub user: Option<Value>,
    pub beneath: Value,
    pub beneath_source: Source,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Survey {
    settings: Vec<Setting>,
}

impl Setting {
    #[must_use]
    pub fn is_changed(&self) -> bool {
        !self.source.is_locked()
            && self
                .user
                .as_ref()
                .is_some_and(|value| *value != self.beneath)
    }

    #[must_use]
    pub fn is_locked(&self) -> bool {
        self.source.is_locked()
    }
}

impl Survey {
    pub fn read(catalog: &Catalog, layers: &Layers) -> rikka_settings::Result<Self> {
        let mut settings = Vec::new();
        for entry in catalog.entries() {
            let (store, _) = entry.open(layers.clone())?;
            settings.extend(settings_of(entry, &store));
        }
        Ok(Self { settings })
    }

    #[must_use]
    pub fn settings(&self) -> &[Setting] {
        &self.settings
    }

    pub fn changed(&self) -> impl Iterator<Item = &Setting> {
        self.settings.iter().filter(|setting| setting.is_changed())
    }

    #[must_use]
    pub fn find(&self, id: &SettingId) -> Option<&Setting> {
        self.settings.iter().find(|setting| setting.id == *id)
    }
}

fn settings_of<'a>(entry: &'a Entry, store: &'a Store) -> impl Iterator<Item = Setting> + 'a {
    store
        .schema()
        .keys()
        .iter()
        .filter(|key| key.is_preference())
        .filter_map(move |key| {
            let name = key.name();
            let setting = entry.setting(name)?;
            let resolved = store.resolve(name).ok()?;
            let beneath = store.beneath_user(name).ok()?;
            Some(Setting {
                id: SettingId {
                    domain: entry.domain().to_owned(),
                    name: name.to_owned(),
                },
                instance: setting.instance.map(str::to_owned),
                key: setting.key.name().to_owned(),
                source: resolved.source,
                user: store.user_values().get(name).cloned(),
                beneath: beneath.value.clone(),
                beneath_source: beneath.source,
            })
        })
}
