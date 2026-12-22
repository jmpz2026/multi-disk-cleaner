//! Disk scanning: a fast NTFS `$MFT` reader (admin) and a portable directory walk.

pub mod helper;
pub mod mft;
pub mod tree;
pub mod walk;

use std::sync::atomic::{AtomicBool, AtomicU64};

#[derive(Default)]
pub struct Progress {
    pub files: AtomicU64,
    pub bytes: AtomicU64,
    pub cancel: AtomicBool,
}

pub struct Scan {
    pub tree: tree::Tree,
    pub unreadable: Vec<String>,
}

#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    NotADirectory(String),
    /// The user declined the UAC prompt.
    Declined,
    Cancelled,
    Other(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(e) => write!(f, "{e}"),
            Error::NotADirectory(p) => write!(f, "not a directory: {p}"),
            Error::Declined => write!(f, "administrator permission was declined"),
            Error::Cancelled => write!(f, "cancelled"),
            Error::Other(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}
