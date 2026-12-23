use rikka_spirv::{
    Error, Instruction, instructions, integer_addresses, invariant_position, literal_string, words,
};

const MAGIC: u32 = 0x0723_0203;
const OP_NAME: u32 = 5;
const OP_DECORATE: u32 = 71;
const BUILT_IN: u32 = 11;
const INVARIANT: u32 = 18;
const POSITION: u32 = 0;
const OP_CAPABILITY: u32 = 17;
const OP_TYPE_INT: u32 = 21;
const OP_TYPE_FLOAT: u32 = 22;
const OP_TYPE_POINTER: u32 = 32;
const OP_FUNCTION: u32 = 54;
const OP_LOAD: u32 = 61;
const OP_ACCESS_CHAIN: u32 = 65;
const OP_CONVERT_U_TO_PTR: u32 = 120;
const OP_BITCAST: u32 = 124;
const INT64: u32 = 11;
const PUSH_CONSTANT: u32 = 9;
const PHYSICAL: u32 = 5349;
const ALIGNED: u32 = 2;
const BOUND: u32 = 100;

fn module(body: &[&[u32]]) -> Vec<u32> {
    bounded(BOUND, body)
}

fn bounded(bound: u32, body: &[&[u32]]) -> Vec<u32> {
    let mut words = vec![MAGIC, 0x0001_0600, 0, bound, 0];
    for instruction in body {
        words.push(((instruction.len() as u32) << 16) | instruction[0]);
        words.extend_from_slice(&instruction[1..]);
    }
    words
}

#[test]
fn instructions_are_walked_with_their_operands_and_ends() {
    let name = u32::from_le_bytes(*b"main");
    let words = module(&[
        &[OP_NAME, 7, name, 0],
        &[OP_DECORATE, 7, BUILT_IN, POSITION],
    ]);
    let mut walked = instructions(&words).expect("a module");
    assert_eq!(walked.version(), 0x0001_0600);
    let named = walked.next().expect("a name").expect("well formed");
    assert_eq!(
        named,
        Instruction {
            opcode: OP_NAME,
            operands: &[7, name, 0],
            start: 5,
            end: 9,
        }
    );
    assert_eq!(literal_string(&named.operands[1..]), ("main".to_owned(), 2));
    assert_eq!(
        walked.next().expect("a decoration").map(|found| found.end),
        Ok(13)
    );
    assert_eq!(walked.next(), None);
}

#[test]
fn malformed_modules_are_refused() {
    assert_eq!(instructions(&[MAGIC, 0, 0]).err(), Some(Error::Header));
    assert_eq!(instructions(&[1, 2, 3, 4, 5]).err(), Some(Error::Header));
    let mut cut = module(&[&[OP_DECORATE, 7, BUILT_IN, POSITION]]);
    cut.pop();
    let mut walked = instructions(&cut).expect("a header");
    assert_eq!(walked.next(), Some(Err(Error::Truncated { at: 5 })));
    assert_eq!(walked.next(), None);
    let mut empty = module(&[]);
    empty.push(0);
    assert_eq!(
        instructions(&empty).expect("a header").next(),
        Some(Err(Error::Truncated { at: 5 }))
    );
    assert_eq!(words(&[1, 2, 3, 4, 5]), Err(Error::Length(5)));
}

#[test]
fn position_is_decorated_invariant_once() {
    let mut words = module(&[
        &[OP_NAME, 7, 0],
        &[OP_DECORATE, 7, BUILT_IN, POSITION],
        &[OP_NAME, 8, 0],
    ]);
    assert!(invariant_position(&mut words));
    let expected = module(&[
        &[OP_NAME, 7, 0],
        &[OP_DECORATE, 7, BUILT_IN, POSITION],
        &[OP_DECORATE, 7, INVARIANT],
        &[OP_NAME, 8, 0],
    ]);
    assert_eq!(words, expected);
    assert!(invariant_position(&mut words));
    assert_eq!(words, expected);
    assert!(!invariant_position(&mut module(&[&[OP_NAME, 7, 0]])));
}

#[test]
fn addresses_kept_in_buffers_load_as_integers() {
    let types: [&[u32]; 4] = [
        &[OP_TYPE_FLOAT, 1, 32],
        &[OP_TYPE_POINTER, 2, PHYSICAL, 1],
        &[OP_TYPE_POINTER, 3, PHYSICAL, 2],
        &[OP_TYPE_POINTER, 4, PUSH_CONSTANT, 3],
    ];
    let entry: [&[u32]; 3] = [
        &[OP_FUNCTION, 5, 6, 0, 7],
        &[OP_ACCESS_CHAIN, 4, 10, 8, 9],
        &[OP_LOAD, 3, 11, 10],
    ];
    let number: &[u32] = &[OP_LOAD, 1, 13, 12, ALIGNED, 4];
    let source = [
        types.as_slice(),
        &entry,
        &[&[OP_LOAD, 2, 12, 11, ALIGNED, 8], number],
    ]
    .concat();
    let rewritten: [&[u32]; 3] = [
        &[OP_BITCAST, 101, 102, 11],
        &[OP_LOAD, 100, 103, 102, ALIGNED, 8],
        &[OP_CONVERT_U_TO_PTR, 2, 12, 103],
    ];
    let expected = bounded(
        104,
        &[
            &[&[OP_CAPABILITY, INT64] as &[u32]],
            types.as_slice(),
            &[
                &[OP_TYPE_INT, 100, 64, 0],
                &[OP_TYPE_POINTER, 101, PHYSICAL, 100],
            ],
            &entry,
            &rewritten,
            &[number],
        ]
        .concat(),
    );

    let mut words = module(&source);
    integer_addresses(&mut words).expect("a module");
    assert_eq!(words, expected);
    integer_addresses(&mut words).expect("a module");
    assert_eq!(words, expected, "a rewritten module stays as it is");

    let declared: [&[u32]; 3] = [
        &[OP_CAPABILITY, INT64],
        &[OP_TYPE_INT, 20, 64, 0],
        &[OP_TYPE_POINTER, 21, PHYSICAL, 20],
    ];
    let mut words = module(&[declared.as_slice(), &source].concat());
    integer_addresses(&mut words).expect("a module");
    let expected = bounded(
        102,
        &[
            declared.as_slice(),
            &types,
            &entry,
            &[
                &[OP_BITCAST, 21, 100, 11],
                &[OP_LOAD, 20, 101, 100, ALIGNED, 8],
                &[OP_CONVERT_U_TO_PTR, 2, 12, 101],
                number,
            ],
        ]
        .concat(),
    );
    assert_eq!(words, expected, "declared types are used again");
}
