use std::sync::Arc;

use serde_json::json;

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum World {
    #[default]
    Page,
    Isolated(String),
}

impl World {
    pub fn isolated(name: impl Into<String>) -> World {
        World::Isolated(name.into())
    }

    pub(crate) fn name(&self) -> Option<&str> {
        match self {
            World::Page => None,
            World::Isolated(name) => Some(name),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum InjectAt {
    #[default]
    Start,
    End,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Frames {
    #[default]
    All,
    Top,
}

#[must_use]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserScript {
    id: String,
    source: Arc<str>,
    at: InjectAt,
    world: World,
    frames: Frames,
}

impl UserScript {
    pub fn new(id: impl Into<String>, source: impl Into<Arc<str>>) -> UserScript {
        UserScript {
            id: id.into(),
            source: source.into(),
            at: InjectAt::Start,
            world: World::Page,
            frames: Frames::All,
        }
    }

    pub fn inject_at(mut self, at: InjectAt) -> UserScript {
        self.at = at;
        self
    }

    pub fn world(mut self, world: World) -> UserScript {
        self.world = world;
        self
    }

    pub fn frames(mut self, frames: Frames) -> UserScript {
        self.frames = frames;
        self
    }
}

#[must_use]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserStyle {
    id: String,
    source: Arc<str>,
}

impl UserStyle {
    pub fn new(id: impl Into<String>, source: impl Into<Arc<str>>) -> UserStyle {
        UserStyle {
            id: id.into(),
            source: source.into(),
        }
    }
}

#[must_use]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageHandler {
    name: String,
    world: World,
    replies: bool,
}

impl MessageHandler {
    pub fn new(name: impl Into<String>) -> MessageHandler {
        MessageHandler {
            name: name.into(),
            world: World::Page,
            replies: false,
        }
    }

    pub fn world(mut self, world: World) -> MessageHandler {
        self.world = world;
        self
    }

    pub fn with_replies(mut self) -> MessageHandler {
        self.replies = true;
        self
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }
}

#[must_use]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UserContent {
    scripts: Vec<UserScript>,
    styles: Vec<UserStyle>,
    handlers: Vec<MessageHandler>,
}

impl UserContent {
    pub fn new() -> UserContent {
        UserContent::default()
    }

    pub fn script(mut self, script: UserScript) -> UserContent {
        self.scripts.retain(|other| other.id != script.id);
        self.scripts.push(script);
        self
    }

    pub fn style(mut self, style: UserStyle) -> UserContent {
        self.styles.retain(|other| other.id != style.id);
        self.styles.push(style);
        self
    }

    pub fn handler(mut self, handler: MessageHandler) -> UserContent {
        self.handlers
            .retain(|other| (&other.name, &other.world) != (&handler.name, &handler.world));
        self.handlers.push(handler);
        self
    }

    pub fn without(mut self, id: &str) -> UserContent {
        self.scripts.retain(|script| script.id != id);
        self.styles.retain(|style| style.id != id);
        self
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.scripts.is_empty() && self.styles.is_empty() && self.handlers.is_empty()
    }

    pub(crate) fn worlds(&self) -> Vec<&World> {
        let mut worlds: Vec<&World> = Vec::new();
        for handler in &self.handlers {
            if !worlds.contains(&&handler.world) {
                worlds.push(&handler.world);
            }
        }
        worlds
    }

    pub(crate) fn injections(&self) -> Vec<Injection> {
        let bridges = self.worlds().into_iter().map(|world| Injection {
            world: world.clone(),
            source: self.bridge(world),
            live: false,
        });
        let styles = self.styles.iter().map(|style| Injection {
            world: World::isolated(STYLE_WORLD),
            source: style_source(&style.id, &style.source),
            live: true,
        });
        let scripts = self.scripts.iter().map(|script| Injection {
            world: script.world.clone(),
            source: script.wrapped(),
            live: false,
        });
        bridges.chain(styles).chain(scripts).collect()
    }

    pub(crate) fn withdrawn_styles(&self, after: &UserContent) -> Vec<Injection> {
        self.styles
            .iter()
            .filter(|style| after.styles.iter().all(|other| other.id != style.id))
            .map(|style| Injection {
                world: World::isolated(STYLE_WORLD),
                source: style_source(&style.id, ""),
                live: true,
            })
            .collect()
    }

    fn bridge(&self, world: &World) -> String {
        let handlers: Vec<(&str, bool)> = self
            .handlers
            .iter()
            .filter(|handler| handler.world == *world)
            .map(|handler| (handler.name.as_str(), handler.replies))
            .collect();
        BRIDGE
            .replace("BINDING", BINDING)
            .replace("HANDLERS", &json!(handlers).to_string())
    }
}

#[derive(Debug)]
pub(crate) struct Injection {
    pub(crate) world: World,
    pub(crate) source: String,
    pub(crate) live: bool,
}

pub(crate) const BINDING: &str = "rikkaPost";

const STYLE_WORLD: &str = "rikka-style";

const BRIDGE: &str = include_str!("bridge.js");
const STYLE: &str = include_str!("style.js");

fn style_source(id: &str, css: &str) -> String {
    format!("({})({}, {});", STYLE.trim_end(), json!(id), json!(css))
}

impl UserScript {
    fn wrapped(&self) -> String {
        let source = match self.at {
            InjectAt::Start => self.source.to_string(),
            InjectAt::End => format!(
                "if (document.readyState === \"loading\") {{ addEventListener(\"DOMContentLoaded\", () => {{\n{0}\n}}, {{ once: true }}); }} else {{\n{0}\n}}",
                self.source
            ),
        };
        match self.frames {
            Frames::All => source,
            Frames::Top => format!("if (window === window.top) {{\n{source}\n}}"),
        }
    }
}
