// Modified from upstream by Bluetwinklez (renamed for Lantern); see NOTICE.
//! Paths stored in a document reach the file system only through [`resolve`] (built on
//! [`lantern_photo_io::doc_path::resolve`]): linked smart objects, the Displace map and Color Lookup
//! file a smart filter re-reads, data-set images and video footage. A refused path is handled like
//! a missing file: the layer keeps its last rendering, and commands that need the file say why.
//!
//! Smart-object rendering has no `Session` argument, so the path of the document being worked on
//! travels in a thread-local scope, entered where commands run ([`crate::Session::edit`], command
//! dispatch, background jobs). Outside a scope there is no document: relative paths are refused
//! and only local absolute paths are followed.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

pub use lantern_photo_io::doc_path::NotFollowed;

thread_local! {
    static DOCUMENT: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// Restores the previous document path when dropped.
pub(crate) struct DocumentScope(Option<PathBuf>);

impl Drop for DocumentScope {
    fn drop(&mut self) {
        let previous = self.0.take();
        DOCUMENT.with(|d| *d.borrow_mut() = previous);
    }
}

/// Resolve stored paths against `document` (the path of the document being worked on, `None`
/// for one without a file) until the returned scope is dropped.
pub(crate) fn scope(document: Option<&Path>) -> DocumentScope {
    let next = document.filter(|d| !d.as_os_str().is_empty()).map(Path::to_path_buf);
    DocumentScope(DOCUMENT.with(|d| d.replace(next)))
}

/// The document path of the current scope (to carry it to another thread).
pub(crate) fn current() -> Option<PathBuf> {
    DOCUMENT.with(|d| d.borrow().clone())
}

/// The file to open for `stored`, a path stored in the document of the current scope.
pub fn resolve(stored: &str) -> Result<PathBuf, NotFollowed> {
    resolve_in(stored, current().as_deref())
}

/// The file to open for `stored`, a path stored in the document saved at `document`. While the
/// app asks before following links out of the document's folder ([`ask_before_external_links`]),
/// such a link is [`NotFollowed::NeedsApproval`] until [`approve_external_links`] is called for the
/// document.
pub fn resolve_in(stored: &str, document: Option<&Path>) -> Result<PathBuf, NotFollowed> {
    let file = lantern_photo_io::doc_path::resolve(stored, document)?;
    check_consent(file, document, ASK.load(Ordering::Relaxed), document.is_some_and(approved))
}

/// `file` when it may be followed: the policy is not asking, the document is approved, the document
/// has no folder to compare with, or the file is inside the document's folder.
fn check_consent(file: PathBuf, document: Option<&Path>, ask: bool, approved: bool) -> Result<PathBuf, NotFollowed> {
    match document {
        Some(document) if ask && !approved && is_outside(&file, document) => Err(NotFollowed::NeedsApproval),
        _ => Ok(file),
    }
}

/// Whether `file` is outside the folder of `document`.
fn is_outside(file: &Path, document: &Path) -> bool {
    let document = if document.is_relative() { std::path::absolute(document).unwrap_or_else(|_| document.to_path_buf()) } else { document.to_path_buf() };
    // Windows file names are not case sensitive.
    let fold = |p: &Path| if cfg!(windows) { PathBuf::from(p.to_string_lossy().to_lowercase()) } else { p.to_path_buf() };
    document.parent().is_some_and(|folder| !folder.as_os_str().is_empty() && !fold(file).starts_with(fold(folder)))
}

/// The stored paths of `stored` that resolve to a file outside the folder of `document`.
pub fn external_links<'a>(stored: impl IntoIterator<Item = &'a str>, document: &Path) -> Vec<String> {
    stored
        .into_iter()
        .filter(|path| lantern_photo_io::doc_path::resolve(path, Some(document)).is_ok_and(|file| is_outside(&file, document)))
        .map(str::to_owned)
        .collect()
}

static ASK: AtomicBool = AtomicBool::new(false);
static APPROVED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Turns on (or off) asking before a document's links to files outside its own folder are followed.
/// Off by default, so scripts and tests read what they are given; the desktop app turns it on and
/// asks the user once per document ([`approve_external_links`]).
pub fn ask_before_external_links(on: bool) {
    ASK.store(on, Ordering::Relaxed);
}

/// Whether links outside a document's folder wait for [`approve_external_links`].
pub fn asks_before_external_links() -> bool {
    ASK.load(Ordering::Relaxed)
}

/// The user agreed that the document saved at `document` may load files outside its folder.
pub fn approve_external_links(document: &Path) {
    let mut approved = APPROVED.lock().unwrap_or_else(PoisonError::into_inner);
    if !approved.iter().any(|d| d == document) {
        approved.push(document.to_path_buf());
    }
}

/// Whether [`approve_external_links`] was called for `document`.
pub fn approved(document: &Path) -> bool {
    APPROVED.lock().unwrap_or_else(PoisonError::into_inner).iter().any(|d| d == document)
}

/// The message for a stored path that is not followed.
pub(crate) fn refusal(what: &str, stored: &str, why: NotFollowed) -> crate::EngineError {
    crate::EngineError::message_with(
        "error.core.doc_path.what_stored_is_not_opened_why",
        "{what} {stored} is not opened: {why}",
        [("what", what.to_string()), ("stored", stored.to_string()), ("why", why.to_string())],
    )
}

#[cfg(test)]
mod tests;
