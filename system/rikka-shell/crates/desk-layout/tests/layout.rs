use desk_layout::{Area, Content, Kind, Layout, Photos, Widget, WidgetId};
use rikka_types::{Point, Rect};

const SCREEN: Rect = Rect::new(0.0, 0.0, 1920.0, 1080.0);
const DESK: Rect = Rect::new(0.0, 40.0, 1920.0, 1040.0);

#[test]
fn widget_at_picks_topmost_under_point() {
    let area = Area::new(SCREEN, DESK);
    let layout = Layout {
        widgets: [1, 2]
            .map(|id| Widget::new(WidgetId(id), Content::Photos(Photos::default())))
            .to_vec(),
    };
    let centre = area.room().center();
    let hit = layout.widget_at(&area, centre).map(|(widget, _)| widget);
    assert_eq!(hit, Some(WidgetId(2)));
    assert_eq!(layout.widget_at(&area, Point::new(1.0, 41.0)), None);
}

#[test]
fn free_widgets_lie_beneath_the_grid() {
    let area = Area::new(SCREEN, DESK);
    let layout = Layout {
        widgets: vec![
            Widget::new(WidgetId(1), Content::new(Kind::Photos)),
            Widget::new(WidgetId(2), Content::new(Kind::Visualizer)),
        ],
    };
    let order: Vec<WidgetId> = layout.stacked().map(|widget| widget.id).collect();
    assert_eq!(order, [WidgetId(2), WidgetId(1)]);
    let strip = layout.rect_of(WidgetId(2), &area).expect("the visualizer");
    assert_eq!(
        (strip.min_x(), strip.width(), strip.max_y()),
        (0.0, 1920.0, 1080.0)
    );
    assert_eq!(layout.obstacles_except(None, &area).len(), 1);
}
