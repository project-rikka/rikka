//! The HTTP server programs of Windows share, `http.sys` behind
//! `httpapi.dll`, on top of the sockets of the host. Each program listens for
//! itself.

mod calls;
mod code;
mod connection;
mod exchange;
mod fields;
mod listening;
mod queue;
mod request;
mod response;
mod routes;

pub use calls::http_library;
