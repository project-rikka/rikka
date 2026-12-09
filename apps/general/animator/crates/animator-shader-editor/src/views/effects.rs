use animator_ui::glyph_menu;
use rikka_app::prelude::*;

use crate::state::{Place, Renaming, Tab};
use crate::traits::Desk;
use crate::views::editor::{MaterialChoice, material_items, naming_field, tab_switch};
use crate::views::{properties, stack};

const PADDING: f32 = 12.0;

pub fn effects_panel(desk: Desk<'_>) -> impl View {
    let (page, body) = match properties::inspected(desk) {
        Some(body) => (1, body),
        None => (0, stack::stack(desk)),
    };
    column_of([
        header(desk),
        rule().any(),
        page_stack(page, body).grow(1.0).fill_width().any(),
    ])
    .fill()
}

fn header(desk: Desk<'_>) -> Element {
    let material = (desk.shader().tab() == Tab::Material).then(|| material_row(desk));
    column_of([
        tab_switch(desk).fill_width().any(),
        collapsible(material).lead(Space::TIGHT).fill_width().any(),
    ])
    .gap(Space::NONE)
    .padding(Inset::all(PADDING))
    .fill_width()
    .any()
}

fn material_row(desk: Desk<'_>) -> Element {
    let shader = desk.shader();
    let renaming = matches!(
        shader.renaming,
        Some(Renaming::Material {
            at: Place::Sidebar,
            ..
        })
    );
    let picker = match (renaming, MaterialChoice::of(desk)) {
        (true, _) => naming_field(desk).fill_width().any(),
        (false, Some(choice)) => choice.combo().fill_width().any(),
        (false, None) => spacer().any(),
    };
    let items = material_items(desk, shader.material.clone(), Place::Sidebar);
    row_of([
        container(motion::swap(renaming, picker)).grow(1.0).any(),
        glyph_menu(MaterialSymbol::MORE_VERT, move || items.clone())
            .tooltip(tr!("animator.shader.materials"))
            .any(),
    ])
    .gap(Space::TIGHT)
    .align_items(Align::Center)
    .fill_width()
    .any()
}
