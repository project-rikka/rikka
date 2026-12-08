use browser_devtools_ui::{Panel, Request};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Command {
    NewTab,
    FocusAddress,
    CloseTab,
    ReopenTab,
    NextTab,
    PreviousTab,
    Tab(usize),
    LastTab,
    Reload,
    HardReload,
    Stop,
    Back,
    Forward,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    TogglePin,
    SavePage,
    NewWindow,
    PrivateWindow,
    CloseWindow,
    Settings,
    History,
    ClearData,
    ToggleSidebar,
    PreviousSpace,
    NextSpace,
    Palette,
    SearchAddress,
    ReaderMode,
    ToggleSplit,
    NextPane,
    PreviousPane,
    Find,
    FindNext,
    FindPrevious,
    ViewSource,
    Translate,
    Downloads,
    Fullscreen,
    DevTools,
    DevToolsPanel(Panel),
    PickElement,
    ResponsiveDesign,
}

impl Command {
    pub(crate) fn devtools_request(self) -> Option<Request> {
        match self {
            Command::DevTools => Some(Request::Toggle),
            Command::DevToolsPanel(panel) => Some(Request::Panel(panel)),
            Command::PickElement => Some(Request::Pick),
            Command::ResponsiveDesign => Some(Request::Responsive),
            _ => None,
        }
    }
}
