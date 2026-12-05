use std::path::PathBuf;

use rikka_activation::XDisplay;

#[test]
fn adopted_displays_keep_their_number_and_leave_the_claim() {
    let claimed = XDisplay::claim().expect("a display should be free");
    let number = claimed.number();
    let socket = PathBuf::from(format!("/tmp/.X11-unix/X{number}"));
    let lock = PathBuf::from(format!("/tmp/.X{number}-lock"));
    assert!(socket.exists() && lock.exists());

    let handed = claimed
        .sockets()
        .iter()
        .map(|socket| socket.try_clone().expect("socket should duplicate"))
        .collect();
    let adopted = XDisplay::adopt(handed).expect("the handed sockets should be adopted");
    assert_eq!(adopted.display(), format!(":{number}"));
    drop(adopted);
    assert!(socket.exists() && lock.exists());

    drop(claimed);
    assert!(!socket.exists() && !lock.exists());
}
