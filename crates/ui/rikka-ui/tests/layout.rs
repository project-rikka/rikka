use rikka_test_property::{Property, Source};
use rikka_types::{Point, Rect, Size};
use rikka_ui::{
    Align, Axis, Inset, Justify, Layout, LayoutNode, LayoutTree, Length, MeasureSpec, Pin,
};

const DEPTH: usize = 3;
const PIXEL: f32 = 1.0;

#[derive(Clone, Debug)]
struct Spec {
    layout: Layout,
    content: Option<Size>,
    children: Vec<Spec>,
}

fn px(source: &mut Source, most: u16) -> f32 {
    f32::from(source.int(0..=most))
}

fn length(source: &mut Source) -> Length {
    match source.below(4) {
        0 => Length::FILL,
        1 => Length::px(px(source, 300)),
        2 => Length::portion(f32::from(source.int(1..=3u8))),
        _ => Length::HUG,
    }
}

fn bound(source: &mut Source, most: u16) -> Length {
    match source.bool() {
        true => Length::px(px(source, most)),
        false => Length::HUG,
    }
}

fn layout(source: &mut Source) -> Layout {
    let mut layout = match source.bool() {
        true => Layout::row(),
        false => Layout::column(),
    };
    layout.wrap = source.chance(0.2);
    if source.chance(0.1) {
        layout = layout.scrolling(source.pick(&[Axis::Horizontal, Axis::Vertical]));
    }
    layout.align_items = source
        .bool()
        .then(|| source.pick(&[Align::Start, Align::Center, Align::End, Align::Stretch]));
    layout.justify = source
        .bool()
        .then(|| source.pick(&[Justify::Start, Justify::Center, Justify::End]));
    if source.chance(0.2) {
        layout = layout.aspect_ratio(source.pick(&[0.5, 1.0, 16.0 / 9.0]));
    }
    layout
        .gap_exact(px(source, 12), px(source, 12))
        .padding(Inset::exact(
            px(source, 10),
            px(source, 10),
            px(source, 10),
            px(source, 10),
        ))
        .size(length(source), length(source))
        .min_width(bound(source, 200))
        .min_height(bound(source, 200))
        .max_width(bound(source, 300))
        .max_height(bound(source, 300))
        .grow(f32::from(source.int(0..=2u8)))
        .shrink(f32::from(source.int(0..=1u8)))
}

fn content(source: &mut Source) -> Size {
    Size::new(px(source, 120), px(source, 120))
}

fn spec(source: &mut Source, depth: usize) -> Spec {
    let leaf = depth == 0 || source.chance(0.4);
    Spec {
        layout: layout(source),
        content: leaf.then(|| content(source)),
        children: match leaf {
            true => Vec::new(),
            false => source.vec(0..=4, |source| spec(source, depth - 1)),
        },
    }
}

#[derive(Debug)]
enum Edit {
    Restyle(usize, Layout),
    Remeasure(usize, Size),
    Reverse(usize),
    Prune(usize),
    Viewport(Size),
    ViewportHeight(f32),
}

#[derive(Debug)]
struct Relayout {
    root: Spec,
    viewport: Size,
    edits: Vec<Edit>,
}

fn viewport(source: &mut Source) -> Size {
    Size::new(px(source, 800), px(source, 600))
}

fn relayout(source: &mut Source) -> Relayout {
    Relayout {
        root: spec(source, DEPTH),
        viewport: viewport(source),
        edits: source.vec(1..=8, |source| {
            let at = source.below(64);
            match source.below(6) {
                0 => Edit::Restyle(at, layout(source)),
                1 => Edit::Remeasure(at, content(source)),
                2 => Edit::Reverse(at),
                3 => Edit::Prune(at),
                4 => Edit::Viewport(viewport(source)),
                _ => Edit::ViewportHeight(px(source, 600)),
            }
        }),
    }
}

struct Built {
    spec: Spec,
    node: LayoutNode,
    children: Vec<Built>,
}

