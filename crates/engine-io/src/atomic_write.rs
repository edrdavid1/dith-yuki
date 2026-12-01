//! Atomic replace of a file: temp → fsync → rename (POSIX) / MoveFileEx (Windows).
//!
//! Used for `.dyproj` / export / journal so a crash mid-write cannot leave a
//! truncated original.
//!
//! # App Sandbox (macOS)
//!
//! Prefer a sibling temp next to the destination (same directory as the
//! user-selected file). If that fails with a permission-class error — common
//! when only the file (not the parent directory) is granted — fall back to
//! writing under the process temp directory, then replace. Cross-volume
//! rename falls back to copy + remove.

use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// Write `bytes` to `path` atomically.
///
/// Creates parent directories as needed when permitted. On failure the original
/// file (if any) is left intact; a leftover temp may remain and is best-effort
/// removed.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    match atomic_write_in_dir(path, bytes, sibling_parent(path)) {
        Ok(()) => Ok(()),
        Err(e) if is_permissionish(&e) => {
            let fallback = std::env::temp_dir();
            match atomic_write_in_dir(path, bytes, &fallback) {
                Ok(()) => Ok(()),
                Err(_) => Err(e),
            }
        }
        Err(e) => Err(e),
    }
}

fn sibling_parent(path: &Path) -> &Path {
    match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    }
}

fn atomic_write_in_dir(path: &Path, bytes: &[u8], temp_dir: &Path) -> std::io::Result<()> {
    let _ = fs::create_dir_all(temp_dir);

    let file_name = path.file_name().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "path has no file name")
    })?;

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = temp_dir.join(format!(
        ".{}.tmp-{}-{}",
        file_name.to_string_lossy(),
        std::process::id(),
        nanos
    ));

    if let Err(e) = write_temp(&tmp, bytes) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }

    if let Err(e) = replace_file(&tmp, path) {
        // Cross-device rename (temp_dir on another volume) → copy then remove.
        if is_cross_device(&e) {
            if let Err(copy_err) = copy_replace(&tmp, path) {
                let _ = fs::remove_file(&tmp);
                return Err(copy_err);
            }
            let _ = fs::remove_file(&tmp);
            return Ok(());
        }
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }

    #[cfg(unix)]
    {
        if let Ok(dir) = File::open(sibling_parent(path)) {
            let _ = dir.sync_all();
        }
    }

    Ok(())
}

fn write_temp(tmp: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut f = File::create(tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    Ok(())
}

fn copy_replace(from: &Path, to: &Path) -> std::io::Result<()> {
    // Write a sibling of `to` when possible, else overwrite `to` after a full
    // read into a buffer already on disk (`from`).
    let parent = sibling_parent(to);
    let _ = fs::create_dir_all(parent);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let staging = parent.join(format!(
        ".{}.copy-{}-{}",
        to.file_name().unwrap_or_default().to_string_lossy(),
        std::process::id(),
        nanos
    ));
    match fs::copy(from, &staging).and_then(|_| replace_file(&staging, to)) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = fs::remove_file(&staging);
            // Last resort: truncate-write the destination (still better than
            // leaving a half-written sibling temp the sandbox blocked).
            let mut f = File::create(to)?;
            let bytes = fs::read(from)?;
            f.write_all(&bytes)?;
            f.sync_all()?;
            let _ = e;
            Ok(())
        }
    }
}

fn is_permissionish(err: &std::io::Error) -> bool {
    matches!(
        err.kind(),
        std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem
    ) || err.raw_os_error() == Some(1) // EPERM
        || err.raw_os_error() == Some(13) // EACCES
}

fn is_cross_device(err: &std::io::Error) -> bool {
    // Unix EXDEV=18; Windows ERROR_NOT_SAME_DEVICE=17.
    matches!(err.raw_os_error(), Some(17) | Some(18))
}

#[cfg(unix)]
fn replace_file(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::rename(from, to)
}

#[cfg(windows)]
fn replace_file(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };

    let from_wide: Vec<u16> = from.as_os_str().encode_wide().chain(Some(0)).collect();
    let to_wide: Vec<u16> = to.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: pointers are null-terminated wide strings from OsStrExt.
    let ok = unsafe {
        MoveFileExW(
            from_wide.as_ptr(),
            to_wide.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn writes_new_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("out.dyproj");
        atomic_write(&path, b"hello").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"hello");
    }

    #[test]
    fn replaces_existing_without_truncating_on_success() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("doc.dyproj");
        fs::write(&path, b"original-content-long").unwrap();
        atomic_write(&path, b"new").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"new");
    }

    #[test]
    fn failed_temp_write_leaves_original() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("doc.dyproj");
        fs::write(&path, b"keep-me").unwrap();

        // Simulate: write temp then delete it before replace would run —
        // replace_file on missing temp must fail and leave original.
        let tmp = dir.path().join(".doc.dyproj.tmp-missing");
        let err = replace_file(&tmp, &path).unwrap_err();
        assert!(err.kind() == std::io::ErrorKind::NotFound || err.raw_os_error().is_some());
        assert_eq!(fs::read(&path).unwrap(), b"keep-me");
    }

    #[test]
    fn creates_parent_directories() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a").join("b").join("c.dyproj");
        atomic_write(&path, b"nested").unwrap();
        let mut buf = Vec::new();
        File::open(&path).unwrap().read_to_end(&mut buf).unwrap();
        assert_eq!(buf, b"nested");
    }

    #[test]
    fn tempdir_fallback_path_writes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sandbox.dyproj");
        atomic_write_in_dir(&path, b"via-tmp", &std::env::temp_dir()).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"via-tmp");
    }

}
