use std::fs::{File, OpenOptions};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use gbm::{BufferObjectFlags, Format as GbmFormat, Modifier};
use rikka_gpu::{DRM_FORMAT_MOD_LINEAR, DmabufPlane};
use rikka_renderer::{DamageSource, DmabufSpec, Node, Renderer, Scene};
use rikka_types::{Color, Rect};

const WIDTH: u32 = 256;
const HEIGHT: u32 = 128;
const XRGB8888: u32 = GbmFormat::Xrgb8888 as u32;
const FILL: u32 = 0x3366cc;

const RENDER_NODE: &str = "/dev/dri/renderD128";

fn render_node(app_name: &str) -> Option<(gbm::Device<File>, Renderer)> {
    if !Path::new(RENDER_NODE).exists() {
        eprintln!("{RENDER_NODE} is absent; skipping");
        return None;
    }
    let node = OpenOptions::new()
        .read(true)
        .write(true)
        .open(RENDER_NODE)
        .expect("the render node opens");
    let dev = node.metadata().expect("render node metadata").rdev();
    let (major, minor) = (libc::major(dev), libc::minor(dev));
    rikka_test_renderer::init_tracing();
    let renderer = Renderer::new(
        &rikka_gpu::Gpu::builder()
            .app_name(app_name)
            .drm_node(major, minor)
            .build()
            .expect("a Vulkan device drives the render node"),
    )
    .expect("a Vulkan device drives the render node");
    let nodes = renderer
        .gpu()
        .drm_nodes()
        .expect("the driver reports its DRM nodes");
    assert!(
        nodes.matches((major, minor)),
        "the selected GPU is not the one behind {RENDER_NODE}: {nodes:?}"
    );
    Some((
        gbm::Device::new(node).expect("a GBM device on the render node"),
        renderer,
    ))
}

fn fill_bytes() -> [u8; 3] {
    [
        ((FILL >> 16) & 0xff) as u8,
        ((FILL >> 8) & 0xff) as u8,
        (FILL & 0xff) as u8,
    ]
}

struct Swapped {
    bo: gbm::BufferObject<()>,
    fds: Vec<OwnedFd>,
    modifier: u64,
}

impl Swapped {
    fn new(gbm: &gbm::Device<File>, modifier: u64) -> Self {
        let bo = gbm
            .create_buffer_object_with_modifiers2::<()>(
                WIDTH,
                HEIGHT,
                GbmFormat::Xrgb8888,
                [Modifier::from(modifier)].into_iter(),
                BufferObjectFlags::RENDERING,
            )
            .expect("an XRGB8888 buffer object in a layout the GPU can render");
        assert_eq!(u64::from(bo.modifier()), modifier);
        let fds = (0..bo.plane_count() as i32)
            .map(|plane| bo.fd_for_plane(plane).expect("the buffer exports a dmabuf"))
            .collect();
        Self { bo, fds, modifier }
    }

    fn planes(&self) -> Vec<DmabufPlane<'_>> {
        self.fds
            .iter()
            .enumerate()
            .map(|(index, fd)| DmabufPlane {
                offset: self.bo.offset(index as i32),
                stride: self.bo.stride_for_plane(index as i32),
                fd: fd.as_fd(),
            })
            .collect()
    }

    fn spec<'a>(&self, planes: &'a [DmabufPlane<'a>]) -> DmabufSpec<'a> {
        DmabufSpec {
            width: WIDTH,
            height: HEIGHT,
            fourcc: XRGB8888,
            modifier: self.modifier,
            planes,
        }
    }
}

#[test]
fn renders_into_imported_dmabuf() {
    let _gpu_lock = rikka_test_renderer::lock_gpu();
    let Some((gbm, mut renderer)) = render_node("rikka-dmabuf-test") else {
        return;
    };

    let formats = renderer.gpu().dmabuf_render_formats();
    assert!(
        !formats.is_empty(),
        "the GPU reports no importable scanout layouts"
    );
    let xrgb: Vec<u64> = formats
        .iter()
        .filter(|format| format.fourcc == XRGB8888)
        .map(|format| format.modifier)
        .collect();
    assert!(!xrgb.is_empty(), "XRGB8888 is not importable at all");
    let modifier = xrgb
        .iter()
        .copied()
        .find(|modifier| *modifier == DRM_FORMAT_MOD_LINEAR)
        .unwrap_or(xrgb[0]);

    let buffer = Swapped::new(&gbm, modifier);
    let mut target = renderer
        .import_dmabuf(&buffer.spec(&buffer.planes()))
        .expect("the dmabuf imports as a render target");
    assert_eq!((target.width(), target.height()), (WIDTH, HEIGHT));

    let mut output = renderer.create_dmabuf_output(DamageSource::SinceLastFrame);
    let mut scene = Scene::new();
    scene.set_background(Color::hex(FILL));
    scene.insert(
        Node::rect(Rect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32)).fill(Color::hex(FILL)),
    );

    let frame = renderer
        .draw(&mut scene, output.with_target(&mut target))
        .expect("the scene renders into the dmabuf");
    assert!(
        frame.output.rendered(),
        "the first frame into a buffer always has damage"
    );

    drop(target);

    if modifier != DRM_FORMAT_MOD_LINEAR {
        eprintln!("layout {modifier:#018x} is not linear; skipping the pixel check");
        return;
    }
    let centre = buffer
        .bo
        .map(WIDTH / 2, HEIGHT / 2, 1, 1, |mapping| {
            let pixels = mapping.buffer();
            [pixels[0], pixels[1], pixels[2]]
        })
        .expect("a linear buffer object maps for reading");
    let mut expected = fill_bytes();
    expected.reverse();
    for (channel, (got, want)) in centre.iter().zip(expected).enumerate() {
        assert!(
            got.abs_diff(want) <= 1,
            "channel {channel} of the scanout buffer is {got}, expected {want}"
        );
    }
}
