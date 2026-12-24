use modeler_session::{Ground, Operation};
use modeler_workshop::Shown;
use rikka_app::prelude::*;
use rikka_mesh_edit::SelectMode;
use rikka_ui::{Accept, Action, DragOffer};
use rikka_viewport::viewport;
use rikka_widgets::{column, row, split, tool_group, tool_item, toolbar};

use crate::command::{Command, PACK, PIN, STITCH, TEAR_OFF, UNWRAP, UNWRAP_ALONE};
use crate::easel::Easel;
use crate::modeler::{Modeler, Wearing};
use crate::uv::Under;
use crate::workspace::Workspace;
use crate::{adjust, panel, rail, uv, workspace};

const PICKER: f32 = 150.0;
const NAMED: f32 = 120.0;
const URI_LIST: &str = "text/uri-list";
const STAGE: &str = "modeler-stage";
const INSET: f32 = 12.0;

pub(crate) fn view(modeler: &Modeler) -> impl View {
    let body = match &modeler.shown {
        Some(shown) => motion::swap("model", workspace(modeler, shown)),
        None => motion::swap("empty", start(modeler)),
    };
    let notice = modeler.notice.as_ref().map(|notice| {
        container(motion::swap(
            notice.to_string(),
            banner(notice.clone()).on_dismiss(tr!("modeler.dismiss"), Modeler::dismiss_notice),
        ))
        .fill_width()
    });
    let page = column! {
        collapsible(notice).fill_width();
        container(body).grow(1.0).fill_width();
    }
    .fill()
    .build()
    .keyed(STAGE);
    let mut layers = vec![page];
    if let Some(asking) = &modeler.asking {
        layers.extend(
            unsaved_prompt(&modeler.name(), asking.is_saving, Modeler::answer)
                .keyed("modeler-unsaved")
                .centered_on(STAGE)
                .with_scrim(),
        );
    }
    let pressed: fn(Modifiers, Key) -> Option<Command> = match modeler.paints() {
        true => Command::pressed_painting,
        false => Command::pressed,
    };
    let shortcuts = shortcuts(
        column_of(layers).fill(),
        pressed,
        Command::enabled,
        Command::run,
    )
    .standard(Command::from_standard);
    drop_zone(shortcuts)
        .accepts(|offer: &DragOffer| offer.offers(URI_LIST).then(|| Accept::copy(URI_LIST)))
        .on_drop(Modeler::dropped)
        .fill()
}

fn start(modeler: &Modeler) -> Element {
    match &modeler.refused {
        Some(reason) => status_page(
            MaterialSymbol::ERROR,
            tr!("modeler.failed", reason = reason.as_str()),
        )
        .fill()
        .any(),
        None => status_page(MaterialSymbol::DEPLOYED_CODE, tr!("modeler.empty"))
            .action(
                button(text(tr!("modeler.command.open")))
                    .primary()
                    .on_press(Modeler::choose_file),
            )
            .fill()
            .any(),
    }
}

fn workspace(modeler: &Modeler, shown: &Shown) -> Element {
    let edits = modeler.editing.is_some() || modeler.paints();
    let layout = match modeler.workspace {
        Workspace::Uv | Workspace::Paint => uv::pane(modeler).any(),
        Workspace::Modelling => container(spacer()).fill().any(),
    };
    column! {
        bar(modeler, shown);
        rule();
        row! {
            if edits {
                rail::rail(modeler).build().keyed("rail");
                rule_upright().build().keyed("rail-rule");
            }
            container(
                split(Axis::Horizontal, modeler.uv.share, stage(modeler), layout)
                    .fold_second(modeler.workspace == Workspace::Modelling)
                    .on_resize(|modeler: &mut Modeler, share: f32| modeler.uv.share = share)
                    .fill(),
            )
            .grow(1.0)
            .fill_height()
            .build()
            .keyed("stage");
            rule_upright();
            panel::side(modeler);
        }
        .grow(1.0)
        .fill_width();
    }
    .fill()
    .any()
}

fn stage(modeler: &Modeler) -> impl View {
    let here = modeler.editing.as_ref();
    let here = here.filter(|editing| editing.ground == Ground::Model);
    let marquee = here.and_then(|editing| editing.marquee);
    let easel = Easel {
        seen: std::sync::Arc::clone(&modeler.scene),
        is_first: true,
        gizmo: modeler.gizmo(Ground::Model),
        marquee,
        brush: modeler.tip(Ground::Model),
        edits: modeler.editing.is_some() || modeler.paints(),
        is_moving: modeler.is_moving(),
        on_point: Action::new(|modeler: &mut Modeler, pointing| {
            modeler.point(Ground::Model, pointing);
        }),
    };
    let mut layers = vec![
        container(viewport(&modeler.viewport).fill())
            .background(palette().background)
            .fill()
            .any(),
        Element::new(easel).position(0.0, 0.0).fill().any(),
    ];
    layers.extend(
        adjust::card(modeler, Ground::Model)
            .map(|card| card.pinned(Pin::BottomStart, INSET, INSET)),
    );
    layers.extend(
        adjust::readout(modeler, Ground::Model)
            .map(|told| told.pinned(Pin::BottomStart, INSET, INSET)),
    );
    layers.extend(modeler.refused.as_ref().map(|reason| {
        container(
            text(tr!("modeler.failed", reason = reason.as_str()))
                .caption()
                .color(palette().danger),
        )
        .padding(Space::SNUG)
        .any()
        .pinned(Pin::TopStart, INSET, INSET)
    }));
    column_of(layers).fill()
}

