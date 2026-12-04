use std::rc::Rc;

use rikka_symbols::MaterialSymbol;
use rikka_ui::text::Label;
use rikka_ui::{Element, Length, Tooltip, View};

use crate::control::ControlSize;
use crate::media::icon::icon;
use crate::navigation::menu::{MenuItem, menu_item};
use crate::navigation::menu_button::menu_button;
use crate::navigation::toolbar::item::{ToolItem, tool_item};

#[must_use]
pub struct ToolMenu {
    symbol: MaterialSymbol,
    label: Label,
    items: Rc<dyn Fn() -> Vec<MenuItem>>,
    enabled: bool,
    size: ControlSize,
}

pub fn tool_menu(
    symbol: MaterialSymbol,
    label: impl Into<Label>,
    items: impl Fn() -> Vec<MenuItem> + 'static,
) -> ToolMenu {
    ToolMenu {
        symbol,
        label: label.into(),
        items: Rc::new(items),
        enabled: true,
        size: ControlSize::Small,
    }
}

impl ToolMenu {
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn control_size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }
}

pub(super) fn tool_glyph(size: ControlSize) -> f32 {
    match size {
        ControlSize::Small => 18.0,
        ControlSize::Medium | ControlSize::Large => 24.0,
    }
}

impl View for ToolMenu {
    fn build(self) -> Element {
        let items = Rc::clone(&self.items);
        menu_button(
            icon(self.symbol).extent(Length::px(tool_glyph(self.size))),
            move || items(),
        )
        .ghost()
        .icon_only()
        .focusless()
        .control_size(self.size)
        .enabled(self.enabled)
        .tooltip(Tooltip::new(self.label))
        .build()
    }
}

impl From<ToolMenu> for ToolItem {
    fn from(tool: ToolMenu) -> Self {
        let entry = menu_item(tool.label.clone())
            .icon(tool.symbol)
            .enabled(tool.enabled)
            .items((tool.items)());
        tool_item(tool).overflow([entry])
    }
}

impl std::fmt::Debug for ToolMenu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToolMenu")
            .field("symbol", &self.symbol)
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}
