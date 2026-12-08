use browser_devtools_ui::ToolboxKey;
use rikka_app::prelude::*;
use rikka_web::World;
use serde_json::Value;

use crate::devtools::tab_of;
use crate::shell::Shell;
use browser_model::{Placement, TabId};

const PROFILER: &str = "https://profiler.firefox.com/from-post-message/";
const INJECTION: &str = r#"((profile) => {
  const bytes = Uint8Array.from(atob(profile), (character) => character.charCodeAt(0));
  const origin = window.location.origin;
  const asking = setInterval(() => window.postMessage({ name: "ready:request" }, origin), 100);
  window.addEventListener("message", function answered(event) {
    if (event.source !== window || event.data?.name !== "ready:response") {
      return;
    }
    window.removeEventListener("message", answered);
    clearInterval(asking);
    window.postMessage({ name: "inject-profile", profile: bytes.buffer }, origin);
  });
})"#;

impl Shell {
    pub(crate) fn show_profile(&mut self, key: ToolboxKey, gzipped: String) {
        let opened = self.browser().edit().open_tab(
            self.id(),
            Some(PROFILER.to_owned()),
            Placement::After(tab_of(key)),
            true,
        );
        if let Some(tab) = opened {
            self.browser().devtools().await_profile(tab, gzipped);
        }
        self.changed();
    }

    pub(crate) fn deliver_profile(&mut self, tab: TabId) {
        let arrived = self
            .model()
            .tab(tab)
            .is_some_and(|tab_entry| tab_entry.meta.url.starts_with(PROFILER));
        if !arrived {
            return;
        }
        let Some(view) = self.view_of(tab) else {
            return;
        };
        let Some(gzipped) = self.browser().devtools().take_profile(tab) else {
            return;
        };
        let source = format!("{INJECTION}({})", Value::String(gzipped));
        spawn(
            async move { view.evaluate(source, &World::Page).await },
            |_: &mut Shell, injected: rikka_web::Result<Value>| {
                if let Err(error) = injected {
                    tracing::warn!(%error, "failed to hand the profile to the profiler");
                }
            },
        );
    }
}
