//! Fassung ohne Cargo-Feature `ki`: nichts rechnet, alles bleibt still.
use super::{Job, Out};
use pnp_net::Wake;
use std::path::PathBuf;

/// Kennungen und Namen der Stimmen
pub const VOICES: fn() -> Vec<(String, String)> = Vec::new;

pub struct Motor;

impl Motor {
    pub const AVAILABLE: bool = false;

    pub fn new(_models: PathBuf, _wake: Wake) -> Motor {
        Motor
    }
    pub fn submit(&mut self, _job: Job) {}
    pub fn download(&mut self, _id: &str) {}
    pub fn cancel_download(&mut self, _id: &str) {}
    pub fn cancel_work(&mut self) {}
    pub fn skip(&mut self, _id: u64) {}
    pub fn skip_all(&mut self) {}
    pub fn cancel_regie(&mut self) {}
    pub fn poll(&mut self) -> Vec<Out> {
        Vec::new()
    }
}
