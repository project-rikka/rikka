const RANGE: u64 = 1024 * 1024;
const LARGEST_UNSIZED: u64 = 256 * 1024 * 1024;

#[must_use]
#[derive(Debug, Default)]
pub struct Plan {
    pub(crate) lead: Vec<u8>,
    pub(crate) pieces: Vec<Piece>,
    pub(crate) open: bool,
    pub(crate) probes_tail: bool,
    pub(crate) headers: Vec<(&'static str, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Piece {
    pub(crate) url: String,
    pub(crate) from: u64,
    pub(crate) length: Option<u64>,
    pub(crate) ranged: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Layout {
    pub(crate) starts: Vec<u64>,
    pub(crate) total: u64,
}

impl Layout {
    pub(crate) fn piece_at(&self, offset: u64) -> usize {
        self.starts
            .partition_point(|start| *start <= offset)
            .saturating_sub(1)
    }
}

impl Plan {
    pub fn new() -> Plan {
        Plan::default()
    }

    pub fn file(url: impl Into<String>, length: Option<u64>) -> Plan {
        let url = url.into();
        let open = length.is_none();
        let length = length.unwrap_or(LARGEST_UNSIZED);
        let pieces = (0..length.div_ceil(RANGE))
            .map(|index| {
                let from = index * RANGE;
                Piece {
                    url: url.clone(),
                    from,
                    length: Some(RANGE.min(length - from)),
                    ranged: true,
                }
            })
            .collect();
        Plan {
            pieces,
            open,
            probes_tail: true,
            ..Plan::default()
        }
    }

    pub fn piece(mut self, url: impl Into<String>, length: Option<u64>) -> Plan {
        self.pieces.push(Piece {
            url: url.into(),
            from: 0,
            length,
            ranged: false,
        });
        self
    }

    pub fn lead(mut self, bytes: impl Into<Vec<u8>>) -> Plan {
        self.lead = bytes.into();
        self
    }

    pub fn header(mut self, name: &'static str, value: impl Into<String>) -> Plan {
        self.headers.push((name, value.into()));
        self
    }

    pub(crate) fn layout(&self) -> Option<Layout> {
        if self.open || self.pieces.is_empty() {
            return None;
        }
        let mut starts = Vec::with_capacity(self.pieces.len());
        let mut total = self.lead.len() as u64;
        for piece in &self.pieces {
            starts.push(total);
            total += piece.length?;
        }
        Some(Layout { starts, total })
    }
}
