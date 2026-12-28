//! Interactive shell pieces shared by `tursodb` and `tursopg`.

pub mod config;
pub mod dot_command;
pub mod helper;
pub mod input;

pub use helper::LimboHelper;
pub use input::OutputMode;

use std::path::PathBuf;
use std::sync::LazyLock;

pub static HOME_DIR: LazyLock<PathBuf> =
    LazyLock::new(|| dirs::home_dir().expect("could not resolve home directory"));