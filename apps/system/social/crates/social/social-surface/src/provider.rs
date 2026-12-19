use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::error::Error;
use std::path::Path;

use rikka_dirs::Paths;

use crate::{Opener, Surface, Translations};

pub type Catalogs = &'static [(&'static str, &'static str)];

pub type Opened = Result<Box<dyn Surface>, Box<dyn Error>>;

#[derive(Debug)]
pub struct Provider {
    pub catalogs: &'static [Catalogs],
    pub open: fn(&Context) -> Opened,
}

#[derive(Debug)]
pub struct Context<'a> {
    paths: &'a Paths,
    opener: &'a Opener,
    translations: &'a Translations,
    shared: RefCell<HashMap<TypeId, Box<dyn Any>>>,
}

impl<'a> Context<'a> {
    #[must_use]
    pub fn new(paths: &'a Paths, opener: &'a Opener, translations: &'a Translations) -> Self {
        Context {
            paths,
            opener,
            translations,
            shared: RefCell::new(HashMap::new()),
        }
    }

    #[must_use]
    pub fn state(&self) -> &Path {
        self.paths.state_dir()
    }

    #[must_use]
    pub fn cache(&self) -> &Path {
        self.paths.cache_dir()
    }

    #[must_use]
    pub fn opener(&self) -> Opener {
        self.opener.clone()
    }

    #[must_use]
    pub fn translations(&self) -> Translations {
        self.translations.clone()
    }

    pub fn shared<T: Clone + 'static, E>(
        &self,
        open: impl FnOnce() -> Result<T, E>,
    ) -> Result<T, E> {
        let key = TypeId::of::<T>();
        if let Some(value) = self
            .shared
            .borrow()
            .get(&key)
            .and_then(|value| value.downcast_ref::<T>())
        {
            return Ok(value.clone());
        }
        let value = open()?;
        self.shared
            .borrow_mut()
            .insert(key, Box::new(value.clone()));
        Ok(value)
    }
}
