use desk_layout::{Content, Kind, Place, Spot, Widget, WidgetId};
use rikka_types::Size;
use rikka_ui::scroll::bar::LANE;
use rikka_ui::{
    Align, Element, Length, MaterialSymbol, Space, Styled, TextStyled, View, motion, text, tr,
};
use rikka_widgets::{
    ButtonVariant, ControlSize, button, column, column_of, container, icon, row, row_of,
    scrollable, search_field, status_page,
};
use shell_desk::widgets::{self, Mode};
use shell_kit::framed;

use crate::editor_canvas::frame::PANEL_WIDTH;
use crate::panel::PADDING;
use crate::panel::carry::carry;
use crate::sizes;
use crate::stage::Editor;

const SAMPLE: WidgetId = WidgetId(0);
const LISTING: &str = "listing";
const NO_MATCH: &str = "no-match";
const ROOM: f32 = PANEL_WIDTH - PADDING * 2.0 - LANE;
const FREE_SAMPLE: Size = Size::new(640.0, 160.0);
const ADD_GLYPH: f32 = 14.0;

pub(super) fn view(editor: &Editor) -> impl View {
    let search = editor.search();
    let shown: Vec<Kind> = Kind::ALL
        .into_iter()
        .filter(|kind| matches(*kind, search))
        .collect();
    let listing: Element = match shown.is_empty() {
        true => motion::swap(
            NO_MATCH,
            status_page(
                MaterialSymbol::SEARCH_OFF,
                tr!("shell.desk.editor.no-match"),
            )
            .compact(),
        ),
        false => motion::swap(
            LISTING,
            scrollable(
                column_of(
                    shown
                        .into_iter()
                        .map(|kind| motion::swap(kind as u64, entry(editor, kind))),
                )
                .gap(Space::WIDE)
                .fill_width(),
            )
            .fill_width()
            .grow(1.0),
        ),
    };
    column! {
        filter(editor);
        listing
    }
    .gap(Space::SNUG)
    .fill_width()
    .grow(1.0)
}

fn filter(editor: &Editor) -> impl View {
    search_field(editor.query())
        .placeholder(tr!("shell.desk.editor.search"))
        .plain(true)
        .on_change(Editor::typed)
        .fill_width()
}

fn entry(editor: &Editor, kind: Kind) -> impl View {
    let name = widgets::about(kind).name;
    let sample = Widget::new(SAMPLE, Content::new(kind));
    let extent = match sample.place {
        Place::Grid { size, .. } => size.extent(),
        Place::Free(_) => FREE_SAMPLE,
    };
    let preview = shrunk(
        widgets::widget(&sample, extent, editor.live(), Mode::Shown),
        extent,
    );
    column! {
        carry(kind, editor.session().clone(), preview);
        row! {
            text(name)
                .label()
                .medium()
                .no_wrap()
                .grow(1.0)
                .shrink(1.0);
            chips(kind)
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width()
    }
    .gap(Space::SNUG)
    .fill_width()
}

fn shrunk(preview: Element, natural: Size) -> Element {
    let factor = (ROOM / natural.width).min(1.0);
    container(framed(preview, natural, |bounds, _| bounds))
        .width(Length::px(natural.width * factor))
        .height(Length::px(natural.height * factor))
        .build()
}

fn chips(kind: Kind) -> Element {
    if kind.sizes().is_empty() {
        return button(icon(MaterialSymbol::ADD).extent(Length::px(ADD_GLYPH)))
            .variant(ButtonVariant::Secondary)
            .control_size(ControlSize::Small)
            .icon_only()
            .focusless()
            .on_press(move |editor: &mut Editor| editor.add(kind, kind.default_place()))
            .build();
    }
    row_of(kind.sizes().iter().copied().map(move |size| {
        button(text(sizes::short(size)).caption())
            .variant(ButtonVariant::Secondary)
            .control_size(ControlSize::Small)
            .focusless()
            .on_press(move |editor: &mut Editor| {
                editor.add(
                    kind,
                    Place::Grid {
                        size,
                        spot: Spot::CENTER,
                    },
                );
            })
    }))
    .gap(Space::HAIR)
    .shrink(0.0)
    .build()
}

fn matches(kind: Kind, search: &str) -> bool {
    if search.is_empty() {
        return true;
    }
    widgets::about(kind)
        .name
        .as_str()
        .to_lowercase()
        .contains(search)
}
