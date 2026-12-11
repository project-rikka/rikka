use bytemuck::{Pod, Zeroable};
use rikka_physics_core::{Blob, BlobCache, BlobWriter, Section};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Header {
    points: Section<[f32; 3]>,
    indices: Section<u32>,
}

#[test]
fn blob_round_trips_and_rejects_corruption() {
    let mut writer = BlobWriter::<Header>::new();
    let points = writer.push(&[[0.0, 1.0, 2.0], [3.0, 4.0, 5.0]]);
    let indices = writer.push(&[0u32, 1, 1]);
    let blob = writer.finish(Header { points, indices });

    let copy = Blob::<Header>::from_bytes(blob.bytes()).unwrap();
    assert_eq!(copy, blob);
    assert_eq!(copy.section(copy.header().points)[1], [3.0, 4.0, 5.0]);
    assert_eq!(copy.section(copy.header().indices), &[0, 1, 1]);

    let mut header = *blob.header();
    header.indices.len = 1000;
    assert!(blob.try_section(header.indices).is_err());
    assert!(Blob::<Header>::from_bytes(&[0; 4]).is_err());
}

fn blob(seed: u32) -> Blob<Header> {
    let mut writer = BlobWriter::<Header>::new();
    let points = writer.push(&[[seed as f32, 0.0, 0.0]]);
    let indices = writer.push(&[seed]);
    writer.finish(Header { points, indices })
}

#[test]
fn interning_keeps_live_blobs_while_dropped_ones_come_and_go() {
    let cache = BlobCache::new();
    let kept: Vec<_> = (0..8).map(|seed| cache.intern(blob(seed))).collect();
    for seed in 100..5000 {
        drop(cache.intern(blob(seed)));
    }
    assert_eq!(cache.len(), kept.len());
    for (seed, kept) in (0..8).zip(&kept) {
        assert!(cache.intern(blob(seed)).shares_storage(kept));
    }
}
