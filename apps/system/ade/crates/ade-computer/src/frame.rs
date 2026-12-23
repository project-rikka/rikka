use rikka_picture::ImportedFrame;

#[derive(Debug)]
pub enum Frame {
    /// The screen in the machine's own GPU buffer.
    Shared(ImportedFrame),
    Pixels {
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    },
}
