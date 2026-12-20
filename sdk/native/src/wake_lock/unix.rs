use std::os::fd::OwnedFd;

use zbus::Connection;

use super::Wake;

const SCREEN_SAVER: &str = "org.freedesktop.ScreenSaver";
const SCREEN_SAVER_PATH: &str = "/org/freedesktop/ScreenSaver";
const LOGIN: &str = "org.freedesktop.login1";
const LOGIN_PATH: &str = "/org/freedesktop/login1";
const LOGIN_MANAGER: &str = "org.freedesktop.login1.Manager";
const SLEEP: &str = "sleep";
const BLOCK: &str = "block";

#[derive(Debug)]
pub(super) enum Hold {
    Display { _connection: Connection },
    System { _inhibitor: OwnedFd },
}

impl Hold {
    pub(super) fn acquire(wake: Wake, who: &str, reason: &str) -> zbus::Result<Hold> {
        zbus::block_on(async {
            match wake {
                Wake::Display => {
                    let connection = Connection::session().await?;
                    connection
                        .call_method(
                            Some(SCREEN_SAVER),
                            SCREEN_SAVER_PATH,
                            Some(SCREEN_SAVER),
                            "Inhibit",
                            &(who, reason),
                        )
                        .await?;
                    Ok(Hold::Display {
                        _connection: connection,
                    })
                }
                Wake::System => {
                    let connection = Connection::system().await?;
                    let reply = connection
                        .call_method(
                            Some(LOGIN),
                            LOGIN_PATH,
                            Some(LOGIN_MANAGER),
                            "Inhibit",
                            &(SLEEP, who, reason, BLOCK),
                        )
                        .await?;
                    let descriptor = reply.body().deserialize::<zbus::OwnedFd>()?;
                    Ok(Hold::System {
                        _inhibitor: OwnedFd::from(descriptor),
                    })
                }
            }
        })
    }
}
