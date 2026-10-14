//! User-private Unix sockets, shared by the collector socket and the viewer's dev socket.
//!
//! The socket's directory must be a real directory owned by the current user with mode
//! `0700`. The socket is `0600` and held under an exclusive lock on `<path>.lock`, so a
//! second server fails instead of stealing it, and a stale socket is removed only while
//! the lock is held and only if it really is a socket. Both ends check the other's uid.

use std::{
    fs::{self, File},
    io,
    os::unix::{
        fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
};

/// The default path `$XDG_RUNTIME_DIR/procscape/<name>`, unless `override_var` is set.
///
/// # Errors
/// Fails when neither the override nor `XDG_RUNTIME_DIR` is set.
pub fn default_path(override_var: &str, name: &str) -> io::Result<PathBuf> {
    if let Some(path) = std::env::var_os(override_var) {
        return Ok(PathBuf::from(path));
    }
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            format!("neither {override_var} nor XDG_RUNTIME_DIR is set"),
        )
    })?;
    Ok(PathBuf::from(runtime).join("procscape").join(name))
}

fn current_uid() -> u32 {
    rustix::process::getuid().as_raw()
}

/// Creates `dir` if missing, then insists it is a real directory owned by `uid` with mode 0700.
fn private_dir(dir: &Path, uid: u32) -> io::Result<()> {
    match fs::DirBuilder::new().mode(0o700).create(dir) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
        _ => {}
    }
    let meta = fs::symlink_metadata(dir)?;
    if !meta.file_type().is_dir() || meta.uid() != uid || meta.mode() & 0o077 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "{} must be a directory owned by uid {uid} with mode 0700",
                dir.display()
            ),
        ));
    }
    Ok(())
}

/// A bound socket. Dropping it removes the socket file and releases the lock.
pub struct Bound {
    /// The listener; accept from it and check each peer with [`peer_is_current_user`].
    pub listener: UnixListener,
    path: PathBuf,
    _lock: File,
}

impl Bound {
    /// Where the socket lives.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Bound {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// Locks, cleans up a stale socket, and binds `path` with mode 0600.
///
/// # Errors
/// Fails if the directory is not private to this user, another server holds the lock, a
/// non-socket occupies the path, or binding fails.
pub fn bind(path: &Path) -> io::Result<Bound> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    private_dir(dir, current_uid())?;

    let mut lock_path = path.as_os_str().to_owned();
    lock_path.push(".lock");
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits().cast_signed())
        .open(&lock_path)?;
    rustix::fs::flock(&lock, rustix::fs::FlockOperation::NonBlockingLockExclusive).map_err(
        |_| {
            io::Error::new(
                io::ErrorKind::AddrInUse,
                format!("another process holds {}", path.display()),
            )
        },
    )?;

    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_socket() => fs::remove_file(path)?,
        Ok(_) => {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("{} exists and is not a socket", path.display()),
            ));
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let listener = UnixListener::bind(path)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    Ok(Bound {
        listener,
        path: path.to_path_buf(),
        _lock: lock,
    })
}

/// Whether the process at the other end runs as the current user.
#[must_use]
pub fn peer_is_current_user(stream: &UnixStream) -> bool {
    rustix::net::sockopt::socket_peercred(stream)
        .is_ok_and(|cred| cred.uid.as_raw() == current_uid())
}

/// Connects to `path` and refuses a server running as another user.
///
/// # Errors
/// Fails if connecting fails or the server is another user.
pub fn connect(path: &Path) -> io::Result<UnixStream> {
    let stream = UnixStream::connect(path)
        .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
    if !peer_is_current_user(&stream) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{} is served by another user", path.display()),
        ));
    }
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn scratch() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "procscape-test-{}-{}",
            std::process::id(),
            std::thread::current()
                .name()
                .unwrap_or("t")
                .replace("::", "-")
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn should_bind_connect_and_clean_up() {
        let dir = scratch();
        let path = dir.join("s.sock");
        let bound = bind(&path).unwrap();
        assert_eq!(
            fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let client = connect(&path).unwrap();
        let (server_side, _) = bound.listener.accept().unwrap();
        assert!(peer_is_current_user(&server_side));
        drop(client);
        drop(bound);
        assert!(!path.exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn should_refuse_a_second_server() {
        let dir = scratch();
        let path = dir.join("s.sock");
        let first = bind(&path).unwrap();
        let err = bind(&path).err().unwrap();
        assert_eq!(err.kind(), io::ErrorKind::AddrInUse);
        drop(first);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn should_refuse_a_shared_directory_and_a_non_socket() {
        let dir = scratch();
        fs::create_dir(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        let path = dir.join("s.sock");
        assert_eq!(
            bind(&path).err().unwrap().kind(),
            io::ErrorKind::PermissionDenied
        );

        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        fs::write(&path, b"not a socket").unwrap();
        assert_eq!(
            bind(&path).err().unwrap().kind(),
            io::ErrorKind::AlreadyExists
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
