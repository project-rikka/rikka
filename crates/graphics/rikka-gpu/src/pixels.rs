const TEXEL: usize = 4;
const BLOCK: usize = 16 * TEXEL;

pub(crate) fn premultiply_rgba8(data: &mut [u8]) {
    let (blocks, rest) = data.as_chunks_mut::<BLOCK>();
    for block in blocks {
        let texels = block.as_chunks_mut::<TEXEL>().0;
        let opaque = texels.iter().fold(u8::MAX, |alpha, px| alpha & px[3]) == u8::MAX;
        if !opaque {
            texels.iter_mut().for_each(premultiply);
        }
    }
    rest.as_chunks_mut::<TEXEL>()
        .0
        .iter_mut()
        .for_each(premultiply);
}

#[inline]
fn premultiply(px: &mut [u8; TEXEL]) {
    let a = px[3] as u32;
    px[0] = ((px[0] as u32 * a + 127) / 255) as u8;
    px[1] = ((px[1] as u32 * a + 127) / 255) as u8;
    px[2] = ((px[2] as u32 * a + 127) / 255) as u8;
}
