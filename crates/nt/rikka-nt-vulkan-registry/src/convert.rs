use crate::arena::Arena;
use crate::kind::{Access, Choice, Command, Count, Kind, Target};
use crate::layout::{Placed, Tables, Width};
use crate::tables::CHOICES;

const WIDE: usize = Width::Wide.word();
const MOST_PARAMETERS: usize = 32;

/// What the loader of Windows tells layers, not drivers.
const LOADER_STRUCTURES: [i32; 2] = [47, 48];

/// The handles calls are dispatched by, which are addresses of the driver for
/// it and something else for programs.
pub trait Objects {
    /// The handle of the driver behind one of the program.
    fn of_driver(&self, program: u64) -> u64;

    /// The handle a program has for one of the driver, no longer than its
    /// addresses are.
    fn of_program(&self, driver: u64) -> u64;
}

unsafe fn read<T: Copy>(at: usize) -> T {
    unsafe { (at as *const T).read_unaligned() }
}

unsafe fn write<T: Copy>(at: usize, value: T) {
    unsafe { (at as *mut T).write_unaligned(value) };
}

unsafe fn copy(from: usize, to: usize, len: usize) {
    unsafe { std::ptr::copy_nonoverlapping(from as *const u8, to as *mut u8, len) };
}

unsafe fn read_count(at: usize) -> usize {
    unsafe { read::<u32>(at) as usize }
}

impl Width {
    unsafe fn read(self, at: usize) -> usize {
        match self {
            Self::Narrow => unsafe { read::<u32>(at) as usize },
            Self::Wide => unsafe { read(at) },
        }
    }