fn bar(modeler: &Modeler, shown: &Shown) -> impl View {
    let document = &shown.document;
    let triangles: usize = document
        .parts()
        .map(|(_, part)| part.mesh.triangle_count())
        .sum();
    let button = |command: Command, symbol: MaterialSymbol, label: Label| {
        command.button(symbol, label, modeler)
    };
    let is_uv = modeler.workspace == Workspace::Uv;
    let mut bar = toolbar().group(
        tool_group([tool_item(workspace::switcher(modeler))
            .overflow(Workspace::ALL.map(|one| Command::GoTo(one).entry(one.name(), modeler)))])
        .priority(ToolPriority::Pinned),
    );
    if modeler.paints() {
        bar = bar.group(tool_group([
            button(
                Command::Mirror,
                MaterialSymbol::FLIP,
                tr!("modeler.command.mirror"),
            ),
            button(
                Command::PlainColors,
                MaterialSymbol::LIGHT_OFF,
                tr!("modeler.paint.plain"),
            ),
            button(
                Command::FillEverything,
                MaterialSymbol::FORMAT_PAINT,
                tr!("modeler.paint.fill_everything"),
            ),
        ]));
    }
    if modeler.workspace == Workspace::Modelling {
        bar = bar.group(
            tool_group([button(
                Command::EditMesh,
                MaterialSymbol::EDIT,
                tr!("modeler.command.edit_mesh"),
            )])
            .priority(ToolPriority::Pinned),
        );
    }
    if modeler.editing.is_some() {
        let mut kinds = vec![
            button(
                Command::Kinds(SelectMode::VERT),
                MaterialSymbol::GRAIN,
                tr!("modeler.kind.points"),
            ),
            button(
                Command::Kinds(SelectMode::EDGE),
                MaterialSymbol::TIMELINE,
                tr!("modeler.kind.edges"),
            ),
            button(
                Command::Kinds(SelectMode::FACE),
                MaterialSymbol::SQUARE,
                tr!("modeler.kind.faces"),
            ),
        ];
        if is_uv {
            kinds.push(button(
                Command::Islands,
                MaterialSymbol::INTERESTS,
                tr!("modeler.kind.islands"),
            ));
        }
        bar = bar.group(tool_group(kinds).priority(ToolPriority::High));
        if is_uv {
            let run = |operation: Operation, symbol: MaterialSymbol, label: Label| {
                button(Command::Run(operation), symbol, label)
            };
            bar = bar
                .group(
                    tool_group([
                        run(UNWRAP, MaterialSymbol::MAP, tr!("modeler.uv.unwrap")),
                        run(
                            UNWRAP_ALONE,
                            MaterialSymbol::AUTO_FIX_HIGH,
                            tr!("modeler.uv.unwrap_alone"),
                        ),
                        run(PACK, MaterialSymbol::GRID_VIEW, tr!("modeler.uv.pack")),
                    ])
                    .priority(ToolPriority::High),
                )
                .group(tool_group([
                    run(PIN, MaterialSymbol::PUSH_PIN, tr!("modeler.uv.pin")),
                    run(STITCH, MaterialSymbol::JOIN, tr!("modeler.uv.stitch")),
                    run(
                        TEAR_OFF,
                        MaterialSymbol::CONTENT_CUT,
                        tr!("modeler.uv.tear_off"),
                    ),
                ]))
                .group(tool_group([
                    button(
                        Command::LieOn(Under::Image),
                        MaterialSymbol::IMAGE,
                        tr!("modeler.uv.on_image"),
                    ),
                    button(
                        Command::LieOn(Under::Checker),
                        MaterialSymbol::TEXTURE,
                        tr!("modeler.uv.on_checker"),
                    ),
                    button(
                        Command::LieOn(Under::Grid),
                        MaterialSymbol::GRID_4X4,
                        tr!("modeler.uv.on_grid"),
                    ),
                    button(
                        Command::Stretch,
                        MaterialSymbol::THERMOSTAT,
                        tr!("modeler.uv.stretch"),
                    ),
                ]));
            bar = bar.group(tool_group(maps(modeler)));
        }
        bar = bar.group(tool_group([
            button(
                Command::Through,
                MaterialSymbol::FLIP_TO_BACK,
                tr!("modeler.command.through"),
            ),
            button(
                Command::Mirror,
                MaterialSymbol::FLIP,
                tr!("modeler.command.mirror"),
            ),
            button(
                Command::Reach,
                MaterialSymbol::BLUR_ON,
                tr!("modeler.command.reach"),
            ),
        ]));
    }
    bar.group(tool_group([modes(modeler)]))
        .group(tool_group([outfits(modeler, shown), poses(modeler, shown)]))
        .group(tool_group([button(
            Command::FrameAll,
            MaterialSymbol::FIT_SCREEN,
            tr!("modeler.recenter"),
        )]))
        .flexible(
            row_of([
                motion::roll(
                    shown.change().to_owned(),
                    text(shown.change().to_owned()).label().no_wrap(),
                ),
                text(tr!("modeler.triangles", count = triangles))
                    .caption()
                    .muted()
                    .no_wrap()
                    .odometer(Counting::Value(triangles as f64))
                    .build(),
            ])
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .justify(Justify::End),
            NAMED,
        )
        .divided()
        .padding(Space::TIGHT)
}

