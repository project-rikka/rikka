use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use rikka_nt_abi::layout::parameters;
use rikka_nt_abi::{Handle, NtStatus, UnicodeString};
use rikka_nt_shared::Descriptor;

use crate::cpu::User;
use crate::devices::console::Terminal;
use crate::environment::Variables;
use crate::files::File;
use crate::memory::{AddressSpace, Placement, Protect};
use crate::objects::{HandleTable, Object};
use crate::preferences::{Preferences, preferences_of};
use crate::session::{Request, Session};
use crate::text::{from_utf16_bytes_lossy, to_utf16_bytes};

const FILE_GENERIC_READ: u32 = 0x0012_0089;
const FILE_GENERIC_WRITE: u32 = 0x0012_0116;
const DETACHED: Handle = Handle(u64::MAX);
const NEW_CONSOLE: Handle = Handle(0);
const HIDDEN_CONSOLE: Handle = Handle(u64::MAX - 2);
const CURRENT_DIRECTORY_CAPACITY: usize = 0x208;
const CURRENT_DIRECTORY_HANDLE: usize = 0x48;
const ENVIRONMENT_LIMIT: u64 = 0x100_0000;

const TEXTS: [usize; 8] = [
    parameters::CURRENT_DIRECTORY,
    parameters::DLL_PATH,
    parameters::IMAGE_PATH,
    parameters::COMMAND_LINE,
    parameters::WINDOW_TITLE,
    parameters::DESKTOP,
    parameters::SHELL,
    parameters::RUNTIME_DATA,
];

const STREAMS: [usize; 3] = [
    parameters::STANDARD_INPUT,
    parameters::STANDARD_OUTPUT,
    parameters::STANDARD_ERROR,
];
const USES_STREAMS: u32 = 0x100;

#[derive(Debug)]
pub(crate) struct Parameters {
    fields: Box<[u8; parameters::LEN]>,
    texts: [Vec<u8>; TEXTS.len()],
    environment: Vec<u16>,
}

impl Parameters {
    pub(crate) fn environment(&self) -> String {
        String::from_utf16_lossy(&self.environment)
    }

    pub(crate) fn choose_variables(&mut self, chosen: &Preferences) {
        let mut variables = Variables::parse(&self.environment());
        variables.choose(chosen);
        self.environment = variables.block();
    }

    pub(crate) fn fresh(
        session: &Session,
        request: Request,
        is_system: bool,
        has_console: bool,
    ) -> io::Result<(Self, HandleTable, Option<Terminal>)> {
        let image_path = session.dos_path(&request.program);
        let mut directory = session.dos_path(&request.directory);
        if !directory.ends_with('\\') {
            directory.push('\\');
        }
        let mut command_line = quoted(&image_path);
        for argument in &request.arguments {
            command_line.push(' ');
            command_line.push_str(&quoted(&argument.to_string_lossy()));
        }
        let chosen = (!is_system).then(|| preferences_of(&image_path));
        let environment = Variables::of_session(session, chosen.as_ref()).block();
        let texts = [
            directory.as_str(),
            "",
            image_path.as_str(),
            command_line.as_str(),
            image_path.as_str(),
            "WinSta0\\Default",
            "",
            "",
        ];
        let mut made = Self {
            fields: Box::new([0; parameters::LEN]),
            texts: texts.map(to_utf16_bytes),
            environment,
        };
        let handles = HandleTable::default();
        const ACCESS: [u32; 3] = [FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_GENERIC_WRITE];
        let mut terminal = None;
        let mut streams = [Handle(0); 3];
        let shows_console = has_console && request.has_window;
        for ((stream, access), handle) in request.streams.into_iter().zip(ACCESS).zip(&mut streams)
        {
            if shows_console {
                continue;
            }
            if has_console && request.resizes.is_some() && rustix::termios::isatty(&stream) {
                terminal = Some(stream);
                continue;
            }
            let file = File::new(Descriptor::new(stream), PathBuf::new(), access, 0);
            *handle = handles.insert(Arc::new(Object::File(file)), access, true);
        }
        made.set_streams(streams);
        let terminal = terminal
            .zip(request.resizes)
            .map(|(screen, resizes)| Terminal::new(screen, resizes));
        let console = match &terminal {
            _ if !has_console => DETACHED,
            _ if shows_console => NEW_CONSOLE,
            Some(_) => NEW_CONSOLE,
            None => HIDDEN_CONSOLE,
        };
        made.put(parameters::CONSOLE_HANDLE, &console.0.to_le_bytes());
        made.put(parameters::LOADER_THREADS, &1u32.to_le_bytes());
        Ok((made, handles, terminal))
    }

