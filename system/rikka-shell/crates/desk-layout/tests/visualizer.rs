use desk_layout::visualizer::{Backing, Channels, Direction, Origin, Paint, Style, Swatch};
use desk_layout::{Content, Desks, Frame, Kind, Place, Visualizer, Widget, WidgetId};
use rikka_types::Color;

fn parsed(text: &str) -> Visualizer {
    let read = Desks::parse(text).expect("a desk");
    assert!(read.skipped.is_empty(), "{:?}", read.skipped);
    let layout = read.desks.layout(None).expect("the bare desk").clone();
    match &layout.widgets[0].content {
        Content::Visualizer(visualizer) => visualizer.clone(),
        other => panic!("not a visualizer: {other:?}"),
    }
}

fn written(fields: &str) -> String {
    format!(
        r#"
        [[desk]]

        [[desk.widget]]
        id = 1
        kind = "visualizer"
        {fields}
        "#
    )
}

#[test]
fn a_tuned_visualizer_round_trips() {
    let tuned = Visualizer {
        style: Style::Radial,
        bars: 96,
        lowest: 30,
        highest: 18_000,
        channels: Channels::Stereo,
        auto_gain: false,
        gain: 6.5,
        range: 72.0,
        smoothing: 0.15,
        fall: 0.8,
        spread: 0.35,
        peaks: true,
        thickness: 0.45,
        roundness: 0.25,
        origin: Origin::Top,
        fill: false,
        paint: Paint::Gradient,
        colors: [0xf38ba8, 0xfab387, 0xf9e2af, 0xa6e3a1]
            .map(|rgb| Swatch::new(Color::hex(rgb)))
            .to_vec(),
        direction: Direction::Frequency,
        opacity: 0.8,
        glow: 0.6,
        backing: Backing::Bare,
        art: false,
    };
    let mut desks = Desks::default();
    let mut widget = Widget::new(WidgetId(1), Content::Visualizer(tuned.clone()));
    assert_eq!(widget.place, Place::Free(Frame::STRIP));
    widget.place = Place::Free(Frame::new(0.05, 0.6, 0.9, 0.35));
    desks.layout_mut(None).widgets.push(widget);
    let read = Desks::parse(&desks.document()).expect("its own document");
    assert!(read.skipped.is_empty(), "{:?}", read.skipped);
    assert_eq!(read.desks, desks);
}

#[test]
fn an_empty_entry_reads_as_the_defaults() {
    assert_eq!(parsed(&written("")), Visualizer::default());
}

#[test]
fn out_of_range_values_are_pulled_back() {
    let visualizer = parsed(&written(
        r#"
        bars = 4000
        lowest = 900
        highest = 1200
        gain = 99.0
        range = 3.0
        smoothing = -1.0
        fall = 7.0
        thickness = 0.0
        opacity = 0.0
        glow = 2.0
        "#,
    ));
    assert_eq!(visualizer.bars, 160);
    assert_eq!(visualizer.lowest, 900);
    assert_eq!(visualizer.highest, 3_600);
    assert_eq!(visualizer.gain, 24.0);
    assert_eq!(visualizer.range, 24.0);
    assert_eq!(visualizer.smoothing, 0.0);
    assert_eq!(visualizer.fall, 1.0);
    assert_eq!(visualizer.thickness, 0.1);
    assert_eq!(visualizer.opacity, 0.1);
    assert_eq!(visualizer.glow, 1.0);
}

#[test]
fn unreadable_colors_are_dropped_and_the_palette_refilled() {
    let cases: [(&str, &[u32]); 3] = [
        (
            r##"colors = ["#ff0000", "teal", "#00ff00"]"##,
            &[0xff0000, 0x00ff00],
        ),
        (r##"colors = ["nope"]"##, &[0x89b4fa, 0xcba6f7]),
        (
            r##"colors = ["#111", "#222", "#333", "#444", "#555"]"##,
            &[0x111111, 0x222222, 0x333333, 0x444444],
        ),
    ];
    for (fields, expected) in cases {
        let colors: Vec<Color> = parsed(&written(fields))
            .colors
            .iter()
            .map(|swatch| swatch.color())
            .collect();
        let expected: Vec<Color> = expected.iter().map(|rgb| Color::hex(*rgb)).collect();
        assert_eq!(colors, expected, "{fields}");
    }
}

#[test]
fn only_visualizers_are_placed_freely() {
    for kind in Kind::ALL {
        assert_eq!(
            kind.default_place().is_free(),
            kind == Kind::Visualizer,
            "{kind:?}"
        );
        assert_eq!(
            kind.sizes().is_empty(),
            kind == Kind::Visualizer,
            "{kind:?}"
        );
    }
}

#[test]
fn frames_are_read_and_pulled_onto_the_screen() {
    let cases = [
        ("", Frame::STRIP),
        (
            "left = 0.1\ntop = 0.5\nwidth = 0.8\nheight = 0.25",
            Frame::new(0.1, 0.5, 0.8, 0.25),
        ),
        (
            "left = 0.9\ntop = -2.0\nwidth = 3.0\nheight = 0.0",
            Frame::new(0.0, 0.0, 1.0, 0.04),
        ),
        ("size = \"large\"\nx = 0.2\ny = 0.2", Frame::STRIP),
    ];
    for (fields, expected) in cases {
        let read = Desks::parse(&written(fields)).expect("a desk");
        let layout = read.desks.layout(None).expect("the bare desk");
        assert_eq!(layout.widgets[0].place, Place::Free(expected), "{fields}");
    }
}
