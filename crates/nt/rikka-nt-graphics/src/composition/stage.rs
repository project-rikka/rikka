use rikka_nt_motion::Way;
use rikka_nt_motion::area::{EVERYWHERE, NOWHERE, around, is_empty, overlap};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use rikka_sync::Mutex;

use super::abroad;
use super::calls::Height;
use super::composer::repaint;
use super::layout::Placement;
use super::painter::Painter;
use super::picture::{Item, Part, Shape};
use super::surfaces::Surface;
use crate::swapchain::{self, Frame, ShownWindow, screen};

#[derive(Clone, Debug)]
enum Drawing {
    Part(Part),
    Shapes(Arc<Surface>, Arc<[Shape]>),
}

#[derive(Clone, Debug)]
struct Level {
    drawing: Drawing,
    is_above_children: bool,
}

#[derive(Debug, Default)]
struct Window {
    items: [Vec<Item>; 3],
    below: [Option<[i32; 4]>; 3],
    windows: [Vec<ShownWindow>; 3],
    levels: Vec<Level>,
    drawn: Vec<Arc<Surface>>,
}

impl Window {
    fn has_shapes(&self) -> bool {
        self.levels
            .iter()
            .any(|level| matches!(level.drawing, Drawing::Shapes(..)))
    }
}

#[derive(Debug, Default)]
struct Stage {
    windows: HashMap<u64, Window>,
    homes: HashMap<u32, (u64, [u32; 2])>,
    sources: HashMap<u32, u64>,
}

static STAGE: Mutex<Option<Stage>> = Mutex::new(None);

impl Stage {
    fn in_window(&self, window: u64) -> HashSet<u32> {
        let homes = self.homes.iter();
        homes
            .filter(|(_, (home, _))| *home == window)
            .map(|(surface, _)| *surface)
            .collect()
    }
}

fn levels(items: [Vec<Item>; 3], drawn: &mut Vec<Arc<Surface>>) -> Vec<Level> {
    let [frame, back, front] = items;
    let first_above = frame.len() + back.len();
    let items: Vec<Item> = [frame, back, front].into_iter().flatten().collect();
    let mut levels = Vec::new();
    let mut shapes: Vec<Shape> = Vec::new();
    let mut first_shape = 0;
    let mut count = 0;
    let mut finish = |shapes: &mut Vec<Shape>, first: usize, levels: &mut Vec<Level>| {
        if shapes.is_empty() {
            return;
        }
        if drawn.len() == count {
            drawn.push(Arc::new(Surface::new()));
        }
        let shapes = std::mem::take(shapes).into();
        levels.push(Level {
            drawing: Drawing::Shapes(drawn[count].clone(), shapes),
            is_above_children: first >= first_above,
        });
        count += 1;
    };
    let sees_beneath = |item: &Item| matches!(item, Item::Shape(shape) if shape.sees_beneath());
    let drawn_together = items.iter().rposition(sees_beneath).unwrap_or(0);
    for (index, item) in items.into_iter().enumerate() {
        if index == first_above && index > drawn_together {
            finish(&mut shapes, first_shape, &mut levels);
        }
        if shapes.is_empty() {
            first_shape = index;
        }
        match item {
            Item::Part(part) if index < drawn_together => shapes.push(part.into_shape()),
            Item::Shape(shape) => shapes.push(shape),
            Item::Part(part) => {
                finish(&mut shapes, first_shape, &mut levels);
                levels.push(Level {
                    drawing: Drawing::Part(part),
                    is_above_children: index >= first_above,
                });
            }
        }
    }
    finish(&mut shapes, first_shape, &mut levels);
    drawn.truncate(count);
    levels
}

fn joined(one: [i32; 4], other: [i32; 4]) -> [i32; 4] {
    [
        one[0].min(other[0]),
        one[1].min(other[1]),
        one[2].max(other[2]),
        one[3].max(other[3]),
    ]
}

