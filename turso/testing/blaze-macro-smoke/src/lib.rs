//! Minimal crate for Blaze proc-macro regression (bristol-ventures#138).

use serde::Serialize;
use strum::Display;

#[derive(Serialize, Display)]
#[strum(serialize_all = "snake_case")]
pub enum Smoke {
    Ok,
}

pub fn smoke() -> Smoke {
    Smoke::Ok
}