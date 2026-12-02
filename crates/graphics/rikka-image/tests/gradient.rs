use rikka_image::Image;

pub(crate) fn gradient(width: u32, height: u32) -> Image {
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            pixels.extend_from_slice(&[
                (x * 255 / width.max(1)) as u8,
                (y * 255 / height.max(1)) as u8,
                ((x + y) * 127 / (width + height).max(1)) as u8,
                (128 + (x % 128)) as u8,
            ]);
        }
    }
    Image::from_rgba8(width, height, pixels).expect("buffer matches dimensions")
}