pub(super) fn set(
    window: u64,
    height: Height,
    items: Vec<Item>,
    below: [f32; 4],
    windows: Vec<ShownWindow>,
) {
    let mut stage = STAGE.lock();
    let stage = stage.get_or_insert_default();
    let is_bare = items.is_empty() && is_empty(below) && windows.is_empty();
    if is_bare && !stage.windows.contains_key(&window) {
        return;
    }
    let shown = stage.windows.entry(window).or_default();
    let below = (!is_empty(below)).then(|| below.map(|edge| edge.round() as i32));
    if std::mem::replace(&mut shown.below[height as usize], below) != below
        && let Some(screen) = screen()
    {
        let all = shown.below.iter().flatten().copied();
        screen.show_below(window, all.reduce(joined));
    }
    if shown.windows[height as usize] != windows
        && let Some(screen) = screen()
    {
        shown.windows[height as usize] = windows;
        screen.show_windows(window, shown.windows.concat());
    }
    let mut drawn = std::mem::take(&mut shown.drawn);
    shown.items[height as usize] = items;
    shown.levels = levels(shown.items.clone(), &mut drawn);
    shown.drawn = drawn;
    let has_shapes = shown.has_shapes();
    stage.sources.retain(|_, home| *home != window);
    if has_shapes {
        let shown = &stage.windows[&window];
        let mut sources = Vec::new();
        for level in &shown.levels {
            if let Drawing::Shapes(_, shapes) = &level.drawing {
                let mut add = |surface: &Arc<Surface>| sources.push(surface.number());
                shapes.iter().for_each(|shape| shape.surfaces(&mut add));
            }
        }
        for source in sources {
            stage.sources.insert(source, window);
        }
        repaint(window);
        return;
    }
    settle(stage, window, HashMap::new(), &HashSet::new());
}

pub(super) fn room_of(window: u64) -> [u32; 2] {
    screen()
        .and_then(|screen| screen.size(window))
        .unwrap_or_default()
}

pub(super) fn corner_radius(window: u64) -> f32 {
    screen().map_or(0.0, |screen| screen.corner_radius(window))
}

fn picture_of(shapes: &[Shape], room: [u32; 2]) -> Option<([i32; 2], [u32; 2])> {
    const STEP: i32 = 64;
    let bounds = shapes
        .iter()
        .filter_map(|shape| Some(around(shape.bounds()?, shape.seen_of_ground())))
        .fold(NOWHERE, around);
    let [width, height] = room;
    let seen = overlap(bounds, [0.0, 0.0, width as f32, height as f32]);
    if is_empty(seen) {
        return None;
    }
    let first = |edge: f32| (edge.floor() as i32).div_euclid(STEP) * STEP;
    let last = |edge: f32, most: u32| {
        let edge = edge.ceil() as i32;
        ((edge + STEP - 1).div_euclid(STEP) * STEP).min(most as i32)
    };
    let corner = [first(seen[0]), first(seen[1])];
    let end = [last(seen[2], width), last(seen[3], height)];
    Some((
        corner,
        [(end[0] - corner[0]) as u32, (end[1] - corner[1]) as u32],
    ))
}

pub(super) fn paint(painter: &mut Painter, window: u64) {
    let levels = {
        let stage = STAGE.lock();
        let shown = stage.as_ref().and_then(|stage| stage.windows.get(&window));
        match shown {
            Some(shown) if shown.has_shapes() => shown.levels.clone(),
            _ => return,
        }
    };
    let room = room_of(window);
    let mut painted = HashMap::new();
    for level in &levels {
        let Drawing::Shapes(surface, shapes) = &level.drawing else {
            continue;
        };
        for shape in shapes.iter() {
            shape.surfaces(&mut |source| source.canvas.wait_for(source.canvas.announced()));
        }
        let Some((corner, extent)) = picture_of(shapes, room) else {
            continue;
        };
        match painter.paint(surface.destination(), extent, corner, shapes) {
            Ok(frame) => {
                painted.insert(surface.number(), (corner, frame));
            }
            Err(error) => tracing::warn!("failed to draw visuals: {error}"),
        }
    }
    let mut stage = STAGE.lock();
    match &mut *stage {
        Some(stage) => settle(stage, window, painted, &HashSet::new()),
        None => pass_over(painted),
    }
}

