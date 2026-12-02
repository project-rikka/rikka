use std::sync::Arc;

use rikka_renderer::Scene;
use rikka_theme::Theme;
use rikka_types::{Color, Key, KeyCode, KeyLocation, Modifiers, Point, PointerButton, Size};
use rikka_ui::{Element, Event, State, Styled, TypedUi, View};
use rikka_widgets::node_canvas::{
    CanvasEdit, CanvasFrame, CanvasLink, CanvasNode, CanvasPort, CanvasView, Extend, FrameKey,
    Geometry, Hit, Item, NodeGraph, NodeKey, PortAddr, Selection, link_curve, node_canvas,
};

const WHITE: Color = Color::rgb(1.0, 1.0, 1.0);

fn graph() -> NodeGraph {
    let source = CanvasNode::new(NodeKey(1), "Source", Point::new(0.0, 0.0))
        .output(CanvasPort::new("colour", WHITE))
        .output(CanvasPort::new("alpha", WHITE));
    let sink = CanvasNode::new(NodeKey(2), "Sink", Point::new(400.0, 0.0))
        .input(CanvasPort::new("base", WHITE))
        .input(CanvasPort::new("blend", WHITE));
    let below = CanvasNode::new(NodeKey(3), "Below", Point::new(0.0, 300.0))
        .output(CanvasPort::new("value", WHITE));
    NodeGraph {
        nodes: vec![source, sink, below],
        links: vec![CanvasLink::new(
            PortAddr::output(NodeKey(1), 0),
            PortAddr::input(NodeKey(2), 1),
        )],
        frames: vec![
            CanvasFrame::group(FrameKey(7), "Inputs", vec![NodeKey(1)]),
            CanvasFrame::comment(
                FrameKey(8),
                "Note",
                Point::new(700.0, 500.0),
                Size::new(200.0, 120.0),
            ),
        ],
    }
}

#[test]
fn hits_follow_ports_nodes_links_and_frames_at_any_view() {
    let graph = graph();
    let geometry = Geometry::new(&graph);
    let link = graph.links[0];
    let from = geometry.anchor(link.from).unwrap();
    let to = geometry.anchor(link.to).unwrap();
    let middle = link_curve(from, to)[12];
    let views = [
        CanvasView::default(),
        CanvasView {
            pan: Point::new(-120.0, 40.0),
            zoom: 0.5,
        },
        CanvasView {
            pan: Point::new(30.0, -10.0),
            zoom: 2.0,
        },
    ];
    for view in views {
        let at = |graph_point: Point| view.to_local(graph_point);
        let cases = [
            (at(from), Hit::Port(link.from)),
            (at(to + Point::new(2.0, -3.0)), Hit::Port(link.to)),
            (at(Point::new(60.0, 10.0)), Hit::Node(NodeKey(1))),
            (at(middle), Hit::Link(link)),
            (at(Point::new(-10.0, -30.0)), Hit::FrameTitle(FrameKey(7))),
            (at(Point::new(-10.0, 40.0)), Hit::Frame(FrameKey(7))),
            (at(Point::new(895.0, 615.0)), Hit::FrameGrip(FrameKey(8))),
            (at(Point::new(750.0, 510.0)), Hit::FrameTitle(FrameKey(8))),
            (at(Point::new(250.0, 600.0)), Hit::Empty),
        ];
        for (point, expected) in cases {
            assert_eq!(
                geometry.hit(&graph, &view, point),
                expected,
                "at {point:?} under {view:?}"
            );
        }
    }
}

#[test]
fn selection_follows_clicks_and_boxes() {
    let one = Item::Node(NodeKey(1));
    let two = Item::Node(NodeKey(2));
    let three = Item::Node(NodeKey(3));
    let start = Selection::of([one, two]);
    let shift = Modifiers {
        shift: true,
        ..Modifiers::NONE
    };
    let control = Modifiers {
        control: true,
        ..Modifiers::NONE
    };
    assert_eq!(Extend::from_modifiers(Modifiers::NONE), Extend::Replace);
    assert_eq!(Extend::from_modifiers(shift), Extend::Add);
    assert_eq!(Extend::from_modifiers(control), Extend::Toggle);
    let cases = [
        (start.picked(three, Extend::Replace), vec![three]),
        (start.picked(three, Extend::Add), vec![one, two, three]),
        (start.picked(two, Extend::Toggle), vec![one]),
        (start.pressed(two, Extend::Replace), vec![one, two]),
        (start.pressed(three, Extend::Replace), vec![three]),
        (start.boxed([two, three], Extend::Replace), vec![two, three]),
        (
            start.boxed([two, three], Extend::Add),
            vec![one, two, three],
        ),
        (start.boxed([two, three], Extend::Toggle), vec![one, three]),
    ];
    for (index, (got, want)) in cases.into_iter().enumerate() {
        assert_eq!(got, Selection::of(want), "case {index}");
    }
}