    unsafe fn write(self, at: usize, value: u64) {
        match self {
            Self::Narrow => unsafe { write(at, value as u32) },
            Self::Wide => unsafe { write(at, value) },
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Given {
    All,
    At(usize),
}

#[derive(Clone, Copy, Debug)]
struct Answer {
    target: Target,
    program: usize,
    driver: usize,
    room: usize,
    given: Given,
}

#[derive(Clone, Copy)]
struct Around {
    placed: &'static Placed,
    width: Width,
    program: usize,
    driver: usize,
}

impl Around {
    unsafe fn count(self, count: Count) -> (usize, Given) {
        match count {
            Count::Member(member) => {
                let room = self.program + self.placed.of(self.width).offsets[member];
                let given = self.driver + self.placed.wide.offsets[member];
                (unsafe { read_count(room) }, Given::At(given))
            }
            Count::One | Count::Behind(_) | Count::Through(..) => (1, Given::All),
        }
    }
}

struct Conversion<'a, O> {
    width: Width,
    tables: &'static Tables,
    objects: &'a O,
    arena: Arena,
    answers: Vec<Answer>,
}

impl<O: Objects> Conversion<'_, O> {
    fn lens(&self, target: Target) -> (usize, usize) {
        match target {
            Target::Words | Target::Objects | Target::Addresses(_) => (self.width.word(), WIDE),
            Target::Structures(index) => {
                let placed = &self.tables.structures[index];
                (placed.of(self.width).len, placed.wide.len)
            }
        }
    }

    unsafe fn give_all(
        &mut self,
        target: Target,
        from: usize,
        (room, given): (usize, Given),
        access: Access,
    ) -> usize {
        if from == 0 {
            return 0;
        }
        let (program, driver) = self.lens(target);
        let to = self.arena.allocate(room.max(1) * driver);
        for index in 0..room {
            let (from, to) = (from + index * program, to + index * driver);
            unsafe {
                match target {
                    Target::Words => write(to, self.width.read(from)),
                    Target::Objects if access == Access::Write => {}
                    Target::Objects => write(to, self.object(from)),
                    Target::Structures(index) => self.give(index, from, to, access),
                    Target::Addresses(index) => {
                        let target = Target::Structures(index);
                        let one = (1, Given::All);
                        let from = self.width.read(from);
                        write(to, self.give_all(target, from, one, access));
                    }
                }
            }
        }
        if access == Access::Write {
            self.answers.push(Answer {
                target,
                program: from,
                driver: to,
                room,
                given,
            });
        }
        to
    }

    unsafe fn object(&self, at: usize) -> u64 {
        let handle = unsafe { self.width.read(at) };
        self.objects.of_driver(handle as u64)
    }

    unsafe fn give_chain(&mut self, from: usize, access: Access) -> usize {
        let mut from = from;
        while from != 0 {
            let sort = unsafe { read(from) };
            if let Some(index) = self.tables.of_sort(sort) {
                let target = Target::Structures(index);
                return unsafe { self.give_all(target, from, (1, Given::All), access) };
            }
            if !LOADER_STRUCTURES.contains(&sort) {
                tracing::warn!(sort, "unknown structure in a chain of Vulkan");
            }
            from = unsafe { self.width.read(from + self.width.word()) };
        }
        0
    }

    unsafe fn give(&mut self, index: usize, program: usize, driver: usize, access: Access) {
        let placed = &self.tables.structures[index];
        let around = Around {
            placed,
            width: self.width,
            program,
            driver,
        };
        for (member, kind) in placed.structure.members.iter().enumerate() {
            let from = program + placed.of(self.width).offsets[member];
            let to = driver + placed.wide.offsets[member];
            unsafe { self.give_member(*kind, around, from, to, access) };
        }
    }

    unsafe fn give_member(
        &mut self,
        kind: Kind,
        around: Around,
        from: usize,
        to: usize,
        access: Access,
    ) {
        unsafe {
            match kind {
                Kind::Plain(len, _) => copy(from, to, len as usize),
                Kind::Word => write(to, self.width.read(from)),
                Kind::Objects(_) if access == Access::Write => {}
                Kind::Objects(count) => {
                    for index in 0..count as usize {
                        let object = self.object(from + index * self.width.word());
                        write(to + index * WIDE, object);
                    }
                }
                Kind::Inline(index) => self.give(index, from, to, access),
                Kind::Choice(index, selector) => {
                    let selector = around.placed.of(self.width).offsets[selector];
                    match chosen(index, read(around.program + selector)) {
                        Some(kind) => self.give_member(kind, around, from, to, access),
                        None => copy(from, to, self.shared_len(index)),
                    }
                }
                Kind::Next => write(to, self.give_chain(self.width.read(from), access)),
                Kind::Ignored => {}
                Kind::To(target, count, access) => {
                    let count = around.count(count);
                    let from = self.width.read(from);
                    write(to, self.give_all(target, from, count, access));
                }
            }
        }
    }

    fn shared_len(&self, index: usize) -> usize {
        let [narrow, wide] = self.tables.choices[index];
        match self.width {
            Width::Narrow => narrow.min(wide),
            Width::Wide => wide,
        }
    }

    unsafe fn answer(&self, answer: Answer) {
        let count = match answer.given {
            Given::All => answer.room,
            Given::At(at) => unsafe { read_count(at) },
        };
        let (program, driver) = self.lens(answer.target);
        for index in 0..count.min(answer.room) {
            let from = answer.driver + index * driver;
            let to = answer.program + index * program;
            unsafe {
                match answer.target {
                    Target::Words => self.width.write(to, read(from)),
                    Target::Objects => self.width.write(to, self.objects.of_program(read(from))),
                    Target::Structures(index) => self.take(index, from, to),
                    Target::Addresses(_) => {}
                }
            }
        }
    }

    unsafe fn take(&self, index: usize, driver: usize, program: usize) {
        let placed = &self.tables.structures[index];
        for (member, kind) in placed.structure.members.iter().enumerate() {
            let from = driver + placed.wide.offsets[member];
            let to = program + placed.of(self.width).offsets[member];
            let kind = match *kind {
                Kind::Choice(index, selector) => {
                    let selected = unsafe { read(driver + placed.wide.offsets[selector]) };
                    let unknown = Kind::Plain(self.shared_len(index) as u32, 1);
                    chosen(index, selected).unwrap_or(unknown)
                }
                kind => kind,
            };
            unsafe { self.take_member(kind, from, to) };
        }
    }

    unsafe fn take_member(&self, kind: Kind, from: usize, to: usize) {
        unsafe {
            match kind {
                Kind::Plain(len, _) => copy(from, to, len as usize),
                Kind::Word => self.width.write(to, read(from)),
                Kind::Objects(count) => {
                    for index in 0..count as usize {
                        let object = self.objects.of_program(read(from + index * WIDE));
                        self.width.write(to + index * self.width.word(), object);
                    }
                }
                Kind::Inline(index) => self.take(index, from, to),
                Kind::Choice(..) | Kind::Next | Kind::Ignored | Kind::To(..) => {}
            }
        }
    }

    unsafe fn count(&self, count: Count, command: &Command, arguments: &[u64]) -> (usize, Given) {
        match count {
            Count::One => (1, Given::All),
            Count::Member(index) => (arguments[index] as usize, Given::All),
            Count::Behind(index) => match arguments[index] as usize {
                0 => (0, Given::All),
                at => (unsafe { read_count(at) }, Given::At(at)),
            },
            Count::Through(index, member) => {
                let Kind::To(Target::Structures(structure), ..) = command.parameters[index] else {
                    return (0, Given::All);
                };
                let placed = &self.tables.structures[structure];
                let at = arguments[index] as usize + placed.of(self.width).offsets[member];
                (unsafe { read_count(at) }, Given::At(at))
            }
        }
    }
}

fn chosen(index: usize, selected: i32) -> Option<Kind> {
    let Choice { name, kinds } = &CHOICES[index];
    let found = kinds.iter().find(|(values, _)| values.contains(&selected));
    if found.is_none() {
        tracing::debug!(name, selected, "union of Vulkan is something unknown");
    }
    found.map(|(_, kind)| *kind)
}

/// Where a command has handles calls are dispatched by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handles {
    /// Nowhere.
    None,
    /// Its first parameter is one, and there are no others.
    First,
    /// Behind the addresses it takes, or in several parameters.
    Within,
}

