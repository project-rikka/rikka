use std::sync::Arc;

use rikka_engine_protocol::messages::{self as wire, user_content};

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

    pub(crate) fn wire(&self) -> String {
        match self {
            World::Page => String::new(),
            World::Isolated(name) => name.clone(),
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

    pub(crate) fn wire(&self) -> wire::UserContent {
        wire::UserContent {
            scripts: self
                .scripts
                .iter()
                .map(|script| user_content::Script {
                    source: script.source.to_string(),
                    world: script.world.wire(),
                    at_end: script.at == InjectAt::End,
                    top_frame_only: script.frames == Frames::Top,
                })
                .collect(),
            styles: self
                .styles
                .iter()
                .map(|style| user_content::Style {
                    id: style.id.clone(),
                    source: style.source.to_string(),
                })
                .collect(),
            handlers: self
                .handlers
                .iter()
                .map(|handler| user_content::Handler {
                    name: handler.name.clone(),
                    world: handler.world.wire(),
                    replies: handler.replies,
                })
                .collect(),
        }
    }
}
