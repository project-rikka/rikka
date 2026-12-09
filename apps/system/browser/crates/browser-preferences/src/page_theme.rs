use rikka_settings::{Key, Schema};

use crate::Preferences;

const PAGE_THEME: &str = "page-theme";
const PAGE_THEME_EXCEPTIONS: &str = "page-theme-exceptions";

impl Preferences {
    pub fn page_theme(&self) -> bool {
        self.observers.read();
        self.settings.borrow().get(PAGE_THEME)
    }

    pub fn set_page_theme(&self, on: bool) {
        self.put::<bool>(PAGE_THEME, on);
    }

    pub fn page_theme_exceptions(&self) -> Vec<String> {
        self.observers.read();
        self.settings.borrow().get(PAGE_THEME_EXCEPTIONS)
    }

    pub fn set_page_theme_exception(&self, site: &str, excepted: bool) {
        let mut sites = self.page_theme_exceptions();
        sites.retain(|candidate| candidate != site);
        if excepted && !site.is_empty() {
            sites.push(site.to_owned());
            sites.sort();
        }
        self.put::<Vec<String>>(PAGE_THEME_EXCEPTIONS, sites);
    }
}

pub(super) fn keys(schema: Schema) -> Schema {
    schema
        .key(Key::bool(PAGE_THEME, false).summary("Recolour web pages to follow the system theme"))
        .key(Key::list(PAGE_THEME_EXCEPTIONS, []).summary("Sites kept in their own colours"))
}
