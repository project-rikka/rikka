use rikka_nt_quirks::{Quirk, quirks, table};

const ENTRY_LEN: usize = 0x22c;

fn list(kind: u16, children: &[Vec<u8>]) -> Vec<u8> {
    let data = children.concat();
    let mut bytes = kind.to_le_bytes().to_vec();
    bytes.extend((data.len() as u32).to_le_bytes());
    bytes.extend(data);
    bytes.resize(bytes.len().next_multiple_of(2), 0);
    bytes
}

fn field(kind: u16, data: &[u8]) -> Vec<u8> {
    [&kind.to_le_bytes(), data].concat()
}

fn string(text: &str) -> Vec<u8> {
    let units = format!("{text}\0");
    let bytes: Vec<_> = units.encode_utf16().flat_map(u16::to_le_bytes).collect();
    list(0x8801, &[bytes])
}

fn listed(quirk: &Quirk, name_at: u32, more: &[Vec<u8>]) -> Vec<u8> {
    let mut fields = vec![
        field(0x6001, &name_at.to_le_bytes()),
        list(0x9010, &[quirk.identifier.to_vec()]),
        field(0x501c, &quirk.fixed_in.to_le_bytes()),
        field(0x4055, &quirk.editions.to_le_bytes()),
        field(0x3002, &quirk.component.to_le_bytes()),
        field(0x3003, &quirk.index.to_le_bytes()),
    ];
    if quirk.is_general {
        fields.push(field(0x100a, &[]));
    }
    fields.extend_from_slice(more);
    list(0x702b, &fields)
}

fn quirk(name: &str, component: u16, index: u16) -> Quirk {
    Quirk {
        name: name.to_owned(),
        component,
        index,
        identifier: [index as u8 + 1; 16],
        editions: 0x3ffff,
        fixed_in: 0x0006_0001_0000_0000,
        command: String::new(),
        is_general: true,
    }
}

fn database(known: &[Quirk], left_out: &Quirk) -> Vec<u8> {
    const TAG_LEN: u32 = 6;
    let mut strings = Vec::<Vec<u8>>::new();
    let mut places = Vec::new();
    for quirk in known.iter().chain([left_out]) {
        places.push(TAG_LEN + strings.concat().len() as u32);
        strings.push(string(&quirk.name));
    }
    let mut entries = vec![list(0x7004, &[vec![1, 2, 3]])];
    for (quirk, at) in known.iter().zip(&places) {
        entries.push(listed(quirk, *at, &[]));
    }
    let mark = field(0x1018, &[]);
    entries.push(listed(left_out, places[known.len()], &[mark]));
    let mut file = b"\x03\0\0\0\0\0\0\0sdbf".to_vec();
    file.extend(list(0x7802, &[vec![0; 8]]));
    file.extend(list(0x7001, &[list(0x7002, &entries)]));
    file.extend(list(0x7801, &strings));
    file
}

fn number(bytes: &[u8], at: usize, len: usize) -> u64 {
    let mut word = [0; 8];
    word[..len].copy_from_slice(&bytes[at..at + len]);
    u64::from_le_bytes(word)
}

fn look_up(table: &[u8], component: usize, index: usize) -> Option<&[u8]> {
    let group = 8 + component * 0x10;
    let is_known =
        component < number(table, 2, 2) as usize && index < number(table, group, 2) as usize;
    let first = number(table, group + 8, 8) as usize;
    let at = first + index * ENTRY_LEN;
    is_known.then(|| &table[at..at + ENTRY_LEN])
}

#[test]
fn a_database_lists_its_quirks() {
    let mut rare = quirk("SHELL.Rare", 2, 0);
    rare.is_general = false;
    let known = [quirk("COMPAT.OlderThanWin7", 0, 0), rare];
    let file = database(&known, &quirk("COMPAT.Withdrawn", 0, 1));
    assert_eq!(quirks(&file), Some(known.to_vec()));
}

#[test]
fn a_damaged_database_is_refused() {
    let known = [quirk("COMPAT.OlderThanWin7", 0, 0)];
    let file = database(&known, &quirk("COMPAT.Withdrawn", 0, 1));
    assert_eq!(quirks(&file[..40]), None);
    assert_eq!(quirks(b"no database at all"), None);
}

#[test]
fn programs_find_quirks_by_component_and_index() {
    let known = vec![
        quirk("SHELL.Second", 2, 1),
        quirk("COMPAT.Only", 0, 0),
        quirk("SHELL.First", 2, 0),
    ];
    let table = table(known.clone());
    assert_eq!(number(&table, 0, 2), 3);
    assert_eq!(number(&table, 4, 4), table.len() as u64);
    for quirk in &known {
        let (component, index) = (quirk.component.into(), quirk.index.into());
        let entry = look_up(&table, component, index).expect("a known quirk");
        let name: Vec<_> = quirk
            .name
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(entry[..name.len()], name);
        assert_eq!(number(entry, 0x104, 8), quirk.fixed_in);
        assert_eq!(number(entry, 0x10c, 8), u64::from(quirk.editions));
        assert_eq!(entry[0x118..0x128], quirk.identifier);
        assert_eq!(number(entry, 0x228, 4), 0);
    }
    assert_eq!(look_up(&table, 1, 0), None);
    assert_eq!(look_up(&table, 2, 2), None);
    assert_eq!(look_up(&table, 3, 0), None);
}
