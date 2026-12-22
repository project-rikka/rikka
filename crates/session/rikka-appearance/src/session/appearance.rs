use rikka_settings::Store;
use rikka_settings::session::appearance::{self, Background};
use rikka_theme::{
    Accent, MaterialYou, Result, Shadows, Theme, ThemeRegistry, ThemeSpec, Translucency,
};

use crate::session::{dress, read};

#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct Appearance {
    slug: String,
    accent: Accent,
    preview: String,
    revision: i64,
    material: MaterialYou,
    background: Background,
    glaze: Translucency,
    shadows: Option<Shadows>,
}

impl Appearance {
    pub fn read(store: &Store) -> Appearance {
        Appearance {
            slug: store.get::<String>(appearance::THEME).unwrap_or_default(),
            accent: read::accent(store),
            preview: store
                .get::<String>(appearance::THEME_PREVIEW)
                .unwrap_or_default(),
            revision: store.get::<i64>(appearance::THEME_REVISION).unwrap_or(0),
            material: read::material(store),
            background: store.choice(appearance::BACKGROUND),
            glaze: read::glaze(store),
            shadows: read::shadows(store),
        }
    }

    pub fn current() -> Appearance {
        match Store::open(appearance::schema()) {
            Ok(store) => Appearance::read(&store),
            Err(error) => {
                tracing::debug!("failed to read appearance settings: {error}");
                Appearance {
                    slug: String::new(),
                    accent: Accent::Theme,
                    preview: String::new(),
                    revision: 0,
                    material: MaterialYou::default(),
                    background: Background::default(),
                    glaze: Translucency::opaque(),
                    shadows: None,
                }
            }
        }
    }

    pub fn update(&mut self, store: &Store) -> Option<Theme> {
        let current = Appearance::read(store);
        let theme_changed = current.changes_theme_of(self);
        *self = current;
        theme_changed.then(|| self.theme())
    }

    pub fn theme(&self) -> Theme {
        Theme::from_spec(&self.spec())
            .with_translucency(self.glaze)
            .with_shadows(self.shadows)
    }

    fn spec(&self) -> ThemeSpec {
        let worn = match self.previewed() {
            Some(preview) => preview.accented(self.accent),
            None => {
                let chosen = ThemeRegistry::named(&self.slug, self.material);
                match MaterialYou::names(&self.slug) {
                    true => chosen,
                    false => chosen.accented(self.accent),
                }
            }
        };
        dress::dressed(worn, self.background)
    }

    fn previewed(&self) -> Option<ThemeSpec> {
        if self.preview.is_empty() {
            return None;
        }
        ThemeSpec::from_toml_str(&self.preview)
            .inspect_err(|error| tracing::warn!("failed to read the theme being tried on: {error}"))
            .ok()
    }

    pub fn slug(&self) -> &str {
        &self.slug
    }

    pub fn accent(&self) -> Accent {
        self.accent
    }

    pub fn material(&self) -> MaterialYou {
        self.material
    }

    pub fn registry(&self) -> Result<ThemeRegistry> {
        ThemeRegistry::discover(self.material)
    }

    fn changes_theme_of(&self, previous: &Appearance) -> bool {
        self.slug != previous.slug
            || self.accent != previous.accent
            || self.preview != previous.preview
            || self.revision != previous.revision
            || self.background != previous.background
            || self.glaze != previous.glaze
            || self.shadows != previous.shadows
            || (self.material != previous.material && MaterialYou::names(&self.slug))
    }
}