fn pass_over(painted: HashMap<u32, ([i32; 2], Frame)>) {
    for (_, frame) in painted.into_values() {
        frame.pass_over();
    }
}

fn settle(
    stage: &mut Stage,
    window: u64,
    mut painted: HashMap<u32, ([i32; 2], Frame)>,
    renewed: &HashSet<u32>,
) {
    let before = stage.in_window(window);
    stage.homes.retain(|_, (home, _)| *home != window);
    let (Some(screen), Some(shown)) = (screen(), stage.windows.get(&window)) else {
        pass_over(painted);
        return;
    };
    let room = screen.size(window).unwrap_or_default();
    let mut layers = Vec::new();
    let mut frames = Vec::new();
    for level in &shown.levels {
        let (surface, placement) = match &level.drawing {
            Drawing::Part(Part { bitmap, placement }) => (&bitmap.surface, *placement),
            Drawing::Shapes(surface, _) => {
                let Some((corner, frame)) = painted.remove(&surface.number()) else {
                    continue;
                };
                frames.push((surface.number(), frame));
                let [x, y] = corner.map(|side| side as f32);
                let placement = Placement {
                    way: Way::offset(x, y),
                    clip: EVERYWHERE,
                    opacity: 1.0,
                };
                (surface, placement)
            }
        };
        let to = surface.destination();
        let number = surface.number();
        let own_extent = swapchain::extent(to);
        let extent = own_extent.or_else(|| abroad::extent(number));
        stage
            .homes
            .insert(number, (window, extent.unwrap_or_default()));
        let layer = extent
            .and_then(|extent| placement.layer(number, extent, room, level.is_above_children));
        let Some(layer) = layer else {
            continue;
        };
        layers.push(layer);
        if own_extent.is_none() {
            frames.extend(abroad::move_in(number, window).map(|frame| (number, frame)));
        }
        let is_new = !before.contains(&number) || renewed.contains(&number);
        if is_new && matches!(level.drawing, Drawing::Part(_)) {
            frames.extend(swapchain::latest(to).map(|frame| (number, frame)));
        }
    }
    pass_over(painted);
    let gone = before
        .iter()
        .filter(|number| !stage.homes.contains_key(number));
    gone.for_each(|number| abroad::move_out(*number));
    tracing::debug!(window, ?room, ?layers, "layers of window");
    if !screen.arrange(window, layers) {
        stage.homes.retain(|_, (home, _)| *home != window);
        frames.into_iter().for_each(|(_, frame)| frame.pass_over());
        return;
    }
    for (number, frame) in frames {
        if !screen.show_layer(window, number, frame.clone()) {
            frame.pass_over();
        }
    }
}

pub(crate) fn show_picture(number: u32, frame: Frame) -> bool {
    tracing::trace!(
        number,
        frame.number,
        frame.picture.width,
        frame.picture.height,
        "picture for surface"
    );
    let mut stage = STAGE.lock();
    let Some(stage) = &mut *stage else {
        return abroad::show(number, frame, true);
    };
    if let Some(window) = stage.sources.get(&number) {
        repaint(*window);
    }
    let Some(&(window, extent)) = stage.homes.get(&number) else {
        return abroad::show(number, frame, false);
    };
    if extent != [frame.picture.width, frame.picture.height] {
        place_again(stage, window, &HashSet::from([number]));
    }
    screen().is_some_and(|screen| screen.show_layer(window, number, frame))
}

fn place_again(stage: &mut Stage, window: u64, renewed: &HashSet<u32>) {
    match stage.windows.get(&window) {
        Some(shown) if shown.has_shapes() => repaint(window),
        Some(_) => settle(stage, window, HashMap::new(), renewed),
        None => {}
    }
}

pub(super) fn window_changed(window: u64) {
    let mut stage = STAGE.lock();
    if let Some(stage) = &mut *stage {
        let all = stage.in_window(window);
        place_again(stage, window, &all);
    }
}
