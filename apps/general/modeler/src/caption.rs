use modeler_assistant::Start;
use modeler_session::{Delete, Filling, Kind, Merge, Operation};
use rikka_app::prelude::*;
use rikka_mesh_edit::SelectMode;
use rikka_widgets::row;

use crate::command::{
    ALIGN_U, ALIGN_V, BRIDGE, Command, EVEN_OUT, FLAT, NO_SEAM, NO_SHARP, PACK, PIN, RELAX, SEAM,
    SHARP, SMOOTH, SMOOTHING, STITCH, STRAIGHTEN, TEAR_OFF, UNPIN, UNWRAP, UNWRAP_ALONE, WELD,
};
use crate::modeler::Modeler;
use crate::orbit::Look;
use crate::tool::Tool;
use crate::uv::Under;
use crate::workspace::Workspace;

const GLYPH: f32 = 18.0;

pub(crate) fn title(modeler: &Modeler) -> Label {
    match modeler.name() {
        name if name.is_empty() => tr!("modeler.title"),
        name if modeler.is_modified() => Label::from(format!("• {name}")),
        name => Label::from(name),
    }
}

pub(crate) fn bar(modeler: &Modeler) -> Option<CaptionBar> {
    let leading = row! {
        icon(MaterialSymbol::DEPLOYED_CODE)
            .extent(Length::px(GLYPH))
            .color(palette().accent);
        menus(modeler);
    }
    .gap(Space::SNUG)
    .align_items(Align::Center);
    let name = title(modeler);
    let bar = caption().leading(leading);
    Some(
        bar.fill(motion::roll(name.clone(), text(name).label().no_wrap()))
            .into(),
    )
}

