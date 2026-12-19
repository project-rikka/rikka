use rikka_compositor_server::{ClientOptions, DisplayHandle};
use rikka_compositor_surface::{
    DmabufFeedback, DmabufTranche, SurfaceHost, SurfaceProtocols, Surfaces, TrancheFlags,
};
use rikka_compositor_types::{Format, Fourcc, Modifier};
use rikka_test_display::Host;
use rikka_wayland::{DeviceNumber, Display};

const RENDER_NODE: DeviceNumber = DeviceNumber {
    major: 226,
    minor: 128,
};

struct Compositor {
    display: DisplayHandle<Compositor>,
    surfaces: Surfaces,
}

impl SurfaceHost for Compositor {
    fn surfaces(&mut self) -> &mut Surfaces {
        &mut self.surfaces
    }
}

impl Host for Compositor {
    fn display_handle(&self) -> &DisplayHandle<Self> {
        &self.display
    }
}

fn compositor_on(main: Option<DeviceNumber>) -> rikka_test_display::Display<Compositor> {
    rikka_test_display::Display::start(move |reactor, _| {
        let display = DisplayHandle::new(reactor);
        display.install(SurfaceProtocols);
        let mut surfaces = Surfaces::new();
        if let Some(main) = main {
            let device = rustix::fs::makedev(main.major, main.minor);
            let tranche = DmabufTranche {
                device,
                flags: TrancheFlags::SAMPLING,
                formats: vec![Format::new(Fourcc::XRGB8888, Modifier::LINEAR)],
            };
            let feedback = DmabufFeedback::new(device, vec![tranche]).expect("valid feedback");
            surfaces.enable_dmabuf(&display, feedback);
        }
        Compositor { display, surfaces }
    })
}

#[test]
fn reads_the_compositors_main_device() {
    for main in [Some(RENDER_NODE), None] {
        let compositor = compositor_on(main);
        let (connection, wl_display) =
            rikka_wayland_client::from_socket(compositor.connect(ClientOptions::new()))
                .expect("a client over the socket");
        let display = Display::from_connection(connection, wl_display).expect("the globals");
        assert_eq!(
            rikka_wayland::main_device(&display).expect("the feedback"),
            main
        );
    }
}
