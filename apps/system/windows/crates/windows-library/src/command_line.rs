const QUOTE: char = '"';

const BACKSLASH: char = '\\';

pub fn join_command_line(arguments: &[String]) -> String {
    let mut line = String::new();
    for argument in arguments {
        if !line.is_empty() {
            line.push(' ');
        }
        let plain = !argument.is_empty()
            && !argument
                .contains(|character: char| character.is_whitespace() || character == QUOTE);
        if plain {
            line.push_str(argument);
            continue;
        }
        line.push(QUOTE);
        let mut backslashes = 0usize;
        for character in argument.chars() {
            match character {
                BACKSLASH => backslashes += 1,
                QUOTE => {
                    line.extend(std::iter::repeat_n(BACKSLASH, backslashes * 2 + 1));
                    line.push(QUOTE);
                    backslashes = 0;
                }
                character => {
                    line.extend(std::iter::repeat_n(BACKSLASH, backslashes));
                    line.push(character);
                    backslashes = 0;
                }
            }
        }
        line.extend(std::iter::repeat_n(BACKSLASH, backslashes * 2));
        line.push(QUOTE);
    }
    line
}

pub fn split_command_line(line: &str) -> Vec<String> {
    let mut arguments = Vec::new();
    let mut current = String::new();
    let mut started = false;
    let mut quoted = false;
    let mut backslashes = 0usize;
    for character in line.chars() {
        match character {
            BACKSLASH => {
                backslashes += 1;
                started = true;
            }
            QUOTE => {
                current.extend(std::iter::repeat_n(BACKSLASH, backslashes / 2));
                if backslashes % 2 == 1 {
                    current.push(QUOTE);
                } else {
                    quoted = !quoted;
                }
                backslashes = 0;
                started = true;
            }
            character => {
                current.extend(std::iter::repeat_n(BACKSLASH, backslashes));
                backslashes = 0;
                if character.is_whitespace() && !quoted {
                    if started {
                        arguments.push(std::mem::take(&mut current));
                        started = false;
                    }
                } else {
                    current.push(character);
                    started = true;
                }
            }
        }
    }
    current.extend(std::iter::repeat_n(BACKSLASH, backslashes));
    if started {
        arguments.push(current);
    }
    arguments
}
