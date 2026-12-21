use desk_layout::{Frame, LEAST_SHARE, Place, Size, Widget, WidgetId};
use rikka_format::percent;
use rikka_ui::{
    Align, Element, Label, Length, MaterialSymbol, Space, Styled, TextStyled, View, palette, text,
    tr,
};
use rikka_widgets::{
    ButtonVariant, ControlSize, button, column, icon, row, scrollable, segmented, slider,
};
use shell_desk::widgets;

use crate::sizes;
use crate::stage::Editor;

const KIND_GLYPH: f32 = 22.0;
const ACTION_GLYPH: f32 = 18.0;

pub(super) fn view(editor: &Editor, widget: &Widget) -> impl View {
    let about = widgets::about(widget.kind());
    let id = widget.id;
    let sizing = match widget.place {
        Place::Grid { size, .. } => gridded(id, widget.kind().sizes(), size),
        Place::Free(frame) => framed(id, frame),
    };
    column! {
        row! {
            button(icon(MaterialSymbol::ARROW_BACK).extent(Length::px(ACTION_GLYPH)))
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Small)
                .icon_only()
                .on_press(|editor: &mut Editor| editor.select(None));
            icon(about.symbol)
                .extent(Length::px(KIND_GLYPH))
                .color(palette().accent);
            text(about.name).title().no_wrap().shrink(1.0)
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width();
        text(tr!("shell.desk.editor.size-label")).caption().muted();
        sizing;
        scrollable(widgets::options(widget, editor.live(), &editor.restyler(id)).fill_width())
            .fill_width()
            .grow(1.0);
        row! {
            button(labelled(MaterialSymbol::CONTENT_COPY, tr!("shell.desk.editor.duplicate")))
                .variant(ButtonVariant::Secondary)
                .on_press(move |editor: &mut Editor| editor.duplicate(id))
                .grow(1.0);
            button(labelled(MaterialSymbol::DELETE, tr!("shell.desk.editor.remove")))
                .variant(ButtonVariant::Danger)
                .on_press(move |editor: &mut Editor| editor.remove(id))
                .grow(1.0)
        }
        .gap(Space::SNUG)
        .fill_width()
    }
    .gap(Space::SNUG)
    .fill_width()
    .grow(1.0)
}

fn gridded(id: WidgetId, steps: &'static [Size], size: Size) -> Element {
    let at = steps
        .iter()
        .position(|step| *step == size)
        .unwrap_or_default();
    segmented(at)
        .segments(steps.iter().map(|size| sizes::named(*size)))
        .control_size(ControlSize::Small)
        .fill_width()
        .on_select(move |editor: &mut Editor, at: usize| {
            if let Some(size) = steps.get(at) {
                editor.resize(id, *size);
            }
        })
        .build()
}

fn framed(id: WidgetId, frame: Frame) -> Element {
    let center = frame.center();
    column! {
        share(tr!("shell.desk.editor.width"), frame.width, move |editor: &mut Editor, width: f32| {
            editor.reframe(
                id,
                Frame::new(center.x - width / 2.0, frame.top, width, frame.height),
            );
        });
        share(tr!("shell.desk.editor.height"), frame.height, move |editor: &mut Editor, height: f32| {
            editor.reframe(
                id,
                Frame::new(frame.left, center.y - height / 2.0, frame.width, height),
            );
        });
        button(labelled(MaterialSymbol::WIDTH_FULL, tr!("shell.desk.editor.span")))
            .variant(ButtonVariant::Secondary)
            .control_size(ControlSize::Small)
            .enabled(frame.width < 1.0)
            .on_press(move |editor: &mut Editor| editor.span(id))
            .fill_width();
    }
    .gap(Space::SNUG)
    .fill_width()
    .build()
}

fn share(label: Label, value: f32, change: impl Fn(&mut Editor, f32) + 'static) -> Element {
    widgets::dial(
        label,
        percent(value),
        value,
        slider(value)
            .range(LEAST_SHARE..=1.0)
            .on_change(change)
            .on_commit(|editor: &mut Editor, _: f32| editor.settle()),
    )
}

fn labelled(symbol: MaterialSymbol, label: Label) -> impl View {
    row! {
        icon(symbol).extent(Length::px(ACTION_GLYPH));
        text(label)
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center)
}
