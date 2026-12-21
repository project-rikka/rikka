mod app;
mod carried;
mod device;
pub mod embedded;
mod error;
mod instance;
mod launch;
mod lifecycle;
mod preload;
pub mod prelude;
mod sender;
mod tasks;
#[cfg(unix)]
mod wayland;
#[cfg(windows)]
mod win32;
mod window;

#[cfg(unix)]
use wayland as backend;
#[cfg(windows)]
use win32 as backend;

pub use app::App;
pub use error::{Error, Result, SendError};
pub use instance::Instance;
pub use lifecycle::{Dispatcher, Residency, dispatcher, quit};
pub use sender::Sender;
#[cfg(unix)]
pub use wayland::token::activation_token;
pub use window::{Factory, IntoWindows, Opening, Window, WindowParent, WindowShape, open_window};

pub use rikka_heap::global_allocator;
pub use rikka_instance::LaunchRequest;
