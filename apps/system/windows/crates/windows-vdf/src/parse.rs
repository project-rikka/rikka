use std::iter::Peekable;
use std::str::{Chars, FromStr};

use crate::error::{Error, ErrorKind, Result};
use crate::value::{Object, Value};

const MAX_DEPTH: usize = 64;

const BYTE_ORDER_MARK: char = '\u{feff}';

#[derive(Debug, Clone, Copy)]
struct Position {
    line: u32,
    column: u32,
}

impl Position {
    fn error(self, kind: ErrorKind) -> Error {
        Error {
            line: self.line,
            column: self.column,
            kind,
        }
    }
}

enum Token {
    Text(String),
    Open,
    Close,
}

struct Lexer<'a> {
    chars: Peekable<Chars<'a>>,
    position: Position,
}

impl<'a> Lexer<'a> {
    fn new(text: &'a str) -> Lexer<'a> {
        Lexer {
            chars: text
                .strip_prefix(BYTE_ORDER_MARK)
                .unwrap_or(text)
                .chars()
                .peekable(),
            position: Position { line: 1, column: 1 },
        }
    }

    fn bump(&mut self) -> Option<char> {
        let next = self.chars.next()?;
        if next == '\n' {
            self.position.line += 1;
            self.position.column = 1;
        } else {
            self.position.column += 1;
        }
        Some(next)
    }

    fn skip_trivia(&mut self) {
        loop {
            match self.chars.peek().copied() {
                Some(next) if next.is_whitespace() => {
                    self.bump();
                }
                Some('/') if self.chars.clone().nth(1) == Some('/') => {
                    while self.chars.peek().is_some_and(|&next| next != '\n') {
                        self.bump();
                    }
                }
                _ => return,
            }
        }
    }

    fn next(&mut self) -> Result<Option<(Token, Position)>> {
        self.skip_trivia();
        let start = self.position;
        let Some(&next) = self.chars.peek() else {
            return Ok(None);
        };
        let token = match next {
            '{' => {
                self.bump();
                Token::Open
            }
            '}' => {
                self.bump();
                Token::Close
            }
            '[' => return Err(start.error(ErrorKind::Conditional)),
            '"' => {
                self.bump();
                Token::Text(self.quoted(start)?)
            }
            _ => Token::Text(self.unquoted()),
        };
        Ok(Some((token, start)))
    }

    fn quoted(&mut self, start: Position) -> Result<String> {
        let mut text = String::new();
        loop {
            match self.bump() {
                None => return Err(start.error(ErrorKind::UnterminatedString)),
                Some('"') => return Ok(text),
                Some('\\') => match self.chars.peek() {
                    Some('n') => {
                        self.bump();
                        text.push('\n');
                    }
                    Some('t') => {
                        self.bump();
                        text.push('\t');
                    }
                    Some(&escaped @ ('\\' | '"')) => {
                        self.bump();
                        text.push(escaped);
                    }
                    _ => text.push('\\'),
                },
                Some(next) => text.push(next),
            }
        }
    }

    fn unquoted(&mut self) -> String {
        let mut text = String::new();
        while let Some(&next) = self.chars.peek() {
            if next.is_whitespace() || matches!(next, '"' | '{' | '}') {
                break;
            }
            self.bump();
            text.push(next);
        }
        text
    }
}

fn object(lexer: &mut Lexer<'_>, open: Option<Position>, depth: usize) -> Result<Object> {
    let mut object = Object::new();
    loop {
        let Some((token, position)) = lexer.next()? else {
            return match open {
                Some(open) => Err(open.error(ErrorKind::UnclosedObject)),
                None => Ok(object),
            };
        };
        let key = match token {
            Token::Text(key) => key,
            Token::Close if open.is_some() => return Ok(object),
            Token::Close => return Err(position.error(ErrorKind::UnmatchedClose)),
            Token::Open => return Err(position.error(ErrorKind::MissingKey)),
        };
        match lexer.next()? {
            Some((Token::Text(text), _)) => object.push(key, Value::Text(text)),
            Some((Token::Open, nested)) => {
                if depth == MAX_DEPTH {
                    return Err(nested.error(ErrorKind::TooDeep(MAX_DEPTH)));
                }
                let child = self::object(lexer, Some(nested), depth + 1)?;
                object.push(key, Value::Object(child));
            }
            Some((Token::Close, _)) | None => {
                return Err(position.error(ErrorKind::MissingValue(key)));
            }
        }
    }
}

impl FromStr for Object {
    type Err = Error;

    fn from_str(text: &str) -> Result<Object> {
        object(&mut Lexer::new(text), None, 0)
    }
}