fn build(tree: &mut LayoutTree, spec: &Spec) -> Built {
    let node = match spec.content {
        Some(content) => tree.leaf(spec.layout, MeasureSpec::Fixed(content)),
        None => tree.container(spec.layout),
    };
    let children: Vec<Built> = spec
        .children
        .iter()
        .map(|child| build(tree, child))
        .collect();
    let nodes: Vec<LayoutNode> = children.iter().map(|child| child.node).collect();
    tree.set_children(node, &nodes);
    Built {
        spec: spec.clone(),
        node,
        children,
    }
}

impl Built {
    fn count(&self) -> usize {
        1 + self.children.iter().map(Built::count).sum::<usize>()
    }

    fn nth(&mut self, index: usize) -> &mut Built {
        let mut index = index % self.count();
        let mut built = self;
        while index > 0 {
            index -= 1;
            let mut children = built.children.iter_mut();
            built = loop {
                let child = children.next().expect("the index is in the tree");
                let count = child.count();
                if index < count {
                    break child;
                }
                index -= count;
            };
        }
        built
    }

    fn spec(&self) -> Spec {
        Spec {
            layout: self.spec.layout,
            content: self.spec.content,
            children: self.children.iter().map(Built::spec).collect(),
        }
    }

    fn rects(&self, tree: &LayoutTree, into: &mut Vec<(Rect, Layout)>) {
        into.push((tree.rect(self.node), self.spec.layout));
        for child in &self.children {
            child.rects(tree, into);
        }
    }

    fn relink(&self, tree: &mut LayoutTree) {
        let nodes: Vec<LayoutNode> = self.children.iter().map(|child| child.node).collect();
        tree.set_children(self.node, &nodes);
    }
}

fn apply(tree: &mut LayoutTree, root: &mut Built, viewport: &mut Size, edit: &Edit) {
    match *edit {
        Edit::Restyle(at, layout) => {
            let built = root.nth(at);
            built.spec.layout = layout;
            tree.set_layout(built.node, layout);
        }
        Edit::Remeasure(at, content) => {
            let built = root.nth(at);
            if built.spec.content.is_some() {
                built.spec.content = Some(content);
                tree.set_measure(built.node, Some(MeasureSpec::Fixed(content)));
            }
        }
        Edit::Reverse(at) => {
            let built = root.nth(at);
            built.children.reverse();
            built.relink(tree);
        }
        Edit::Prune(at) => {
            let built = root.nth(at);
            if !built.children.is_empty() {
                built.children.remove(at % built.children.len());
                built.relink(tree);
            }
        }
        Edit::Viewport(size) => *viewport = size,
        Edit::ViewportHeight(height) => viewport.height = height,
    }
}

fn solved(tree: &mut LayoutTree, root: &Built, viewport: Size) -> Vec<(Rect, Layout)> {
    tree.solve(root.node, viewport);
    let mut rects = Vec::new();
    root.rects(tree, &mut rects);
    rects
}

fn assert_bounds(rects: &[(Rect, Layout)]) {
    for (index, (rect, layout)) in rects.iter().enumerate() {
        let size = rect.size;
        assert!(
            rect.origin.x.is_finite()
                && rect.origin.y.is_finite()
                && size.width.is_finite()
                && size.height.is_finite()
                && size.width >= 0.0
                && size.height >= 0.0,
            "node {index} laid out at {rect:?}"
        );
        if index == 0 {
            continue;
        }
        let padding = layout.padding;
        for (extent, least, most, inset, axis) in [
            (
                size.width,
                layout.min.width,
                layout.max.width,
                padding.horizontal(),
                "width",
            ),
            (
                size.height,
                layout.min.height,
                layout.max.height,
                padding.vertical(),
                "height",
            ),
        ] {
            let least = least.fixed();
            if let Some(least) = least {
                assert!(
                    extent >= least - PIXEL,
                    "node {index} {axis} {extent} below its minimum {least}"
                );
            }
            let most = most.fixed().map(|most| most.max(inset));
            if let Some(most) = most.filter(|most| least.is_none_or(|least| *most >= least)) {
                assert!(
                    extent <= most + PIXEL,
                    "node {index} {axis} {extent} above its maximum {most}"
                );
            }
        }
    }
}

