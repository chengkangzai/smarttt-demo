pub mod admin;
mod app;
pub mod config;
mod console;
pub mod demo;
pub mod http;
pub mod mail;
pub mod models;
pub mod pdf;
pub mod policies;
pub mod routes;
#[path = "../database/seeders/mod.rs"]
pub mod seeders;
pub mod testing;

pub use app::{configure, create};