fn menus(modeler: &Modeler) -> MenuBar {
    let entry = |command: Command, label: Label| command.entry(label, modeler);
    let run = |operation: Operation, label: Label| Command::Run(operation).entry(label, modeler);
    menu_bar()
        .menu(
            tr!("modeler.menu.file"),
            [
                menu_item(tr!("modeler.command.new")).items([
                    entry(Command::New(Start::None), tr!("modeler.new.empty")),
                    entry(Command::New(Start::Female), tr!("modeler.new.female")),
                    entry(Command::New(Start::Male), tr!("modeler.new.male")),
                ]),
                entry(Command::Open, tr!("modeler.command.open")),
                menu_separator(),
                entry(Command::Save, tr!("modeler.command.save")),
                entry(Command::SaveAs, tr!("modeler.command.save_as")),
                entry(Command::Export, tr!("modeler.command.export")),
                menu_separator(),
                entry(Command::ConnectAssistants, rikka_assist_connect::label()),
                menu_separator(),
                entry(Command::Close, tr!("modeler.command.close")),
            ],
        )
        .menu(
            tr!("modeler.menu.edit"),
            [
                entry(Command::Undo, tr!("modeler.command.undo")),
                entry(Command::Redo, tr!("modeler.command.redo")),
                menu_separator(),
                entry(Command::EditMesh, tr!("modeler.command.edit_mesh")),
                entry(Command::Mirror, tr!("modeler.command.mirror")),
                entry(Command::Reach, tr!("modeler.command.reach")),
            ],
        )
        .menu(
            tr!("modeler.menu.select"),
            [
                entry(Command::Kinds(SelectMode::VERT), tr!("modeler.kind.points")),
                entry(Command::Kinds(SelectMode::EDGE), tr!("modeler.kind.edges")),
                entry(Command::Kinds(SelectMode::FACE), tr!("modeler.kind.faces")),
                entry(Command::Islands, tr!("modeler.kind.islands")),
                menu_separator(),
                entry(Command::SelectAll, tr!("modeler.command.select_all")),
                entry(Command::SelectNone, tr!("modeler.command.select_none")),
                entry(Command::Invert, tr!("modeler.command.invert")),
                menu_separator(),
                entry(Command::More, tr!("modeler.command.more")),
                entry(Command::Less, tr!("modeler.command.less")),
                entry(Command::Linked, tr!("modeler.command.linked")),
                entry(Command::LinkedHere, tr!("modeler.command.linked_here")),
                entry(Command::Loops, tr!("modeler.command.loops")),
                entry(Command::Rings, tr!("modeler.command.rings")),
                entry(Command::Rims, tr!("modeler.command.rims")),
                entry(Command::Broken, tr!("modeler.command.broken")),
            ],
        )
        .menu(
            tr!("modeler.menu.mesh"),
            [
                entry(
                    Command::Begin(Kind::Extrude),
                    tr!("modeler.operation.extrude"),
                ),
                entry(Command::Begin(Kind::Inset), tr!("modeler.operation.inset")),
                entry(Command::Begin(Kind::Bevel), tr!("modeler.operation.bevel")),
                entry(Command::CutLoop, tr!("modeler.operation.loop_cut")),
                run(Operation::Subdivide, tr!("modeler.operation.subdivide")),
                run(SMOOTHING, tr!("modeler.operation.smooth")),
                menu_separator(),
                entry(Command::Duplicate, tr!("modeler.operation.duplicate")),
                run(
                    Operation::Fill(Filling::Polygon),
                    tr!("modeler.operation.fill"),
                ),
                run(
                    Operation::Fill(Filling::Grid),
                    tr!("modeler.operation.fill_grid"),
                ),
                run(BRIDGE, tr!("modeler.operation.bridge")),
                menu_item(tr!("modeler.operation.merge")).items([
                    run(Operation::Merge(Merge::Middle), tr!("modeler.merge.middle")),
                    run(Operation::Merge(Merge::First), tr!("modeler.merge.first")),
                    run(Operation::Merge(Merge::Last), tr!("modeler.merge.last")),
                    run(
                        Operation::Merge(Merge::Collapse),
                        tr!("modeler.merge.collapse"),
                    ),
                    run(WELD, tr!("modeler.merge.distance")),
                ]),
                menu_separator(),
                run(
                    Operation::FaceOutwards,
                    tr!("modeler.operation.face_outwards"),
                ),
                run(Operation::Flip, tr!("modeler.operation.flip")),
                menu_item(tr!("modeler.menu.marks")).items([
                    run(SEAM, tr!("modeler.mark.seam")),
                    run(NO_SEAM, tr!("modeler.mark.no_seam")),
                    menu_separator(),
                    run(SHARP, tr!("modeler.mark.sharp")),
                    run(NO_SHARP, tr!("modeler.mark.no_sharp")),
                    menu_separator(),
                    run(SMOOTH, tr!("modeler.mark.smooth")),
                    run(FLAT, tr!("modeler.mark.flat")),
                ]),
                menu_separator(),
                entry(Command::Hide, tr!("modeler.command.hide")),
                entry(Command::Reveal, tr!("modeler.command.reveal")),
                menu_separator(),
                run(
                    Operation::Delete(Delete::Dissolve),
                    tr!("modeler.operation.dissolve"),
                ),
                run(
                    Operation::Delete(Delete::OnlyFaces),
                    tr!("modeler.operation.delete_only_faces"),
                ),
                entry(Command::Delete, tr!("modeler.operation.delete")),
            ],
        )
        .menu(
            tr!("modeler.menu.uv"),
            [
                run(UNWRAP, tr!("modeler.uv.unwrap")),
                run(UNWRAP_ALONE, tr!("modeler.uv.unwrap_alone")),
                run(SEAM, tr!("modeler.mark.seam")),
                run(NO_SEAM, tr!("modeler.mark.no_seam")),
                menu_separator(),
                run(PIN, tr!("modeler.uv.pin")),
                run(UNPIN, tr!("modeler.uv.unpin")),
                run(RELAX, tr!("modeler.uv.relax")),
                run(STRAIGHTEN, tr!("modeler.uv.straighten")),
                run(ALIGN_U, tr!("modeler.uv.align_u")),
                run(ALIGN_V, tr!("modeler.uv.align_v")),
                menu_separator(),
                run(STITCH, tr!("modeler.uv.stitch")),
                run(TEAR_OFF, tr!("modeler.uv.tear_off")),
                entry(Command::TurnLayout, tr!("modeler.uv.turn")),
                entry(Command::FlipLayout(0), tr!("modeler.uv.flip_u")),
                entry(Command::FlipLayout(1), tr!("modeler.uv.flip_v")),
                menu_separator(),
                run(EVEN_OUT, tr!("modeler.uv.even_out")),
                run(PACK, tr!("modeler.uv.pack")),
                menu_separator(),
                entry(Command::LieOn(Under::Image), tr!("modeler.uv.on_image")),
                entry(Command::LieOn(Under::Checker), tr!("modeler.uv.on_checker")),
                entry(Command::LieOn(Under::Grid), tr!("modeler.uv.on_grid")),
                entry(Command::Stretch, tr!("modeler.uv.stretch")),
            ],
        )
        .menu(
            tr!("modeler.menu.paint"),
            [
                entry(Command::AddDrawing, tr!("modeler.paint.add")),
                menu_separator(),
                entry(Command::Pick(Tool::Brush), tr!("modeler.tool.brush")),
                entry(Command::Pick(Tool::Eraser), tr!("modeler.tool.erase")),
                entry(Command::Pick(Tool::Fill), tr!("modeler.tool.fill")),
                entry(Command::Pick(Tool::Picker), tr!("modeler.tool.pick_color")),
                entry(Command::PickColor, tr!("modeler.paint.pick_here")),
                entry(Command::SwapColors, tr!("modeler.paint.swap")),
                entry(Command::LargerBrush, tr!("modeler.paint.larger")),
                entry(Command::SmallerBrush, tr!("modeler.paint.smaller")),
                menu_separator(),
                entry(
                    Command::FillEverything,
                    tr!("modeler.paint.fill_everything"),
                ),
                entry(Command::PlainColors, tr!("modeler.paint.plain")),
            ],
        )
        .menu(
            tr!("modeler.menu.view"),
            [
                entry(
                    Command::GoTo(Workspace::Modelling),
                    Workspace::Modelling.name(),
                ),
                entry(Command::GoTo(Workspace::Uv), Workspace::Uv.name()),
                entry(Command::GoTo(Workspace::Paint), Workspace::Paint.name()),
                menu_separator(),
                entry(Command::Frame, tr!("modeler.command.frame")),
                entry(Command::FrameAll, tr!("modeler.recenter")),
                menu_separator(),
                entry(Command::Look(Look::Front), tr!("modeler.look.front")),
                entry(Command::Look(Look::Back), tr!("modeler.look.back")),
                entry(Command::Look(Look::Left), tr!("modeler.look.left")),
                entry(Command::Look(Look::Right), tr!("modeler.look.right")),
                entry(Command::Look(Look::Top), tr!("modeler.look.top")),
                entry(Command::Look(Look::Bottom), tr!("modeler.look.bottom")),
                menu_separator(),
                entry(Command::Flatten, tr!("modeler.command.flatten")),
                entry(Command::Through, tr!("modeler.command.through")),
            ],
        )
}