/// The UV maps to choose from, when there is more than one.
fn maps(modeler: &Modeler) -> Option<ToolItem> {
    let names = modeler.mesh()?.uv_maps().names.clone();
    let shown = modeler.layout()?.uv();
    let chosen = names.iter().position(|name| name == shown)?;
    let labels = names.iter().map(|name| Label::from(name.as_str()));
    let labels = labels.collect();
    (names.len() > 1).then(|| {
        picker(
            tr!("modeler.workspace.uv"),
            labels,
            chosen,
            move |modeler, chosen| modeler.lay_out(names.get(chosen).cloned()),
        )
    })
}

fn modes(modeler: &Modeler) -> ToolItem {
    let labels = || {
        [
            tr!("modeler.mode.shaded"),
            tr!("modeler.mode.clay"),
            tr!("modeler.mode.wire"),
            tr!("modeler.mode.parts"),
            tr!("modeler.mode.checker"),
        ]
    };
    let choose = |modeler: &mut Modeler, mode: usize| modeler.choose_mode(mode);
    let control = segmented(modeler.mode)
        .segments(labels())
        .glyphs([
            MaterialSymbol::PALETTE,
            MaterialSymbol::DEPLOYED_CODE,
            MaterialSymbol::GRID_4X4,
            MaterialSymbol::CATEGORY,
            MaterialSymbol::TEXTURE,
        ])
        .labelled()
        .focusless()
        .control_size(ControlSize::Small)
        .on_select(choose);
    ToolItem::from(control).overflow([menu_item(tr!("modeler.mode.title")).choices(
        labels(),
        Some(modeler.mode),
        choose,
    )])
}

fn picker<F>(title: Label, options: Vec<Label>, chosen: usize, choose: F) -> ToolItem
where
    F: Fn(&mut Modeler, usize) + Clone + 'static,
{
    let control = combo(Some(chosen))
        .options(options.clone())
        .placeholder(title.clone())
        .on_select(choose.clone())
        .control_size(ControlSize::Small)
        .width(PICKER);
    tool_item(control).overflow([menu_item(title).choices(options, Some(chosen), choose)])
}

fn outfits(modeler: &Modeler, shown: &Shown) -> ToolItem {
    let document = &shown.document;
    let keys: Vec<_> = document.outfits.keys().cloned().collect();
    let names = document
        .outfits
        .values()
        .map(|outfit| Label::from(outfit.definition.name.as_str()));
    let options = std::iter::once(tr!("modeler.outfit.body"))
        .chain(names)
        .collect();
    let worn = match &modeler.wearing {
        Wearing::Usual => document.info.default_outfit.as_ref(),
        Wearing::Body => None,
        Wearing::Outfit(key) => Some(key),
    };
    let chosen = worn
        .and_then(|worn| keys.iter().position(|key| key == worn))
        .map_or(0, |index| index + 1);
    picker(
        tr!("modeler.outfit.title"),
        options,
        chosen,
        move |modeler, chosen| {
            let key = chosen.checked_sub(1).and_then(|index| keys.get(index));
            modeler.wear(match key {
                Some(key) => Wearing::Outfit(key.clone()),
                None => Wearing::Body,
            });
        },
    )
}

fn poses(modeler: &Modeler, shown: &Shown) -> ToolItem {
    let poses = &shown.document.poses;
    let keys: Vec<_> = poses.keys().cloned().collect();
    let names = poses.values().map(|pose| Label::from(pose.name.as_str()));
    let options = std::iter::once(tr!("modeler.pose.rest"))
        .chain(names)
        .collect();
    let chosen = modeler
        .pose
        .as_ref()
        .and_then(|pose| keys.iter().position(|key| key == pose))
        .map_or(0, |index| index + 1);
    picker(
        tr!("modeler.pose.title"),
        options,
        chosen,
        move |modeler, chosen| {
            let key = chosen.checked_sub(1).and_then(|index| keys.get(index));
            modeler.strike(key.cloned());
        },
    )
}
