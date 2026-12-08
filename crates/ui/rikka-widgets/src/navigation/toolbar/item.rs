use rikka_ui::{Element, View};

use crate::controls::segmented::Segmented;
use crate::navigation::menu::MenuItem;

#[must_use]
pub struct ToolItem {
    pub(super) content: Element,
    pub(super) compact: Option<Element>,
    pub(super) overflow: Vec<MenuItem>,
}

pub fn tool_item(content: impl View) -> ToolItem {
    ToolItem {
        content: content.build(),
        compact: None,
        overflow: Vec::new(),
    }
}

impl ToolItem {
    pub fn compact(mut self, compact: impl View) -> Self {
        self.compact = Some(compact.build());
        self
    }

    pub fn overflow(mut self, items: impl IntoIterator<Item = MenuItem>) -> Self {
        self.overflow = items.into_iter().collect();
        self
    }
}

impl From<Segmented> for ToolItem {
    fn from(segmented: Segmented) -> Self {
        let iconic = segmented.iconic();
        let item = tool_item(segmented);
        match iconic {
            Some(iconic) => item.compact(iconic),
            None => item,
        }
    }
}

impl std::fmt::Debug for ToolItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToolItem")
            .field("compact", &self.compact.is_some())
            .field("overflow", &self.overflow.len())
            .finish_non_exhaustive()
    }
}
