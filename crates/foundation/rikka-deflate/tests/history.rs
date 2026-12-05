use rikka_deflate::{Error, Inflater};
use rikka_test_property::{Source, check};

const WINDOW: usize = 32_768;
const LENGTH_BASE: [usize; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LENGTH_EXTRA: [u32; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DISTANCE_BASE: [usize; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DISTANCE_EXTRA: [u32; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

#[derive(Clone, Copy, Debug)]
enum Token {
    Literal(u8),
    Match { length: usize, distance: usize },
}

#[derive(Default)]
struct FixedBlock {
    bytes: Vec<u8>,
    pending: u64,
    count: u32,
}

impl FixedBlock {
    fn encode(tokens: &[Token]) -> Vec<u8> {
        let mut block = FixedBlock::default();
        block.bits(0b011, 3);
        for &token in tokens {
            match token {
                Token::Literal(byte) => block.symbol(usize::from(byte)),
                Token::Match { length, distance } => {
                    let code = LENGTH_BASE
                        .iter()
                        .rposition(|&base| base <= length)
                        .unwrap();
                    block.symbol(257 + code);
                    block.bits((length - LENGTH_BASE[code]) as u64, LENGTH_EXTRA[code]);
                    let code = DISTANCE_BASE
                        .iter()
                        .rposition(|&base| base <= distance)
                        .unwrap();
                    block.code(code as u32, 5);
                    block.bits(
                        (distance - DISTANCE_BASE[code]) as u64,
                        DISTANCE_EXTRA[code],
                    );
                }
            }
        }
        block.symbol(256);
        block.bits(0, 7);
        block.bytes
    }

    fn symbol(&mut self, symbol: usize) {
        let symbol = symbol as u32;
        match symbol {
            0..=143 => self.code(0x30 + symbol, 8),
            144..=255 => self.code(0x190 + symbol - 144, 9),
            256..=279 => self.code(symbol - 256, 7),
            _ => self.code(0xC0 + symbol - 280, 8),
        }
    }

    fn code(&mut self, code: u32, length: u32) {
        self.bits(u64::from(code.reverse_bits() >> (32 - length)), length);
    }

    fn bits(&mut self, value: u64, count: u32) {
        self.pending |= value << self.count;
        self.count += count;
        while self.count >= 8 {
            self.bytes.push(self.pending as u8);
            self.pending >>= 8;
            self.count -= 8;
        }
    }
}

fn tokens(source: &mut Source, history: usize) -> Vec<Token> {
    let mut produced = history;
    let first = source.int(1..=produced.min(WINDOW));
    let mut tokens = vec![Token::Match {
        length: source.int(3..=258),
        distance: first,
    }];
    produced += 3;
    for _ in 0..source.int(0..=64) {
        let token = match source.below(3) {
            0 => Token::Literal(source.int(..)),
            _ => Token::Match {
                length: source.int(3..=258),
                distance: source.int(1..=produced.min(WINDOW)),
            },
        };
        produced += match token {
            Token::Literal(_) => 1,
            Token::Match { length, .. } => length,
        };
        tokens.push(token);
    }
    tokens
}

fn expand(history: &[u8], tokens: &[Token]) -> Vec<u8> {
    let mut out = history.to_vec();
    for &token in tokens {
        match token {
            Token::Literal(byte) => out.push(byte),
            Token::Match { length, distance } => {
                for _ in 0..length {
                    out.push(out[out.len() - distance]);
                }
            }
        }
    }
    out
}

#[test]
fn continuing_reaches_into_bytes_already_out() {
    check(
        |source| {
            let history = source.bytes(1..=40_000);
            let tokens = tokens(source, history.len());
            (history, tokens)
        },
        |(history, tokens)| {
            let stream = FixedBlock::encode(&tokens);
            let expected = expand(&history, &tokens);

            let mut out = history.clone();
            let consumed = Inflater::new()
                .inflate_continuing(&stream, &mut out, usize::MAX)
                .unwrap();
            assert_eq!(consumed, stream.len());
            assert!(out == expected, "continued output differs");

            let mut out = history.clone();
            assert_eq!(
                Inflater::new().inflate(&stream, &mut out, usize::MAX),
                Err(Error::Malformed)
            );
            assert_eq!(out.len(), history.len());
        },
    );
}
