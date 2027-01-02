const BINS: usize = 0x1000;

pub(crate) struct Builder {
    bytes: Vec<u8>,
}

pub(crate) struct NewValue<'a> {
    pub(crate) name: &'a str,
    pub(crate) kind: u32,
    pub(crate) data: &'a [u8],
}

impl Builder {
    pub(crate) fn new() -> Self {
        let mut bytes = vec![0; BINS + 0x20];
        bytes[..4].copy_from_slice(b"regf");
        Self { bytes }
    }

    pub(crate) fn cell(&mut self, contents: &[u8]) -> u32 {
        let offset = self.bytes.len() - BINS;
        let len = (contents.len() + 4).next_multiple_of(8);
        self.bytes.extend((-(len as i32)).to_le_bytes());
        self.bytes.extend(contents);
        self.bytes.resize(BINS + offset + len, 0);
        offset as u32
    }

    pub(crate) fn secure(&mut self, key: u32, descriptor: &[u8]) {
        const CELL_HEADER_LEN: usize = 4;
        const SECURITY_AT: usize = 0x2c;
        let mut cell = b"sk\0\0".to_vec();
        cell.extend([0; 12]);
        cell.extend((descriptor.len() as u32).to_le_bytes());
        cell.extend(descriptor);
        let security = self.cell(&cell);
        let at = BINS + key as usize + CELL_HEADER_LEN + SECURITY_AT;
        self.bytes[at..at + 4].copy_from_slice(&security.to_le_bytes());
    }

    pub(crate) fn list(&mut self, signature: &[u8; 2], entries: &[u32]) -> u32 {
        let mut cell = signature.to_vec();
        cell.extend((entries.len() as u16).to_le_bytes());
        for entry in entries {
            cell.extend(entry.to_le_bytes());
        }
        self.cell(&cell)
    }

    fn value(&mut self, value: &NewValue<'_>) -> u32 {
        let (size, data) = if value.data.len() <= 4 {
            let mut inline = [0; 4];
            inline[..value.data.len()].copy_from_slice(value.data);
            (
                value.data.len() as u32 | 0x8000_0000,
                u32::from_le_bytes(inline),
            )
        } else if value.data.len() > 16_344 {
            let segments: Vec<u32> = value
                .data
                .chunks(16_344)
                .map(|segment| self.cell(segment))
                .collect();
            let bytes: Vec<u8> = segments.iter().flat_map(|at| at.to_le_bytes()).collect();
            let list = self.cell(&bytes);
            let mut big = b"db".to_vec();
            big.extend((segments.len() as u16).to_le_bytes());
            big.extend(list.to_le_bytes());
            (value.data.len() as u32, self.cell(&big))
        } else {
            (value.data.len() as u32, self.cell(value.data))
        };
        let mut cell = b"vk".to_vec();
        cell.extend((value.name.len() as u16).to_le_bytes());
        for field in [size, data, value.kind] {
            cell.extend(field.to_le_bytes());
        }
        cell.extend(1u32.to_le_bytes());
        cell.extend(value.name.as_bytes());
        self.cell(&cell)
    }

    pub(crate) fn key(
        &mut self,
        name: &str,
        subkeys: Option<(u32, u32)>,
        values: &[NewValue<'_>],
    ) -> u32 {
        let offsets: Vec<u8> = values
            .iter()
            .map(|value| self.value(value))
            .flat_map(u32::to_le_bytes)
            .collect();
        let value_list = if values.is_empty() {
            u32::MAX
        } else {
            self.cell(&offsets)
        };
        let units: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let mut cell = vec![0; 0x4c];
        cell[..2].copy_from_slice(b"nk");
        let (count, list) = subkeys.unwrap_or((0, u32::MAX));
        for (at, field) in [
            (0x14, count),
            (0x1c, list),
            (0x24, values.len() as u32),
            (0x28, value_list),
        ] {
            cell[at..at + 4].copy_from_slice(&field.to_le_bytes());
        }
        cell[0x48..0x4a].copy_from_slice(&(units.len() as u16).to_le_bytes());
        cell.extend(units);
        self.cell(&cell)
    }

    pub(crate) fn finish(mut self, root: u32) -> Vec<u8> {
        self.bytes[0x24..0x28].copy_from_slice(&root.to_le_bytes());
        self.bytes
    }
}
