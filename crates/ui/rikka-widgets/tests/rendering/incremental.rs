use std::time::{Duration, Instant};

use rikka_renderer::{OffscreenTarget, Preparer, Renderer, Scene, SceneFrame};
use rikka_test_property::{Property, Source};
use rikka_test_renderer::TestRenderer;
use rikka_theme::{MaterialYou, Theme, Variant};
use rikka_types::{Color, Size};
use rikka_ui::*;
use rikka_widgets::*;

use crate::common::{UNCOVERED, renderer};

const VIEW: u32 = 320;

const FRAME: Duration = Duration::from_millis(16);

#[derive(Clone, State)]
struct Page {
    label: String,
    lead: f32,
    rows: Vec<String>,
    looking: usize,
    ahead: usize,
    pushable: bool,
}

fn page_view(page: &Page) -> Element {
    let label = text(page.label.clone())
        .build()
        .keyed(page.label.clone())
        .transition(fade());
    let looking = segmented(page.looking)
        .segments(["Changes", "History"])
        .glyphs([MaterialSymbol::EDIT_DOCUMENT, MaterialSymbol::HISTORY])
        .control_size(ControlSize::Small)
        .fill_width()
        .build();
    let mut pushed = vec![
        icon(MaterialSymbol::CLOUD_UPLOAD)
            .extent(Length::px(16.0))
            .build(),
        text("Push").caption().no_wrap().build(),
    ];
    if page.ahead > 0 {
        pushed.push(text(page.ahead.to_string()).caption().no_wrap().build());
    }
    let push = button(row_of(pushed).gap(4.0).align_items(Align::Center))
        .secondary()
        .small()
        .enabled(page.pushable)
        .fill_width()
        .build();
    let rows = page.rows.iter().map(|row| text(row.clone()).build());
    column_of(
        [
            looking,
            container(label)
                .glass()
                .padding(Inset::exact(page.lead * 0.5, 8.0, 8.0, page.lead))
                .build(),
        ]
        .into_iter()
        .chain(rows)
        .chain([push]),
    )
    .gap(4.0)
    .build()
}

