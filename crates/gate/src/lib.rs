//! Decides what a page may reach, and carries what is allowed through the server's machine. See README.md.
//!
//! [`Proxy`] takes what the engine sends, one port for each profile. The app itself can call [`Gate::carry`]. Both follow the same rules.
pub mod address;
mod body;
mod gate;
pub mod head;
mod home;
mod permits;
pub mod policy;
mod pool;
mod proxy;
pub mod record;
mod reply;
mod secret;
mod sockets;
mod talk;
mod typed;
mod upstream;
pub mod web;
mod wires;

pub use body::{Body, Feed, Unwanted};
pub use gate::{Asker, Event, Gate, MARK, Setup, What};
pub use head::Headers;
pub use home::{By, Home, Step, Way, literal};
pub use permits::{Grants, PASS, Pass};
pub use policy::{Facts, Place, Profile, Resolve};
pub use proxy::Proxy;
pub use reply::{Reply, Request};
pub use sockets::SCRIPT;
pub use typed::{Seal, send_direct};
pub use wires::{Stats, Wired};
