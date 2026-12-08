use rikka_app::prelude::*;

use crate::widgets::ROW;

pub(crate) const HEADER: f32 = 24.0;

#[derive(Clone, Debug)]
pub(crate) struct Column {
    pub(crate) label: Label,
    pub(crate) portion: f32,
    pub(crate) end: bool,
}

impl Column {
    pub(crate) fn new(label: Label, portion: f32) -> Column {
        Column {
            label,
            portion,
            end: false,
        }
    }

    pub(crate) fn end(mut self) -> Column {
        self.end = true;
        self
    }
}

fn cell(column: &Column, content: Element) -> Element {
    container(content)
        .padding(Inset::xy(Space::TIGHT, Space::NONE))
        .align_x(if column.end { Align::End } else { Align::Start })
        .align_y(Align::Center)
        .clip_content()
        .width(Length::portion(column.portion))
        .min_width(0.0)
        .height(Length::FILL)
        .any()
}

pub(crate) fn header<S: State>(
    columns: &[Column],
    sorted: Option<(usize, bool)>,
    sort: impl Fn(&mut S, usize) + Clone + 'static,
) -> Element {
    let cells = columns.iter().enumerate().map(|(at, column)| {
        let arrow = match sorted {
            Some((column, descending)) if column == at => Some(match descending {
                true => MaterialSymbol::ARROW_DOWNWARD,
                false => MaterialSymbol::ARROW_UPWARD,
            }),
            _ => None,
        };
        let sort = sort.clone();
        let label = row_of(
            [
                Some(
                    text(column.label.clone())
                        .caption()
                        .semibold()
                        .muted()
                        .no_wrap()
                        .min_width(0.0)
                        .any(),
                ),
                arrow.map(|arrow| icon(arrow).extent(Length::px(12.0)).any()),
            ]
            .into_iter()
            .flatten(),
        )
        .gap(Space::TIGHT)
        .align_items(Align::Center);
        let content = container(label)
            .on_press(move |state: &mut S| sort(state, at))
            .any();
        cell(column, content)
    });
    container(row_of(cells).fill())
        .height(HEADER)
        .fill_width()
        .background(palette().surface)
        .any()
}

pub(crate) fn plain_header(columns: &[Column]) -> Element {
    let cells = columns.iter().map(|column| {
        cell(
            column,
            text(column.label.clone())
                .caption()
                .semibold()
                .muted()
                .no_wrap()
                .any(),
        )
    });
    container(row_of(cells).fill())
        .height(HEADER)
        .fill_width()
        .background(palette().surface)
        .any()
}

pub(crate) fn cells(columns: &[Column], contents: Vec<Element>) -> Element {
    row_of(
        columns
            .iter()
            .zip(contents)
            .map(|(column, content)| cell(column, content)),
    )
    .height(ROW)
    .fill_width()
    .any()
}
