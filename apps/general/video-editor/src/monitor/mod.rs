mod seekbar;
mod tools;

use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::command::Command;
use crate::editor::VideoEditor;
use crate::stage::Stage;
use crate::wording;

use seekbar::Seekbar;

const GLYPH: f32 = 18.0;
const VOLUME: f32 = 88.0;
const SEEKBAR_LEAST: f32 = 80.0;

pub(crate) fn monitor(editor: &VideoEditor) -> impl View {
    column! {
        tools::tools(editor);
        Stage {
            preview: editor.playback().preview().clone(),
            quality: editor.quality(),
            project: editor.project().clone(),
            transport: editor.transport().clone(),
            selected: editor.selected().clone(),
            tool: editor.tool(),
            draft: editor.draft().cloned(),
            live: editor.live().clone(),
            snapping: editor.snapping(),
            sighting: Default::default(),
        }
        .build()
        .grow(1.0)
        .fill_width();
        transport(editor);
    }
    .fill()
}

fn transport(editor: &VideoEditor) -> impl View {
    let playing = editor.transport().clone();
    let play = live_observed(move || {
        let symbol = match playing.is_playing() {
            true => MaterialSymbol::PAUSE,
            false => MaterialSymbol::PLAY_ARROW,
        };
        tool_button(symbol, wording::command(Command::PlayPause))
            .shortcut(Command::PlayPause.chord())
            .on_press(|editor: &mut VideoEditor| Command::PlayPause.run(editor))
    });
    let seekbar = Seekbar {
        transport: editor.transport().clone(),
        end: editor.project().end(),
    }
    .build()
    .grow(1.0);
    toolbar()
        .divided()
        .gap(Space::TIGHT)
        .padding(Inset::xy(Space::SNUG, Space::TIGHT))
        .group(
            tool_group([
                tool_item(play),
                Command::Stop.tool(MaterialSymbol::STOP, editor).into(),
            ])
            .priority(ToolPriority::Pinned),
        )
        .group(
            tool_group([
                Command::GoToStart.tool(MaterialSymbol::FIRST_PAGE, editor),
                Command::PreviousEdit.tool(MaterialSymbol::SKIP_PREVIOUS, editor),
                Command::Step(-1).tool(MaterialSymbol::CHEVRON_LEFT, editor),
            ])
            .priority(ToolPriority::High),
        )
        .flexible(seekbar, SEEKBAR_LEAST)
        .group(
            tool_group([
                Command::Step(1).tool(MaterialSymbol::CHEVRON_RIGHT, editor),
                Command::NextEdit.tool(MaterialSymbol::SKIP_NEXT, editor),
                Command::GoToEnd.tool(MaterialSymbol::LAST_PAGE, editor),
            ])
            .priority(ToolPriority::High),
        )
        .group(tool_group([volume(editor.volume())]).priority(ToolPriority::Low))
        .background(palette().surface)
}

fn volume(volume: f32) -> ToolItem {
    let symbol = match volume > 0.0 {
        true => MaterialSymbol::VOLUME_UP,
        false => MaterialSymbol::VOLUME_OFF,
    };
    let change = |editor: &mut VideoEditor, volume: f32| editor.set_volume(volume);
    let control = row! {
        icon(symbol)
            .extent(Length::px(GLYPH))
            .color(palette().text_muted);
        slider(volume)
            .range(0.0..=1.0)
            .on_change(change)
            .width(VOLUME);
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center);
    tool_item(control).overflow([menu_slider(
        tr!("video-editor.monitor.volume"),
        volume,
        0.0..=1.0,
    )
    .icon(symbol)
    .on_change(change)])
}
