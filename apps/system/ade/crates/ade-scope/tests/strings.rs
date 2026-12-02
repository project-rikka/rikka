use ade_scope::strings::is_valid_name;

#[test]
fn valid_names_are_kebab_case() {
    assert!(is_valid_name("code-review"));
    assert!(is_valid_name("pdf2md"));

    assert!(!is_valid_name(""));
    assert!(!is_valid_name("Code-Review"));
    assert!(!is_valid_name("code--review"));
    assert!(!is_valid_name("-review"));
    assert!(!is_valid_name("review-"));
    assert!(!is_valid_name("code review"));
}
