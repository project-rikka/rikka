use std::cell::RefCell;

use rikka_appearance::Appearance;
use rikka_theme::Theme;
use rikka_web::{ColorScheme, Restyler, SystemAppearance};

use crate::browser::Browser;
use browser_model::ProfileKey;

#[derive(Debug)]
pub(crate) struct PageLook {
    session: RefCell<Theme>,
}

impl PageLook {
    pub(crate) fn new() -> PageLook {
        PageLook {
            session: RefCell::new(Appearance::current().theme()),
        }
    }
}

pub(crate) fn private_theme() -> Theme {
    Theme::dark()
}

impl Browser {
    fn page_theme_of(&self, key: ProfileKey) -> Theme {
        match key {
            ProfileKey::Private => private_theme(),
            ProfileKey::Persistent(_) => self.look().session.borrow().clone(),
        }
    }

    fn pages_themed(&self, key: ProfileKey, theme: &Theme) -> bool {
        let scheme_fits = match self.engine_settings(key).color_scheme {
            ColorScheme::System => true,
            ColorScheme::Light => !theme.is_dark(),
            ColorScheme::Dark => theme.is_dark(),
        };
        self.preferences().page_theme() && scheme_fits
    }

    pub(crate) fn web_appearance(&self, key: ProfileKey) -> SystemAppearance {
        let theme = self.page_theme_of(key);
        browser_restyle::system_appearance(&theme, self.pages_themed(key, &theme))
    }

    pub(crate) fn web_restyler(&self, key: ProfileKey) -> Option<Restyler> {
        let theme = self.page_theme_of(key);
        if !self.pages_themed(key, &theme) {
            return None;
        }
        let exceptions = self.preferences().page_theme_exceptions();
        browser_restyle::restyler(&theme, &exceptions)
            .inspect_err(|error| tracing::warn!(%error, "failed to prepare the page theme"))
            .ok()
    }

    pub(crate) fn follow_theme(&self, theme: Theme) {
        if *self.look().session.borrow() == theme {
            return;
        }
        *self.look().session.borrow_mut() = theme;
        self.restyle_engines();
    }

    pub(crate) fn set_page_theme(&self, on: bool) {
        self.preferences().set_page_theme(on);
        self.restyle_engines();
    }

    pub(crate) fn set_page_theme_exception(&self, site: &str, excepted: bool) {
        self.preferences().set_page_theme_exception(site, excepted);
        for (key, runtime) in self.live_engines() {
            runtime.set_restyler(self.web_restyler(key).as_ref());
        }
    }

    pub(crate) fn page_theme_excepts(&self, site: &str) -> bool {
        self.preferences()
            .page_theme_exceptions()
            .iter()
            .any(|excepted| browser_pages::covers(excepted, site))
    }

    fn restyle_engines(&self) {
        for (key, runtime) in self.live_engines() {
            runtime.set_preferences(&self.web_preferences(key));
            runtime.set_restyler(self.web_restyler(key).as_ref());
        }
    }
}
