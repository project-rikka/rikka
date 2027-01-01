use rikka_nt_executive::unwind::{
    Context, Function, Handler, Left, Memory, Own, STACK, Wanted, find_function, leave, leave_leaf,
};

const RBX: usize = 3;
const RBP: usize = 5;
const RSI: usize = 6;
const R12: usize = 12;
const RETURNS_TO: u64 = 0x1234_5678;
const INFO_AT: usize = 0x200;

const FUNCTION: Function = Function {
    begin: 0x100,
    end: 0x180,
    unwinding: INFO_AT as u32,
};

#[repr(align(16))]
struct Image([u8; 0x400]);

fn image(code: &[u8], info: &[u8]) -> Box<Image> {
    let mut image = Box::new(Image([0xcc; 0x400]));
    image.0[0x100..][..code.len()].copy_from_slice(code);
    image.0[INFO_AT..][..info.len()].copy_from_slice(info);
    image
}

fn base(image: &Image) -> u64 {
    image.0.as_ptr() as u64
}

fn context(image: &Image, offset: u64, stack: &[u64]) -> Context {
    let mut context = Context::EMPTY;
    context.rip = base(image) + 0x100 + offset;
    context.registers[STACK] = stack.as_ptr() as u64;
    context
}

fn own() -> Own {
    unsafe { Own::new() }
}

#[derive(Debug, PartialEq)]
struct Unreadable(u64);

struct Only<'a>(&'a [u64]);

impl Memory for Only<'_> {
    type Error = Unreadable;

    fn bytes<const N: usize>(&self, address: u64) -> Result<[u8; N], Unreadable> {
        let bytes: Vec<u8> = self.0.iter().flat_map(|word| word.to_le_bytes()).collect();
        let at = address.checked_sub(self.0.as_ptr() as u64);
        let found = at.and_then(|at| bytes.get(at as usize..)?.first_chunk());
        found.copied().ok_or(Unreadable(address))
    }
}

fn stack_len(context: &Context, stack: &[u64]) -> u64 {
    (context.registers[STACK] - stack.as_ptr() as u64) / 8
}

const PUSHES_AND_ALLOCATES: [u8; 16] = [
    1 | 1 << 3,
    8,
    3,
    0,
    8,
    0x32,
    4,
    0xc0,
    2,
    0x30,
    0,
    0,
    0x40,
    0,
    0,
    0,
];

#[test]
fn a_function_is_left_from_anywhere() {
    let code = [
        0x40, 0x53, 0x41, 0x54, 0x48, 0x83, 0xec, 0x20, 0x90, 0x90, 0x48, 0x83, 0xc4, 0x20, 0x41,
        0x5c, 0x5b, 0xc3,
    ];
    let image = image(&code, &PUSHES_AND_ALLOCATES);
    let handler = Handler {
        address: base(&image) + 0x40,
        data: base(&image) + INFO_AT as u64 + 16,
    };
    let whole = [0, 0, 0, 0, 0xc12, 0xb3, RETURNS_TO, 0];
    let cases: [(u64, &[u64], bool); 8] = [
        (0, &whole[6..], false),
        (2, &whole[5..], false),
        (4, &whole[4..], false),
        (8, &whole, true),
        (10, &whole, false),
        (14, &whole[4..], false),
        (16, &whole[5..], false),
        (17, &whole[6..], false),
    ];
    for (offset, stack, has_handler) in cases {
        let mut context = context(&image, offset, stack);
        context.registers[RBX] = 0xb3;
        context.registers[R12] = 0xc12;
        let wanted = Wanted::ForExceptions;
        let Ok(left) = leave(&own(), base(&image), &FUNCTION, wanted, &mut context);
        assert_eq!(context.rip, RETURNS_TO, "{offset}");
        assert_eq!(
            stack_len(&context, stack),
            stack.len() as u64 - 1,
            "{offset}"
        );
        assert_eq!(context.registers[RBX], 0xb3, "{offset}");
        assert_eq!(context.registers[R12], 0xc12, "{offset}");
        let expected = Left {
            frame: stack.as_ptr() as u64,
            handler: has_handler.then_some(handler),
        };
        assert_eq!(left, expected, "{offset}");
    }
    let mut inside = context(&image, 8, &whole);
    let wanted = Wanted::ForUnwinding;
    let Ok(left) = leave(&own(), base(&image), &FUNCTION, wanted, &mut inside);
    assert_eq!(left.handler, None);
}

#[test]
fn frames_saved_registers_and_vectors_are_restored() {
    let info = [
        1, 12, 7, 0x25, 12, 0x68, 1, 0, 9, 0x64, 4, 0, 6, 0x03, 5, 0x42, 1, 0x50, 0, 0,
    ];
    let image = image(&[0x90; 0x40], &info);
    let stack = [0x11, 0x22, 0xa1, 0xa2, 0x66, 0xb5, RETURNS_TO, 0];
    let mut context = context(&image, 0x20, &stack);
    context.registers[RBP] = stack.as_ptr() as u64 + 32;
    context.registers[STACK] = 0x10;
    let frame = stack.as_ptr() as u64;
    let wanted = Wanted::ForExceptions;
    let Ok(left) = leave(&own(), base(&image), &FUNCTION, wanted, &mut context);
    assert_eq!(left.frame, frame);
    assert_eq!(context.rip, RETURNS_TO);
    assert_eq!(stack_len(&context, &stack), 7);
    assert_eq!(context.registers[RBP], 0xb5);
    assert_eq!(context.registers[RSI], 0x66);
    assert_eq!(context.floating[(0xa0 + 6 * 16) / 8..][..2], [0xa1, 0xa2]);
}

#[test]
fn leaves_and_missing_functions_are_told_apart() {
    let table = [
        Function {
            begin: 0x100,
            end: 0x180,
            unwinding: 0,
        },
        Function {
            begin: 0x200,
            end: 0x210,
            unwinding: 0,
        },
    ];
    let cases = [
        (0xff, None),
        (0x100, Some(0x100)),
        (0x17f, Some(0x100)),
        (0x180, None),
        (0x20f, Some(0x200)),
        (0x210, None),
    ];
    for (address, begin) in cases {
        let found = find_function(&table, address);
        assert_eq!(found.map(|function| function.begin), begin, "{address:#x}");
    }
    let stack = [RETURNS_TO, 0];
    let mut context = Context::EMPTY;
    context.registers[STACK] = stack.as_ptr() as u64;
    let Ok(()) = leave_leaf(&own(), &mut context);
    assert_eq!((context.rip, stack_len(&context, &stack)), (RETURNS_TO, 1));
}

#[test]
fn a_walk_ends_where_memory_cannot_be_read() {
    let stack = [RETURNS_TO];
    let mut context = Context::EMPTY;
    context.registers[STACK] = stack.as_ptr() as u64;
    assert_eq!(leave_leaf(&Only(&stack), &mut context), Ok(()));
    let past = context.registers[STACK];
    assert_eq!(
        leave_leaf(&Only(&stack), &mut context),
        Err(Unreadable(past))
    );
}
