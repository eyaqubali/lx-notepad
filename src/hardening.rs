//! Linux process hardening and strict filesystem permissions (0700 dirs, 0600 files).

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// Summary of runtime process-hardening protections applied at startup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HardeningStatus {
    pub dumpable_disabled: bool,
    pub core_dumps_disabled: bool,
}

/// Disables core dumps and process memory dumping (`ptrace` from non-privileged peers).
pub fn apply_process_hardening() -> HardeningStatus {
    let dumpable_disabled = unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0) } == 0;
    let zero_limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    let core_dumps_disabled = unsafe { libc::setrlimit(libc::RLIMIT_CORE, &zero_limit) } == 0;
    HardeningStatus {
        dumpable_disabled,
        core_dumps_disabled,
    }
}

/// Returns Lx Notepad's private data directory (`$XDG_DATA_HOME/lx-notepad` or `~/.local/share/lx-notepad`).
pub fn app_data_dir() -> Result<PathBuf, String> {
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(xdg).join("lx-notepad"));
    }
    let home = std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .ok_or_else(|| "HOME environment variable is not set.".to_string())?;
    Ok(PathBuf::from(home).join(".local").join("share").join("lx-notepad"))
}

/// Creates `dir` if missing and enforces mode `0700`.
pub fn ensure_secure_dir(dir: &Path) -> Result<(), String> {
    if !dir.exists() {
        fs::create_dir_all(dir)
            .map_err(|e| format!("Could not create data directory {}: {e}", dir.display()))?;
    }
    let perms = fs::Permissions::from_mode(0o700);
    fs::set_permissions(dir, perms)
        .map_err(|e| format!("Could not set 0700 permissions on {}: {e}", dir.display()))
}

/// Enforces mode `0600` on `path` if it exists.
pub fn ensure_secure_file(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Ok(());
    }
    let perms = fs::Permissions::from_mode(0o600);
    fs::set_permissions(path, perms)
        .map_err(|e| format!("Could not set 0600 permissions on {}: {e}", path.display()))
}

/// Tightens permissions on SQLCipher database and its sidecar journal/WAL/SHM files.
pub fn tighten_db_permissions(db_path: &Path) {
    let _ = ensure_secure_file(db_path);
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut s = db_path.as_os_str().to_os_string();
        s.push(suffix);
        let sidecar = PathBuf::from(s);
        let _ = ensure_secure_file(&sidecar);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secure_dir_and_file_permissions() {
        let dir = std::env::temp_dir().join(format!("lx_notepad_perm_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        ensure_secure_dir(&dir).unwrap();
        let dmode = fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
        assert_eq!(dmode, 0o700);

        let file = dir.join("secret.bin");
        fs::write(&file, b"test").unwrap();
        ensure_secure_file(&file).unwrap();
        let fmode = fs::metadata(&file).unwrap().permissions().mode() & 0o777;
        assert_eq!(fmode, 0o600);

        let _ = fs::remove_dir_all(&dir);
    }
}
