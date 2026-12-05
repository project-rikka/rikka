use windows_library::{join_command_line, split_command_line};

#[test]
fn joined_arguments_split_back_unchanged() {
    for arguments in [
        vec![],
        vec!["-windowed".to_owned()],
        vec!["-title=A B".to_owned(), String::new(), "plain".to_owned()],
        vec![r#"say "hi""#.to_owned(), r"C:\Program Files\".to_owned()],
        vec![r"back\\slash".to_owned(), r#"\"quoted\""#.to_owned()],
    ] {
        let line = join_command_line(&arguments);
        assert_eq!(split_command_line(&line), arguments, "{line}");
    }
}

#[test]
fn plain_arguments_join_with_spaces() {
    assert_eq!(
        join_command_line(&["-x".to_owned(), "-y".to_owned()]),
        "-x -y"
    );
}
