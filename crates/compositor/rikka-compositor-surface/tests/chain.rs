use crate::common::Server;
use rikka_compositor_surface::SurfaceId;
use rikka_wayland_client::wl_subcompositor::WlSubcompositor;

#[test]
fn deep_synced_chain_applies_with_root() {
    const DEPTH: usize = 10_000;
    let server = Server::start();
    let mut client = server.connect();
    let compositor = client.compositor();
    let subcompositor: WlSubcompositor = client.global(1);
    let root = client.surface(&compositor);
    let mut chain = vec![root.clone()];
    let mut roles = Vec::with_capacity(DEPTH);
    for level in 0..DEPTH {
        let child = client.surface(&compositor);
        let parent = chain.last().expect("the chain has a root");
        roles.push(subcompositor.get_subsurface(&child, parent));
        chain.push(child);
        if level % 500 == 0 {
            client.roundtrip();
        }
    }
    let applied = |server: &Server| -> Vec<SurfaceId> {
        server.call(|state| {
            state
                .committed
                .drain(..)
                .map(|commit| commit.surface)
                .collect()
        })
    };
    for child in chain.iter().skip(1).rev() {
        child.commit();
    }
    client.roundtrip();
    assert!(applied(&server).is_empty());

    root.commit();
    client.roundtrip();
    let order = applied(&server);
    let protocol: Vec<u32> = chain.iter().map(|surface| surface.id()).collect();
    let expected: Vec<SurfaceId> =
        server.call(move |state| protocol.iter().map(|id| state.surface(*id)).collect());
    assert_eq!(order.len(), DEPTH + 1);
    assert_eq!(order, expected);
}