    pub(crate) fn read(at: User<u8>) -> Result<Self, NtStatus> {
        let mut fields = Box::new([0; parameters::LEN]);
        crate::cpu::copy_in(at.address(), &mut fields[..])?;
        let mut texts: [Vec<u8>; TEXTS.len()] = std::array::from_fn(|_| Vec::new());
        for (text, offset) in texts.iter_mut().zip(TEXTS) {
            let string = at.byte_offset(offset).cast::<UnicodeString>().read()?;
            *text = User::new(string.buffer).read_all(string.length.into())?;
        }
        let word = |offset: usize| at.byte_offset(offset).cast::<u64>().read();
        let len = word(parameters::ENVIRONMENT_SIZE)?.min(ENVIRONMENT_LIMIT);
        let from = User::<u16>::new(word(parameters::ENVIRONMENT)?);
        let environment = match from.given() {
            Some(from) => from.read_all(len as usize / 2)?,
            None => vec![0; 2],
        };
        let mut made = Self {
            fields,
            texts,
            environment,
        };
        made.put(CURRENT_DIRECTORY_HANDLE, &[0; 8]);
        made.put(parameters::LOADER_THREADS, &1u32.to_le_bytes());
        Ok(made)
    }

    fn put(&mut self, offset: usize, bytes: &[u8]) {
        self.fields[offset..offset + bytes.len()].copy_from_slice(bytes);
    }

    fn text(&self, field: usize) -> String {
        let at = TEXTS.iter().position(|offset| *offset == field);
        at.map_or_else(String::new, |at| from_utf16_bytes_lossy(&self.texts[at]))
    }

    pub(crate) fn set_text(&mut self, field: usize, text: &str) {
        if let Some(at) = TEXTS.iter().position(|offset| *offset == field) {
            self.texts[at] = to_utf16_bytes(text);
        }
    }

    pub(crate) fn command_line(&self) -> String {
        self.text(parameters::COMMAND_LINE)
    }

    pub(crate) fn image_path(&self) -> String {
        self.text(parameters::IMAGE_PATH)
    }

    fn handle(&self, field: usize) -> Handle {
        let bytes = &self.fields[field..field + 8];
        Handle(u64::from_le_bytes(bytes.try_into().unwrap_or_default()))
    }

    pub(crate) fn console(&self) -> Option<Handle> {
        let handle = self.handle(parameters::CONSOLE_HANDLE);
        (handle.0 as i32 > 0).then_some(handle)
    }

    pub(crate) fn streams(&self) -> [Handle; 3] {
        STREAMS.map(|field| self.handle(field))
    }

    pub(crate) fn set_streams(&mut self, handles: [Handle; 3]) {
        for (field, handle) in STREAMS.into_iter().zip(handles) {
            self.put(field, &handle.0.to_le_bytes());
        }
        let flags = u32::from_le_bytes(
            self.fields[parameters::WINDOW_FLAGS..parameters::WINDOW_FLAGS + 4]
                .try_into()
                .unwrap_or_default(),
        );
        self.put(
            parameters::WINDOW_FLAGS,
            &(flags | USES_STREAMS).to_le_bytes(),
        );
    }

    pub(crate) fn write(&self, memory: &AddressSpace) -> Result<u64, NtStatus> {
        let capacity = |index: usize| {
            let needed = self.texts[index].len().next_multiple_of(2) + 2;
            if TEXTS[index] == parameters::CURRENT_DIRECTORY {
                needed.max(CURRENT_DIRECTORY_CAPACITY)
            } else {
                needed
            }
        };
        let text_len = (0..TEXTS.len()).map(capacity).sum::<usize>();
        let len = parameters::LEN + text_len;
        let environment_offset = len.next_multiple_of(16);
        let total = environment_offset + self.environment.len() * 2;
        let base = memory
            .allocate(total, Placement::ANYWHERE, Protect::READ_WRITE)?
            .start as u64;
        let at = |offset: usize| base + offset as u64;
        crate::cpu::copy_out(base, &self.fields[..])?;
        User::new(at(parameters::MAXIMUM_LENGTH)).write(len as u32)?;
        User::new(at(parameters::LENGTH)).write(len as u32)?;
        let flags = User::<u32>::new(at(parameters::FLAGS));
        flags.write(flags.read()? | parameters::NORMALIZED)?;
        let mut text_at = at(parameters::LEN);
        for (index, text) in self.texts.iter().enumerate() {
            User::new(text_at).write_all(text)?;
            User::new(at(TEXTS[index])).write(UnicodeString {
                length: text.len() as u16,
                maximum_length: u16::try_from(capacity(index)).unwrap_or(u16::MAX - 1),
                padding: 0,
                buffer: text_at,
            })?;
            text_at += capacity(index) as u64;
        }
        User::new(at(environment_offset)).write_all(&self.environment)?;
        User::new(at(parameters::ENVIRONMENT)).write(at(environment_offset))?;
        User::new(at(parameters::ENVIRONMENT_SIZE)).write(self.environment.len() as u64 * 2)?;
        Ok(base)
    }
}

fn quoted(argument: &str) -> String {
    if !argument.is_empty() && !argument.contains([' ', '\t', '"']) {
        return argument.to_owned();
    }
    let mut quoted = String::from('"');
    let mut backslashes = 0;
    for letter in argument.chars() {
        match letter {
            '\\' => backslashes += 1,
            '"' => {
                quoted.extend(std::iter::repeat_n('\\', backslashes + 1));
                backslashes = 0;
            }
            _ => backslashes = 0,
        }
        quoted.push(letter);
    }
    quoted.extend(std::iter::repeat_n('\\', backslashes));
    quoted.push('"');
    quoted
}