const ROOM: Size = Size::new(640.0, 480.0);

#[derive(State)]
struct Board {
    graph: Arc<NodeGraph>,
    selection: Selection,
    edits: Vec<CanvasEdit>,
}

fn board(board: &Board) -> Element {
    node_canvas(Arc::clone(&board.graph), board.selection.clone())
        .on_select(|board: &mut Board, selection: Selection| board.selection = selection)
        .on_edit(|board: &mut Board, edit: CanvasEdit| board.edits.push(edit))
        .fill()
        .build()
}

fn mount(graph: &Arc<NodeGraph>) -> (TypedUi<Board>, Scene) {
    let mut scene = Scene::new();
    let mut ui = TypedUi::new(
        Board {
            graph: Arc::clone(graph),
            selection: Selection::default(),
            edits: Vec::new(),
        },
        board,
        Theme::dark(),
    );
    ui.set_viewport(ROOM, 1.0);
    ui.render(&mut scene);
    ui.render(&mut scene);
    (ui, scene)
}

fn drag(ui: &mut TypedUi<Board>, scene: &mut Scene, from: Point, to: Point) {
    ui.handle_event(Event::PointerMoved(from));
    ui.handle_event(Event::PointerPressed {
        position: from,
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
    });
    ui.render(&mut *scene);
    for step in 1..=4 {
        let at = from + (to - from) * (step as f32 / 4.0);
        ui.handle_event(Event::PointerMoved(at));
        ui.render(&mut *scene);
    }
    ui.handle_event(Event::PointerReleased {
        position: to,
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
    });
    ui.render(&mut *scene);
}

#[test]
fn dragging_links_nodes_and_boxes_reports_edits() {
    let graph = Arc::new(graph());
    let geometry = Geometry::new(&graph);
    let view = CanvasView::framing(geometry.bounds().unwrap(), ROOM);
    let screen = |point: Point| view.to_local(point);
    let (mut ui, mut scene) = mount(&graph);

    let output = PortAddr::output(NodeKey(1), 1);
    let input = PortAddr::input(NodeKey(2), 0);
    drag(
        &mut ui,
        &mut scene,
        screen(geometry.anchor(output).unwrap()),
        screen(geometry.anchor(input).unwrap()),
    );
    let start = graph.nodes[2].position;
    let grip = screen(start + Point::new(40.0, 10.0));
    drag(&mut ui, &mut scene, grip, grip + Point::new(30.0, 15.0));
    let corner = screen(Point::new(-40.0, 280.0));
    drag(
        &mut ui,
        &mut scene,
        corner,
        screen(Point::new(120.0, 330.0)),
    );

    let board = ui.state();
    assert_eq!(board.edits.len(), 2, "{:?}", board.edits);
    assert_eq!(
        board.edits[0],
        CanvasEdit::Connect {
            from: output,
            to: input,
            replacing: None,
        }
    );
    let CanvasEdit::Move(moves) = &board.edits[1] else {
        panic!("the node drag moves: {:?}", board.edits[1]);
    };
    assert_eq!(moves.len(), 1);
    assert_eq!(moves[0].0, NodeKey(3));
    let moved = moves[0].1 - start;
    assert!(
        (moved.x - 30.0 / view.zoom).abs() < 0.01 && (moved.y - 15.0 / view.zoom).abs() < 0.01,
        "{moved:?}"
    );
    assert_eq!(board.selection, Selection::of([Item::Node(NodeKey(3))]));

    ui.handle_event(Event::KeyPressed {
        key: Key::Delete,
        code: KeyCode::UNKNOWN,
        location: KeyLocation::Standard,
        modifiers: Modifiers::NONE,
    });
    assert_eq!(
        ui.state().edits.last(),
        Some(&CanvasEdit::Delete(Selection::of([Item::Node(NodeKey(3))])))
    );
}
