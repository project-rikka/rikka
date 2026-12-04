use rikka_parallel::Threads;
use rikka_psd_render::Renderer;

use crate::seeded::{Seeded, identical};

const WIDTH: u32 = 700;

const HEIGHT: u32 = 500;

const DOCUMENTS: u64 = 12;

const THREAD_COUNTS: [usize; 3] = [2, 5, 12];

#[test]
fn every_thread_count_renders_the_same_bits() {
    for seed in 0..DOCUMENTS {
        let document = Seeded::new(seed, WIDTH, HEIGHT).document();
        let alone = Renderer::new(&document).threads(Threads::ONE);
        let serial = alone.render().expect("a render");
        let serial_rgba = alone.to_rgba(&serial);
        for count in THREAD_COUNTS {
            let renderer = Renderer::new(&document).threads(Threads::new(count));
            let banded = renderer.render().expect("a render");
            assert!(
                identical(&serial, &banded),
                "seed {seed}: {count} threads differ from one"
            );
            let banded_rgba = renderer.to_rgba(&banded);
            assert!(
                serial_rgba
                    .pixels
                    .iter()
                    .flatten()
                    .map(|value| value.to_bits())
                    .eq(banded_rgba
                        .pixels
                        .iter()
                        .flatten()
                        .map(|value| value.to_bits())),
                "seed {seed}: {count} threads convert differently from one"
            );
        }
    }
}
