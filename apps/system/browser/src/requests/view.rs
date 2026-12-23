use rikka_app::prelude::*;

use crate::overlays;
use crate::requests::crash;
use crate::requests::menus::context_view;
use crate::requests::sheets::sheet;
use crate::shell::Shell;
use browser_model::TabId;

pub(crate) type Mark = (&'static str, TabId);

const PAGE_TOP: &str = "rikka-browser-page-top";
const CRASH: &str = "rikka-browser-crash";
const EDGE: f32 = 8.0;
const HINT_DROP: f32 = 56.0;

pub(crate) fn framed(shell: &Shell, tab: TabId, page: Element) -> Element {
    let mark: Mark = (PAGE_TOP, tab);
    let mut layers = vec![
        page,
        spacer()
            .width(Length::FILL)
            .height(0.0)
            .position(0.0, 0.0)
            .build()
            .keyed(mark),
    ];
    let site = shell
        .model()
        .tab(tab)
        .map(|tab_entry| crate::address::display_address(&tab_entry.meta.url).host)
        .unwrap_or_default();
    let page_services = shell.browser().page_services();
    let requests = page_services.requests();
    if let Some(tab_requests) = requests.get(tab) {
        if let Some(crash) = tab_requests.crash {
            layers.push(
                crash::view(crash, tab)
                    .position(0.0, 0.0)
                    .fill()
                    .build()
                    .keyed(CRASH)
                    .transition(fade()),
            );
        }
        if tab_requests.find.is_open() {
            layers.push(
                crate::find::bar(
                    &tab_requests.find,
                    tab,
                    shell.browser().preferences().find_matches_case(),
                )
                .anchored(Anchor::new(mark, AnchorEdge::BelowEnd).offset(-EDGE, EDGE)),
            );
        }
        layers.extend(sheet(tab_requests, tab, &site));
        layers.extend(context_view(shell, tab_requests, tab, mark));
    }
    drop(requests);
    layers.extend(crate::status::hovered(shell, tab));
    if let Some(hint) = overlays::hint(shell) {
        layers.push(hint.anchored(Anchor::new(mark, AnchorEdge::Center).offset(0.0, HINT_DROP)));
    }
    column_of(layers).fill().any()
}
