use rand::RngCore;

pub fn uuid() -> String {
    rikka_types::uuid::v4(bytes())
}

pub fn bytes<const N: usize>() -> [u8; N] {
    let mut data = [0_u8; N];
    rand::rng().fill_bytes(&mut data);
    data
}