#[derive(Debug)]
enum Change {
    Label(&'static str),
    Lead(u8),
    Look,
    Ahead(usize),
    Push,
    Insert { row: usize, number: u8 },
    Remove { row: usize },
    Extend { row: usize, tail: &'static str },
}

fn change(source: &mut Source) -> Change {
    let row = source.below(9);
    match source.below(8) {
        0 => Change::Label(source.pick(&["Push 9", "↑ Push · 95", "Push", "最適化してから"])),
        1 => Change::Lead(source.int(0..40u8)),
        2 => Change::Look,
        3 => Change::Ahead(source.pick(&[0, 3, 9, 95])),
        4 => Change::Push,
        5 => Change::Insert {
            row,
            number: source.int(0..100u8),
        },
        6 => Change::Remove { row },
        _ => Change::Extend {
            row,
            tail: source.pick(&[" and more", "、", "?"]),
        },
    }
}

fn changed(page: &mut Page, change: &Change) {
    let rows = page.rows.len();
    match *change {
        Change::Label(label) => page.label = label.into(),
        Change::Lead(lead) => page.lead = 2.0 + f32::from(lead) * 0.37,
        Change::Look => page.looking = 1 - page.looking,
        Change::Ahead(ahead) => page.ahead = ahead,
        Change::Push => page.pushable = !page.pushable,
        Change::Insert { row, number } if rows < 9 => {
            page.rows
                .insert(row % (rows + 1), format!("row {number} を足した"));
        }
        Change::Remove { row } if rows > 1 => {
            page.rows.remove(row % rows);
        }
        Change::Insert { .. } | Change::Remove { .. } => {}
        Change::Extend { row, tail } => page.rows[row % rows].push_str(tail),
    }
}

fn opening() -> Page {
    Page {
        label: "Push 9".into(),
        lead: 8.0,
        rows: (0..6).map(|row| format!("row {row} 最適化")).collect(),
        looking: 0,
        ahead: 3,
        pushable: true,
    }
}

fn open_ui(page: &Page, theme: &Theme, scale: f32) -> TypedUi<Page> {
    let mut ui = TypedUi::new(page.clone(), page_view, theme.clone());
    ui.set_background(Some(UNCOVERED));
    let logical = VIEW as f32 / scale;
    ui.set_viewport(Size::new(logical, logical), scale);
    ui
}

fn fresh(renderer: &mut Renderer, page: &Page, theme: &Theme, scale: f32) -> Vec<u8> {
    let mut target = renderer.create_target(VIEW, VIEW).unwrap();
    let mut scene = Scene::new();
    let mut ui = open_ui(page, theme, scale);
    let start = Instant::now();
    ui.render(Rendering::new(&mut scene).with_time(start));
    ui.render(Rendering::new(&mut scene).with_time(start + Duration::from_secs(2)));
    renderer.draw(&mut scene, &mut target).unwrap();
    renderer.read_pixels(&mut target).unwrap()
}

fn differing(drawn: &[u8], expected: &[u8]) -> Option<(usize, (usize, usize, usize, usize))> {
    let mut count = 0;
    let mut bounds = (usize::MAX, usize::MAX, 0, 0);
    for (index, (a, b)) in drawn.chunks(4).zip(expected.chunks(4)).enumerate() {
        if a.iter().zip(b).any(|(a, b)| a.abs_diff(*b) > 24) {
            count += 1;
            let (x, y) = (index % VIEW as usize, index / VIEW as usize);
            bounds = (
                bounds.0.min(x),
                bounds.1.min(y),
                bounds.2.max(x),
                bounds.3.max(y),
            );
        }
    }
    (count > 0).then_some((count, bounds))
}

struct Replay {
    renderer: TestRenderer,
    target: OffscreenTarget,
    scene: Scene,
    mirror: Scene,
    frame: SceneFrame,
    preparer: Preparer,
    ui: TypedUi<Page>,
    now: Instant,
}

impl Replay {
    fn open(theme: &Theme, scale: f32) -> Replay {
        let mut renderer = renderer();
        let target = renderer.create_target(VIEW, VIEW).unwrap();
        let preparer = renderer.preparer();
        Replay {
            renderer,
            target,
            scene: Scene::new(),
            mirror: Scene::new(),
            frame: SceneFrame::default(),
            preparer,
            ui: open_ui(&opening(), theme, scale),
            now: Instant::now(),
        }
    }

    fn settle(&mut self) -> Vec<u8> {
        for _ in 0..240 {
            self.now += FRAME;
            if self.ui.needs_render() {
                self.ui
                    .render(Rendering::new(&mut self.scene).with_time(self.now));
            }
            self.scene.take_frame(&mut self.frame);
            self.mirror.apply(&mut self.frame);
            self.preparer.prepare(&mut self.mirror).unwrap();
            self.renderer
                .draw(&mut self.mirror, &mut self.target)
                .unwrap();
            if !self.mirror.is_animating() && !self.ui.needs_render() {
                break;
            }
        }
        self.renderer.read_pixels(&mut self.target).unwrap()
    }
}

fn assert_replay_matches_fresh(theme: &Theme, scale: f32, pages: &[Page]) {
    let mut replay = Replay::open(theme, scale);
    for (at, page) in pages.iter().enumerate() {
        let changed = page.clone();
        replay.ui.update(|state| *state = changed);
        let drawn = replay.settle();
        let expected = fresh(&mut replay.renderer, page, theme, scale);
        if let Some((count, bounds)) = differing(&drawn, &expected) {
            panic!("change {at}: {count} pixels in {bounds:?} differ from fresh draw");
        }
    }
}

#[derive(Debug)]
struct Wandering {
    liquid: bool,
    scale: f32,
    changes: Vec<Change>,
}

fn wandering(source: &mut Source) -> Wandering {
    Wandering {
        liquid: source.bool(),
        scale: source.pick(&[1.0, 1.25, 1.5, 1.75]),
        changes: source.vec(1..=24, change),
    }
}

fn liquid() -> Theme {
    let liquid = MaterialYou::new(Color::rgb(0.78, 0.56, 0.82))
        .spec(Variant::Light)
        .liquid();
    Theme::from_spec(&liquid)
}

#[test]
fn incremental_frames_match_fresh_draw() {
    Property::new().cases(16).check(wandering, |wandering| {
        let theme = match wandering.liquid {
            true => liquid(),
            false => Theme::dark(),
        };
        let mut page = opening();
        let pages: Vec<Page> = wandering
            .changes
            .iter()
            .map(|change| {
                changed(&mut page, change);
                page.clone()
            })
            .collect();
        assert_replay_matches_fresh(&theme, wandering.scale, &pages);
    });
}
