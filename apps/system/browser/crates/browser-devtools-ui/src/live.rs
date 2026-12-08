use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use browser_devtools::{
    Accessibility, ActorId, Animations, BreakpointList, Client, Console, Globals, Inspector,
    ManifestFront, Memory, NetworkContent, NetworkParent, Perf, Root, StyleSheets, TabDescriptor,
    TargetConfiguration, TargetForm, Thread, ThreadConfiguration, Tools, Watcher,
};
use rikka_app::prelude::*;

use crate::dock::{Dock, ToolboxKey};
use crate::toolbox::Toolbox;

#[derive(Clone, Debug)]
pub(crate) struct Base {
    pub(crate) client: Client,
    pub(crate) root: Root,
    pub(crate) globals: Globals,
    pub(crate) descriptor: TabDescriptor,
    pub(crate) watcher: Watcher,
    pub(crate) configuration: Option<TargetConfiguration>,
    pub(crate) thread_configuration: Option<ThreadConfiguration>,
    pub(crate) breakpoints: Option<BreakpointList>,
    pub(crate) network: Option<NetworkParent>,
}

#[derive(Clone, Debug)]
pub(crate) struct Live {
    pub(crate) key: ToolboxKey,
    pub(crate) base: Arc<Base>,
    pub(crate) target: TargetForm,
}

impl Live {
    pub(crate) fn client(&self) -> &Client {
        &self.base.client
    }

    fn scoped(&self, name: &str) -> Option<ActorId> {
        self.target.scoped(name)
    }

    pub(crate) fn console(&self) -> Option<Console> {
        Some(Console::new(self.client(), self.scoped("consoleActor")?))
    }

    pub(crate) fn inspector(&self) -> Option<Inspector> {
        Some(Inspector::new(
            self.client(),
            self.scoped("inspectorActor")?,
        ))
    }

    pub(crate) fn thread(&self) -> Option<Thread> {
        Some(Thread::new(self.client(), self.scoped("threadActor")?))
    }

    pub(crate) fn style_sheets(&self) -> Option<StyleSheets> {
        Some(StyleSheets::new(
            self.client(),
            self.scoped("styleSheetsActor")?,
        ))
    }

    pub(crate) fn memory(&self) -> Option<Memory> {
        Some(Memory::new(self.client(), self.scoped("memoryActor")?))
    }

    pub(crate) fn accessibility(&self) -> Option<Accessibility> {
        Some(Accessibility::new(
            self.client(),
            self.scoped("accessibilityActor")?,
        ))
    }

    pub(crate) fn animations(&self) -> Option<Animations> {
        Some(Animations::new(
            self.client(),
            self.scoped("animationsActor")?,
        ))
    }

    pub(crate) fn manifest(&self) -> Option<ManifestFront> {
        Some(ManifestFront::new(
            self.client(),
            self.scoped("manifestActor")?,
        ))
    }

    pub(crate) fn network_content(&self) -> Option<NetworkContent> {
        Some(NetworkContent::new(
            self.client(),
            self.scoped("networkContentActor")?,
        ))
    }

    pub(crate) fn screenshot_content(&self) -> Option<ActorId> {
        self.scoped("screenshotContentActor")
    }

    pub(crate) fn tools(&self) -> Option<Tools> {
        Some(Tools::new(
            self.client(),
            self.base.globals.rikka_tools_actor.clone()?,
        ))
    }

    pub(crate) fn perf(&self) -> Option<Perf> {
        Some(Perf::new(
            self.client(),
            self.base.globals.perf_actor.clone()?,
        ))
    }

    pub(crate) fn run<T, F, D>(&self, future: F, done: D)
    where
        T: Send + 'static,
        F: Future<Output = browser_devtools::Result<T>> + Send + 'static,
        D: Fn(&mut Toolbox, T) + 'static,
    {
        run(self.key, future, done);
    }

    pub(crate) fn settle<T, F, D>(&self, future: F, done: D)
    where
        T: Send + 'static,
        F: Future<Output = browser_devtools::Result<T>> + Send + 'static,
        D: Fn(&mut Toolbox, browser_devtools::Result<T>) + 'static,
    {
        let key = self.key;
        spawn(
            future,
            move |dock: &mut Dock, result: browser_devtools::Result<T>| {
                if let Some(toolbox) = dock.toolbox_mut(key) {
                    done(toolbox, result);
                }
            },
        );
    }
}

pub(crate) type Pending<T> = Pin<Box<dyn Future<Output = browser_devtools::Result<T>> + Send>>;

pub(crate) fn boxed<T, F>(future: F) -> Pending<T>
where
    F: Future<Output = browser_devtools::Result<T>> + Send + 'static,
{
    Box::pin(future)
}

pub(crate) fn run<T, F, D>(key: ToolboxKey, future: F, done: D)
where
    T: Send + 'static,
    F: Future<Output = browser_devtools::Result<T>> + Send + 'static,
    D: Fn(&mut Toolbox, T) + 'static,
{
    spawn(
        future,
        move |dock: &mut Dock, result: browser_devtools::Result<T>| {
            let Some(toolbox) = dock.toolbox_mut(key) else {
                return;
            };
            match result {
                Ok(value) => done(toolbox, value),
                Err(error) => toolbox.report(error),
            }
        },
    );
}
