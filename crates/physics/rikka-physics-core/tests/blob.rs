use bytemuck::{Pod, Zeroable};
use rikka_physics_core::{Blob, BlobWriter, Section};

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
