//! Pactora backend library crate.
//!
//! Layering (each layer only calls the one below it):
//!
//! ```text
//! routes    -> URL + method to handler mapping, middleware
//! handlers  -> HTTP concerns: extract, validate, call services, shape responses
//! services  -> business logic and database access
//! models    -> domain types, validation, trade state machine
//! stellar   -> Soroban RPC client, XDR codec (read-only)
//! ```
pub mod auth;
pub mod config;
pub mod errors;
pub mod handlers;
pub mod models;
pub mod routes;
pub mod services;
pub mod state;
pub mod stellar;
