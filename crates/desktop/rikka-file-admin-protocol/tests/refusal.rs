use std::io;
use std::path::PathBuf;

use rikka_file_admin_protocol::Refusal;
use rikka_file_operations::{Action, Error, Kind};
use zbus::DBusError as _;

#[test]
fn errors_cross_the_wire_unchanged() {
    let at = PathBuf::from("/etc/nixos/configuration.nix");
    let errors = [
        Error::NotFound { at: at.clone() },
        Error::Denied { at: at.clone() },
        Error::Exists { at: at.clone() },
        Error::WrongKind {
            at: at.clone(),
            expected: Kind::Folder,
        },
        Error::WrongKind {
            at: at.clone(),
            expected: Kind::File,
        },
        Error::NotEmpty { at: at.clone() },
        Error::NoSpace { at: at.clone() },
        Error::BadName {
            name: "a/b".to_owned(),
        },
        Error::Unsupported {
            at: at.clone(),
            action: Action::Trash,
        },
        Error::Other {
            at: at.clone(),
            message: "Read-only file system".to_owned(),
        },
    ];
    for error in errors {
        let expected = format!("{error:?}");
        let refusal = Refusal::of(error);
        assert!(
            refusal.name().as_str().starts_with("os.rikka.FileAdmin1."),
            "{refusal:?}"
        );
        assert_eq!(format!("{:?}", refusal.located(at.clone())), expected);
    }
}

#[test]
fn refusals_keep_their_io_kind() {
    let cases = [
        (
            Refusal::Denied(String::new()),
            io::ErrorKind::PermissionDenied,
        ),
        (
            Refusal::Unauthorized(String::new()),
            io::ErrorKind::PermissionDenied,
        ),
        (Refusal::NotFound(String::new()), io::ErrorKind::NotFound),
        (Refusal::NotFile(String::new()), io::ErrorKind::IsADirectory),
    ];
    for (refusal, kind) in cases {
        assert_eq!(io::Error::from(refusal).kind(), kind);
    }
}
