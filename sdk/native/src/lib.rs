mod abi;
mod api;
mod application;
mod context;
mod credentials;
mod embedding;
mod error;
#[allow(dead_code, clippy::too_many_arguments)]
mod ffi;
mod handlers;
mod input;
mod localization;
mod media;
mod settings;
mod values;
mod view;
mod wake_lock;
mod window;

rikka_app::global_allocator!();
