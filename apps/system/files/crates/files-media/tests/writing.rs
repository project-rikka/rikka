use files_media::{Error, Image, Job, Order, Outcome};

use crate::support::{FakeDisks, disk, finish, partitioned};

const CAPACITY: u64 = 16 << 20;

fn written(image_bytes: &[u8], name: &str, capacity: u64) -> (Outcome, Vec<u8>, Vec<String>) {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let path = folder.path().join(name);
    std::fs::write(&path, image_bytes).expect("the image is written");
    let image = Image::inspect(&path).expect("the image is inspected");
    let disks = FakeDisks::new(folder.path(), capacity);
    let job = Job::start(
        Order::Write {
            image,
            disk: disk(capacity),
            verify: true,
        },
        disks.clone(),
    );
    let outcome = finish(&job);
    let device = std::fs::read(&disks.device).expect("the device is read");
    (outcome, device, disks.calls())
}

#[test]
fn raw_image_lands_byte_for_byte_and_verifies() {
    let image = partitioned((10 << 20) + 300);
    let (outcome, device, calls) = written(&image, "linux.iso", CAPACITY);
    assert_eq!(outcome, Outcome::Finished);
    assert_eq!(&device[..image.len()], &image[..]);
    assert_eq!(calls, ["release", "open ReadWrite", "rescan"]);
}

#[test]
fn compressed_image_lands_decompressed() {
    let image = partitioned(5 << 20);
    let compressed = zstd::encode_all(&image[..], 3).expect("zstd encodes");
    let (outcome, device, _) = written(&compressed, "raspios.img.zst", CAPACITY);
    assert_eq!(outcome, Outcome::Finished);
    assert_eq!(&device[..image.len()], &image[..]);
}

#[test]
fn oversized_image_is_refused_before_the_drive_is_touched() {
    let image = partitioned(2 << 20);
    let (outcome, device, calls) = written(&image, "big.img", 1 << 20);
    assert_eq!(
        outcome,
        Outcome::Failed(Error::TooLarge {
            image: 2 << 20,
            capacity: 1 << 20,
        })
    );
    assert!(calls.is_empty());
    assert!(device.iter().all(|byte| *byte == 0));
}

#[test]
fn oversized_compressed_image_stops_at_the_drive_end() {
    let image = partitioned(6 << 20);
    let compressed = zstd::encode_all(&image[..], 3).expect("zstd encodes");
    let (outcome, _, _) = written(&compressed, "big.img.zst", 4 << 20);
    assert!(matches!(
        outcome,
        Outcome::Failed(Error::TooLarge { capacity, .. }) if capacity == 4 << 20
    ));
}
