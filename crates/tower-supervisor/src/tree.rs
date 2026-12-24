//! Removing Tower's working folders, whatever the tools in them left read-only.

use std::ffi::CStr;
use std::os::fd::{AsFd, BorrowedFd};
use std::path::Path;

use nix::dir::{Dir, Type};
use nix::fcntl::OFlag;
use nix::sys::stat::{FchmodatFlags, Mode, fchmodat};

/// Removes a folder and everything in it; gone already is fine. A folder
/// left read-only (Go's module cache) is made writable first, and a process
/// that was still writing may leave a file behind once: it tries again. A
/// link in it is not followed.
pub(crate) fn remove_tree(dir: &Path) -> std::io::Result<()> {
    let mut result = Ok(());
    for attempt in 0..3 {
        result = match std::fs::remove_dir_all(dir) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            r => r,
        };
        if result.is_ok() {
            break;
        }
        if attempt == 0 {
            make_writable(dir);
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    result
}

/// Only directories, and only ones inside `dir`: each is opened from its parent and never through a link, so nothing
/// that swaps a directory for a link meanwhile leads this out of the tree.
fn make_writable(dir: &Path) {
    let (Some(parent), Some(name)) = (dir.parent(), dir.file_name()) else { return };
    let Ok(parent) = std::fs::File::open(parent) else { return };
    let name = std::ffi::CString::new(name.as_encoded_bytes());
    if let Ok(name) = name {
        make_writable_at(parent.as_fd(), &name);
    }
}

fn make_writable_at(parent: BorrowedFd<'_>, name: &CStr) {
    // Opening it takes the permission it may lack. This never follows a link: one gets the mode itself.
    let _ = fchmodat(parent, name, Mode::S_IRWXU, FchmodatFlags::NoFollowSymlink);
    let flags = OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC;
    let Ok(mut dir) = Dir::openat(parent, name, flags, Mode::empty()) else { return };
    let inside: Vec<_> = dir
        .iter()
        .flatten()
        .filter(|e| e.file_type() == Some(Type::Directory) && ![c".", c".."].contains(&e.file_name()))
        .map(|e| e.file_name().to_owned())
        .collect();
    for name in inside {
        make_writable_at(dir.as_fd(), &name);
    }
}
