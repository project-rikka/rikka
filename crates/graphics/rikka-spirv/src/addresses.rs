use std::collections::HashMap;
use std::ops::Range;

use crate::error::{Error, Result};
use crate::instruction::{HEADER_WORDS, instructions};
use crate::spec::{
    OP_CAPABILITY, OP_FUNCTION, OP_TYPE_INT, OP_TYPE_POINTER, STORAGE_PHYSICAL_STORAGE_BUFFER,
};

const OP_LOAD: u32 = 61;
const OP_CONVERT_U_TO_PTR: u32 = 120;
const OP_BITCAST: u32 = 124;

const CAPABILITY_INT64: u32 = 11;
const ADDRESS_BITS: u32 = 64;
const UNSIGNED: u32 = 0;

const BOUND_WORD: usize = 3;
const WORDS_PER_REWRITE: usize = 8;

#[derive(Clone, Copy)]
struct Pointer {
    storage: u32,
    pointee: u32,
}

#[derive(Default)]
struct Survey {
    has_int64: bool,
    address: Option<u32>,
    address_pointer: Option<u32>,
    pointers: HashMap<u32, Pointer>,
    values: HashMap<u32, u32>,
    functions: Option<usize>,
    loads: Vec<Range<usize>>,
}

impl Survey {
    fn of(words: &[u32]) -> Result<Self> {
        let mut survey = Self::default();
        for instruction in instructions(words)? {
            let instruction = instruction?;
            if instruction.opcode == OP_FUNCTION {
                survey.functions.get_or_insert(instruction.start);
            }
            match survey.functions {
                None => survey.declare(instruction.opcode, instruction.operands),
                Some(_) => survey.compute(
                    instruction.opcode,
                    instruction.operands,
                    instruction.start..instruction.end,
                )?,
            }
        }
        Ok(survey)
    }

    fn declare(&mut self, opcode: u32, operands: &[u32]) {
        match (opcode, operands) {
            (OP_CAPABILITY, [CAPABILITY_INT64]) => self.has_int64 = true,
            (OP_TYPE_INT, [id, ADDRESS_BITS, UNSIGNED]) => self.address = Some(*id),
            (OP_TYPE_POINTER, &[id, storage, pointee]) => {
                if storage == STORAGE_PHYSICAL_STORAGE_BUFFER && self.address == Some(pointee) {
                    self.address_pointer = Some(id);
                }
                self.pointers.insert(id, Pointer { storage, pointee });
            }
            _ => {}
        }
    }

    fn compute(&mut self, opcode: u32, operands: &[u32], words: Range<usize>) -> Result<()> {
        let &[value_type, value, ..] = operands else {
            return Ok(());
        };
        if !self.pointers.contains_key(&value_type) {
            return Ok(());
        }
        if opcode == OP_LOAD {
            let source = operands.get(2).ok_or(Error::MissingOperand)?;
            if self.is_address(value_type) && self.points_to_address(*source) {
                self.loads.push(words);
            }
        }
        self.values.insert(value, value_type);
        Ok(())
    }

    fn is_address(&self, pointer: u32) -> bool {
        self.pointers
            .get(&pointer)
            .is_some_and(|pointer| pointer.storage == STORAGE_PHYSICAL_STORAGE_BUFFER)
    }

    fn points_to_address(&self, value: u32) -> bool {
        self.values
            .get(&value)
            .and_then(|pointer| self.pointers.get(pointer))
            .is_some_and(|pointer| {
                pointer.storage == STORAGE_PHYSICAL_STORAGE_BUFFER
                    && self.is_address(pointer.pointee)
            })
    }
}

/// Reads the buffer addresses a shader keeps in buffers as 64-bit integers instead of pointers.
///
/// Intel's shader compiler for Windows crashes the process on valid SPIR-V that loads a pointer
/// through another buffer address (intel/intel-graphics-compiler#445), so every module goes
/// through this before a driver sees it.
///
/// # Errors
///
/// Fails when `words` is not a well-formed module.
pub fn integer_addresses(words: &mut Vec<u32>) -> Result<()> {
    let survey = Survey::of(words)?;
    let Some(functions) = survey.functions.filter(|_| !survey.loads.is_empty()) else {
        return Ok(());
    };

    let mut bound = words[BOUND_WORD];
    let mut fresh = || {
        bound += 1;
        bound - 1
    };
    let mut types = Vec::new();
    let address = survey.address.unwrap_or_else(|| {
        let id = fresh();
        emit(&mut types, OP_TYPE_INT, &[id, ADDRESS_BITS, UNSIGNED]);
        id
    });
    let address_pointer = survey.address_pointer.unwrap_or_else(|| {
        let id = fresh();
        emit(
            &mut types,
            OP_TYPE_POINTER,
            &[id, STORAGE_PHYSICAL_STORAGE_BUFFER, address],
        );
        id
    });

    let mut rewritten = Vec::with_capacity(
        words.len() + types.len() + survey.loads.len() * WORDS_PER_REWRITE + HEADER_WORDS,
    );
    rewritten.extend_from_slice(&words[..HEADER_WORDS]);
    if !survey.has_int64 {
        emit(&mut rewritten, OP_CAPABILITY, &[CAPABILITY_INT64]);
    }
    rewritten.extend_from_slice(&words[HEADER_WORDS..functions]);
    rewritten.append(&mut types);
    let mut copied = functions;
    for load in &survey.loads {
        rewritten.extend_from_slice(&words[copied..load.start]);
        copied = load.end;
        let &[pointer, value, source, ref access @ ..] = &words[load.start + 1..load.end] else {
            return Err(Error::MissingOperand);
        };
        let (place, loaded) = (fresh(), fresh());
        emit(
            &mut rewritten,
            OP_BITCAST,
            &[address_pointer, place, source],
        );
        emit(
            &mut rewritten,
            OP_LOAD,
            &[&[address, loaded, place], access].concat(),
        );
        emit(
            &mut rewritten,
            OP_CONVERT_U_TO_PTR,
            &[pointer, value, loaded],
        );
    }
    rewritten.extend_from_slice(&words[copied..]);
    rewritten[BOUND_WORD] = bound;
    *words = rewritten;
    Ok(())
}

fn emit(words: &mut Vec<u32>, opcode: u32, operands: &[u32]) {
    words.push(((operands.len() as u32 + 1) << 16) | opcode);
    words.extend_from_slice(operands);
}