fn has_objects(kind: &Kind) -> bool {
    let of_structure = |index: usize| {
        let members = Tables::get().structures[index].structure.members;
        members.iter().any(has_objects)
    };
    match *kind {
        Kind::Objects(_) | Kind::To(Target::Objects, ..) => true,
        Kind::Inline(index) | Kind::To(Target::Structures(index) | Target::Addresses(index), ..) => {
            of_structure(index)
        }
        Kind::Choice(index, _) => {
            let kinds = CHOICES[index].kinds;
            kinds.iter().any(|(_, kind)| has_objects(kind))
        }
        Kind::Plain(..) | Kind::Word | Kind::Next | Kind::Ignored | Kind::To(..) => false,
    }
}

impl Command {
    /// Where it has handles calls are dispatched by.
    #[must_use]
    pub fn handles(&self) -> Handles {
        match self.parameters {
            [Kind::Objects(_), rest @ ..] if !rest.iter().any(has_objects) => Handles::First,
            all if all.iter().any(has_objects) => Handles::Within,
            _ => Handles::None,
        }
    }

    /// Calls `function`, which takes what the driver does, for a program of a
    /// width with its arguments.
    ///
    /// # Safety
    ///
    /// The arguments have to be right for the command, and `function` has to be
    /// that command.
    pub unsafe fn call(
        &self,
        width: Width,
        arguments: &[u64],
        objects: &impl Objects,
        function: impl FnOnce(&[u64]) -> u64,
    ) -> u64 {
        let mut conversion = Conversion {
            width,
            tables: Tables::get(),
            objects,
            arena: Arena::take(),
            answers: Vec::new(),
        };
        let mut given = [0; MOST_PARAMETERS];
        for (index, kind) in self.parameters.iter().enumerate() {
            let argument = arguments[index];
            given[index] = match *kind {
                Kind::Ignored => 0,
                Kind::Objects(_) => objects.of_driver(argument),
                Kind::To(target, count, access) => unsafe {
                    let count = conversion.count(count, self, arguments);
                    conversion.give_all(target, argument as usize, count, access) as u64
                },
                Kind::Plain(..) | Kind::Word | Kind::Next | Kind::Inline(_) | Kind::Choice(..) => {
                    argument
                }
            };
        }
        let answer = function(&given[..self.parameters.len()]);
        for index in (0..conversion.answers.len()).rev() {
            unsafe { conversion.answer(conversion.answers[index]) };
        }
        conversion.arena.put_back();
        answer
    }
}
