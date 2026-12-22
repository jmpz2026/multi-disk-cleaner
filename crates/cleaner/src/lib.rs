//! Moves confirmed items to the Recycle Bin and runs the official cleanup commands.
//! This is the only crate that deletes. It never empties the bin.

pub mod bin;
pub mod check;
pub mod command;
pub mod log;
pub mod plan;
pub mod recycle;

pub use log::Log;
pub use plan::{prepare, run, Confirmed, Outcome, Plan, Selection};

use serde::Serialize;

/// Why an item was left alone. The interface translates it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    /// It was not among the results of the rules, or its verdict is "keep".
    NotOffered,
    /// "Review" and synced items need their own confirmation.
    NeedsAcknowledgement,
    Protected,
    /// The item is a junction or symlink.
    Link,
    /// The path now leads somewhere else.
    Redirected,
    /// Different from the scan. Holds the first path that differs.
    Changed(String),
    Gone,
    /// Content that is only in the cloud skips the local bin, and removing it frees nothing here.
    CloudOnly,
    Unreadable(String),
    /// A parent folder could not be held in place.
    ParentBusy(String),
    /// A name that Windows may open as a different file.
    UnsafeName,
    /// The path of the item is too long for the shell.
    TooLong(String),
    /// Bigger than the free room of the bin. Moving it would push out older items.
    BinFull,
    BinDisabled,
    /// Network, removable or unknown drive: no reliable bin.
    NoBin,
    /// Windows was about to delete it permanently. It does not say so for items that do not fit.
    WouldDeleteForever,
    /// A duplicate without another identical copy that stays.
    NoCopyLeft,
    /// It is inside a folder that was also chosen.
    InsideAnother,
    Cancelled,
}

pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