#[test]
fn pinned_children_measure_their_offset_from_the_pinned_corner() {
    let parent = Size::new(300.0, 200.0);
    let child = Size::new(40.0, 20.0);
    for (pin, expected) in [
        (Pin::TopStart, Point::new(14.0, 7.0)),
        (Pin::TopEnd, Point::new(248.0, 7.0)),
        (Pin::BottomStart, Point::new(14.0, 171.0)),
        (Pin::BottomEnd, Point::new(248.0, 171.0)),
    ] {
        let mut tree = LayoutTree::new();
        let root = tree
            .container(Layout::column().size(Length::px(parent.width), Length::px(parent.height)));
        let pinned = tree.container(
            Layout {
                margin: Inset::exact(1.0, 2.0, 3.0, 4.0),
                inset: Some(Point::new(10.0, 6.0)),
                pin,
                ..Layout::DEFAULT
            }
            .size(Length::px(child.width), Length::px(child.height)),
        );
        tree.set_children(root, &[pinned]);
        tree.solve(root, parent);
        assert_eq!(
            tree.rect(pinned),
            Rect::from_origin_size(expected, child),
            "{pin:?}"
        );
    }
}

#[test]
fn a_proportioned_box_keeps_its_shape_where_height_runs_out() {
    let (tall, short) = (Size::new(320.0, 400.0), Size::new(320.0, 130.0));
    let whole = Rect::new(0.0, 0.0, 320.0, 180.0);
    let narrowed = Rect::new(80.0, 0.0, 160.0, 90.0);
    for by_row in [false, true] {
        let mut tree = LayoutTree::new();
        let root = tree.container(Layout::column().size(Length::FILL, Length::FILL));
        let foot = tree.container(Layout::row().size(Length::FILL, Length::px(40.0)).fixed());
        let shape = Layout {
            align_self: Some(Align::Center),
            ..Layout::row()
        }
        .width(Length::FILL)
        .aspect_ratio(16.0 / 9.0);
        let shaped = tree.container(shape);
        let content = tree.container(Layout::row().size(Length::FILL, Length::FILL));
        tree.set_children(shaped, &[content]);
        let around = tree.container(match by_row {
            true => Layout::row().justify(Justify::Center),
            false => Layout::column(),
        });
        tree.set_children(around, &[shaped]);
        tree.set_children(root, &[around, foot]);
        for (room, expected) in [(tall, whole), (short, narrowed), (tall, whole)] {
            tree.solve(root, room);
            assert_eq!(tree.rect(shaped).size, expected.size, "by row: {by_row}");
            assert_eq!(tree.rect(content).size, expected.size, "by row: {by_row}");
            assert_eq!(tree.rect(shaped).x(), expected.x(), "by row: {by_row}");
        }
    }
}

#[test]
fn incremental_layout_matches_a_fresh_solve() {
    Property::new().check(relayout, |relayout| {
        let mut tree = LayoutTree::new();
        let mut root = build(&mut tree, &relayout.root);
        let mut viewport = relayout.viewport;
        let first = solved(&mut tree, &root, viewport);
        assert_bounds(&first);
        for (at, edit) in relayout.edits.iter().enumerate() {
            apply(&mut tree, &mut root, &mut viewport, edit);
            let incremental = solved(&mut tree, &root, viewport);
            let mut fresh_tree = LayoutTree::new();
            let fresh_root = build(&mut fresh_tree, &root.spec());
            let fresh = solved(&mut fresh_tree, &fresh_root, viewport);
            assert_eq!(
                incremental, fresh,
                "edit {at} ({edit:?}) left the incremental layout apart from a fresh solve"
            );
            assert_eq!(
                solved(&mut tree, &root, viewport),
                incremental,
                "solving again after edit {at} moved nodes"
            );
            assert_bounds(&incremental);
        }
    });
}
