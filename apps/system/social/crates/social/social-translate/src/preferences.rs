use rikka_languages::Language;
use rikka_settings::{Key, Schema, Value};
use rikka_translators::{Engine, interface_language};

const DOMAIN: &str = "rikka.social";
const TARGET: &str = "translate-target";
const ENGINE: &str = "translate-engine";
const AUTOMATIC: &str = "translate-automatic";
const AUTOMATIC_SERVICES: [&str; 1] = ["x"];

#[derive(Debug)]
pub struct Preferences(rikka_settings::seam::Preferences);

impl Preferences {
    #[must_use]
    pub fn open() -> Preferences {
        Preferences(rikka_settings::seam::Preferences::open(Self::schema()))
    }

    #[must_use]
    pub fn schema() -> Schema {
        Schema::new(DOMAIN)
            .summary("Social")
            .key(
                Key::string(TARGET, "")
                    .summary("Language posts are translated into; empty follows the interface"),
            )
            .key(
                Key::string(ENGINE, Engine::default().id())
                    .choices(Engine::all().map(Engine::id))
                    .summary("Translation service"),
            )
            .key(
                Key::list(
                    AUTOMATIC,
                    AUTOMATIC_SERVICES.map(|service| Value::String(service.to_owned())),
                )
                .summary("Services whose posts in other languages are translated automatically"),
            )
    }

    #[must_use]
    pub fn target(&self) -> Option<Language> {
        Language::lookup(&self.0.get::<String>(TARGET))
    }

    #[must_use]
    pub fn translates_into(&self) -> Language {
        self.target().unwrap_or_else(interface_language)
    }

    pub fn set_target(&mut self, target: Option<Language>) {
        let tag = target.map(|language| language.tag().to_owned());
        self.0.set(TARGET, tag.unwrap_or_default());
    }

    #[must_use]
    pub fn engine(&self) -> Engine {
        Engine::from_id(&self.0.get::<String>(ENGINE)).unwrap_or_default()
    }

    pub fn set_engine(&mut self, engine: Engine) {
        self.0.set(ENGINE, engine.id());
    }

    #[must_use]
    pub fn automatic(&self, service: &str) -> bool {
        self.0
            .get::<Vec<String>>(AUTOMATIC)
            .iter()
            .any(|listed| listed == service)
    }

    pub fn set_automatic(&mut self, service: &str, on: bool) {
        let mut listed = self.0.get::<Vec<String>>(AUTOMATIC);
        listed.retain(|candidate| candidate != service);
        if on {
            listed.push(service.to_owned());
            listed.sort();
        }
        self.0.set(AUTOMATIC, listed);
    }
}
