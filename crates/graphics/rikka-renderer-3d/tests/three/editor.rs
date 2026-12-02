use crate::support::{SIZE, ambient_frame, flat, quad, read, renderer};
use rikka_renderer::Renderer;
use rikka_renderer_3d::Three;
use rikka_renderer_3d::{
    Draw, EditorGrid, Error, GRID_STEPS, GridColors, GridPlane, OutlineSource, SelectionOutline,
    Viewport, ViewportConfig,
};

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const CENTER: usize = SIZE as usize / 2;

fn pixel(pixels: &[u8], x: usize, y: usize) -> [u8; 4] {
    let at = (y * SIZE as usize + x) * 4;
    [pixels[at], pixels[at + 1], pixels[at + 2], pixels[at + 3]]
}

fn count(pixels: &[u8], matches: impl Fn([u8; 4]) -> bool) -> usize {
    pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|texel| matches(**texel))
        .count()
}

fn viewport(renderer: &mut Renderer) -> Viewport {
    renderer
        .three()
        .create_viewport(ViewportConfig::new(SIZE, SIZE).samples(4))
        .expect("a viewport")
}

#[test]
fn edge_outlines_need_uploaded_edges() {
    let mut renderer = renderer();
    let mut view = viewport(&mut renderer);
    let mesh = quad(&mut renderer, 0.0, 0.4);
    let material = flat(&mut renderer, [0.2, 0.2, 0.2, 1.0]);
    let mut frame = ambient_frame(1.0);
    frame.selection_outline(SelectionOutline::default()).draw(
        Draw::new(mesh, material)
            .outlined(RED)
            .outline_source(OutlineSource::Edges),
    );
    assert!(matches!(
        renderer.three().render(&mut view, &frame),
        Err(Error::Invalid(_))
    ));
}

fn front_grid() -> EditorGrid {
    let mut steps = [0.0; GRID_STEPS];
    for (index, step) in steps.iter_mut().enumerate() {
        *step = 10f32.powi(index as i32);
    }
    EditorGrid {
        plane: GridPlane::Front,
        show_plane: true,
        axes: [true, true, false],
        aligned: false,
        steps,
        distance: 3.0,
        clip_end: 100.0,
        line_width: 1.0,
        colors: GridColors {
            line: [255, 255, 255, 128],
            emphasis: [255, 255, 255, 255],
            axes: [RED, GREEN, BLUE],
        },
    }
}

#[test]
fn editor_grid_draws_axes_in_their_colors() {
    let mut renderer = renderer();
    let mut view = viewport(&mut renderer);
    let mut frame = ambient_frame(1.0);
    frame.editor_grid(front_grid());
    let pixels = read(&mut renderer, &mut view, &frame);
    let row = (CENTER - 2..CENTER + 2)
        .max_by_key(|&y| pixel(&pixels, CENTER / 2, y)[0])
        .expect("a row");
    let axis = pixel(&pixels, CENTER / 2, row);
    assert!(
        axis[0] > 80 && axis[1] < axis[0] / 2,
        "the X axis is red: {axis:?}"
    );
    let column = (CENTER - 2..CENTER + 2)
        .max_by_key(|&x| pixel(&pixels, x, CENTER / 2)[1])
        .expect("a column");
    let axis = pixel(&pixels, column, CENTER / 2);
    assert!(
        axis[1] > 80 && axis[0] < axis[1] / 2,
        "the Y axis is green: {axis:?}"
    );
    let lines = count(&pixels, |texel| {
        texel[0] > 20 && texel[0].abs_diff(texel[1]) < 8 && texel[1].abs_diff(texel[2]) < 8
    });
    assert!(lines > 200, "grid lines draw: {lines}");
}
