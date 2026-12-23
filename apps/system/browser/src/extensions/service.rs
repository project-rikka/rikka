use std::cell::{Ref, RefCell, RefMut};
use std::collections::HashMap;

use rikka_image::ColorScheme;
use rikka_ui::Revision;
use rikka_web::{Extension, ExtensionAction};

use crate::browser::Browser;
use crate::favicons;
use browser_model::{Favicon, ProfileId, TabId};

#[derive(Clone, Debug)]
pub(crate) struct Installed {
    pub(crate) extension: Extension,
    pub(crate) icon: Option<Favicon>,
}

#[derive(Clone, Debug)]
pub(crate) struct ShownAction {
    pub(crate) extension: String,
    pub(crate) title: String,
    pub(crate) enabled: bool,
    pub(crate) icon: Option<Favicon>,
}

#[derive(Debug, Default)]
struct ExtensionState {
    installed: HashMap<ProfileId, Vec<Installed>>,
    actions: HashMap<TabId, Vec<ShownAction>>,
    revision: Revision,
}

#[derive(Debug, Default)]
pub(crate) struct Extensions {
    state: RefCell<ExtensionState>,
}

impl Browser {
    pub(crate) fn extensions(&self) -> &Extensions {
        &self.services().extensions
    }
}

fn picture(icon: Option<&[u8]>, scheme: ColorScheme) -> Option<Favicon> {
    favicons::decoded(icon?, scheme)
}

impl Extensions {
    fn state(&self) -> Ref<'_, ExtensionState> {
        let state = self.state.borrow();
        state.revision.read();
        state
    }

    fn edit(&self) -> RefMut<'_, ExtensionState> {
        let mut state = self.state.borrow_mut();
        state.revision.changed();
        state
    }

    pub(crate) fn installed(&self, profile: ProfileId) -> Vec<Installed> {
        self.state()
            .installed
            .get(&profile)
            .cloned()
            .unwrap_or_default()
    }

    pub(crate) fn name(&self, id: &str) -> Option<String> {
        self.state()
            .installed
            .values()
            .flatten()
            .find(|installed| installed.extension.id == id)
            .map(|installed| installed.extension.name.clone())
    }

    pub(crate) fn actions(&self, tab: TabId) -> Vec<ShownAction> {
        self.state().actions.get(&tab).cloned().unwrap_or_default()
    }

    pub(crate) fn listed(
        &self,
        profile: ProfileId,
        extensions: Vec<Extension>,
        scheme: ColorScheme,
    ) {
        let installed = extensions
            .into_iter()
            .map(|extension| Installed {
                icon: picture(extension.icon.as_deref(), scheme),
                extension,
            })
            .collect();
        self.edit().installed.insert(profile, installed);
    }

    pub(crate) fn act(&self, tab: TabId, actions: Vec<ExtensionAction>, scheme: ColorScheme) {
        let actions = actions
            .into_iter()
            .map(|action| ShownAction {
                icon: picture(action.icon.as_deref(), scheme),
                extension: action.extension,
                title: action.title,
                enabled: action.enabled,
            })
            .collect();
        self.edit().actions.insert(tab, actions);
    }

    pub(crate) fn forget(&self, profile: ProfileId) {
        self.edit().installed.remove(&profile);
    }

    pub(crate) fn retain_tabs(&self, alive: impl Fn(TabId) -> bool) {
        let has_closed = self.state.borrow().actions.keys().any(|tab| !alive(*tab));
        if has_closed {
            self.edit().actions.retain(|tab, _| alive(*tab));
        }
    }
}
