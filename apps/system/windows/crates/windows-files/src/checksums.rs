#[derive(Clone, Copy, Debug)]
pub struct Checksums<'a> {
    listing: &'a str,
}

impl<'a> Checksums<'a> {
    pub fn new(listing: &'a str) -> Checksums<'a> {
        Checksums { listing }
    }

    pub fn digest(&self, file: &str) -> Option<&'a str> {
        self.listing.lines().find_map(|line| {
            let mut fields = line.split_whitespace();
            let digest = fields.next()?;
            let name = fields.next()?.trim_start_matches('*');
            (name == file).then_some(digest)
        })
    }
}
