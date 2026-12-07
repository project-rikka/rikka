const BLOCK: usize = 128;
const DESCRIPTORS: [usize; 4] = [54, 72, 90, 108];
const DESCRIPTOR: usize = 18;
const MONITOR_NAME: u8 = 0xFC;
const TEXT: usize = 5;

pub(crate) fn same_monitor(left: &[u8], right: &[u8]) -> bool {
    left.len() >= BLOCK && right.len() >= BLOCK && left[..BLOCK] == right[..BLOCK]
}

pub(crate) fn monitor_name(edid: &[u8]) -> Option<String> {
    DESCRIPTORS.iter().find_map(|&start| {
        let descriptor = edid.get(start..start + DESCRIPTOR)?;
        if descriptor[..3] != [0, 0, 0] || descriptor[3] != MONITOR_NAME {
            return None;
        }
        let text: String = descriptor[TEXT..]
            .iter()
            .take_while(|byte| **byte != b'\n')
            .filter(|byte| byte.is_ascii_graphic() || **byte == b' ')
            .map(|byte| char::from(*byte))
            .collect();
        let text = text.trim();
        (!text.is_empty()).then(|| text.to_owned())
    })
}
