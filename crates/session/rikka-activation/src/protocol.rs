use std::os::fd::RawFd;

pub(crate) const FIRST_FD: RawFd = 3;

pub(crate) const LISTEN_PID: &str = "LISTEN_PID";

pub(crate) const LISTEN_FDS: &str = "LISTEN_FDS";

pub(crate) const LISTEN_FDNAMES: &str = "LISTEN_FDNAMES";

pub(crate) const VARIABLES: [&str; 3] = [LISTEN_PID, LISTEN_FDS, LISTEN_FDNAMES];

pub(crate) const NAME_SEPARATOR: char = ':';
