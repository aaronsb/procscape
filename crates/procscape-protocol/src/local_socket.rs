//! User-private Unix sockets, shared by the collector socket and the viewer's dev socket.
//!
//! The socket's directory must be a real directory owned by the current user with mode
//! `0700`. The socket is `0600` and held under an exclusive lock on `<path>.lock`, so a
//! second server fails instead of stealing it, and a stale socket is removed only while
//! the lock is held and only if it really is a socket. Both ends check the other's uid.
//!
//! [`bind_for`] binds the socket of a privileged collector on behalf of another user
//! (ADR-402 decision 3 (b)): it works through descriptors, never following a link the user
//! could plant in the directory the user owns, and gives the directory, the socket and its
//! lock to that user.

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
    /// For [`bind_for`]: the directory and the socket's name in it, so the socket is
    /// removed through the directory it was made in, never by a path the user can redirect.
    within: Option<(std::os::fd::OwnedFd, std::ffi::OsString)>,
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
        match &self.within {
            Some((dir, name)) => {
                let _ = rustix::fs::unlinkat(dir, name.as_os_str(), rustix::fs::AtFlags::empty());
            }
            None => {
                let _ = fs::remove_file(&self.path);
            }
        }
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
        within: None,
    })
}

/// `/proc/self/fd/<fd>`: the file a descriptor holds, reached without following any link
/// put in its place since it was opened.
fn through(fd: &impl std::os::fd::AsRawFd) -> PathBuf {
    PathBuf::from(format!("/proc/self/fd/{}", fd.as_raw_fd()))
}

/// Binds `path` for the user `uid` (group `gid`), as a privileged collector does under
/// `sudo` (ADR-402 decision 3 (b)). The directory is created if missing and must then be a
/// real directory, never a link, owned by `uid` with mode 0700; the socket and its lock are
/// given to `uid` and the socket made 0600. Every step after opening the directory goes
/// through its descriptor, and the socket's mode and owner are set through a descriptor of
/// the socket itself, so a link the user plants meanwhile is never followed. Run by the user
/// itself (unprivileged, or in tests), giving a file to oneself changes nothing.
///
/// # Errors
/// Fails where [`bind`] does, if the directory's parent cannot be opened, if any name in
/// the directory turns out to be a link, or if a file cannot be given to `uid`.
pub fn bind_for(path: &Path, uid: u32, gid: u32) -> io::Result<Bound> {
    use rustix::fs::{AtFlags, FileType, Mode, OFlags};
    let refused = |what: String| io::Error::new(io::ErrorKind::PermissionDenied, what);
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(refused(format!("{} has no directory", path.display())));
    };
    let (Some(parent), Some(dir_name)) = (dir.parent(), dir.file_name()) else {
        return Err(refused(format!("{} has no parent", dir.display())));
    };
    let (owner, group) = (
        rustix::fs::Uid::from_raw(uid),
        rustix::fs::Gid::from_raw(gid),
    );
    let parent = rustix::fs::open(
        parent,
        OFlags::DIRECTORY | OFlags::RDONLY | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    match rustix::fs::mkdirat(&parent, dir_name, Mode::RWXU) {
        Ok(()) | Err(rustix::io::Errno::EXIST) => {}
        Err(e) => return Err(e.into()),
    }
    let dirfd = rustix::fs::openat(
        &parent,
        dir_name,
        OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::RDONLY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|e| refused(format!("{}: {e}", dir.display())))?;
    if FileType::from_raw_mode(rustix::fs::fstat(&dirfd)?.st_mode) != FileType::Directory {
        return Err(refused(format!("{} is not a directory", dir.display())));
    }
    rustix::fs::fchown(&dirfd, Some(owner), Some(group))?;
    let meta = rustix::fs::fstat(&dirfd)?;
    if meta.st_uid != uid || meta.st_mode & 0o077 != 0 {
        return Err(refused(format!(
            "{} must be a directory owned by uid {uid} with mode 0700",
            dir.display()
        )));
    }

    let lock = lock_for(&dirfd, name, path, uid)?;
    rustix::fs::fchown(&lock, Some(owner), Some(group))?;
    rustix::fs::flock(&lock, rustix::fs::FlockOperation::NonBlockingLockExclusive).map_err(
        |_| {
            io::Error::new(
                io::ErrorKind::AddrInUse,
                format!("another process holds {}", path.display()),
            )
        },
    )?;

    match rustix::fs::statat(&dirfd, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(st) if FileType::from_raw_mode(st.st_mode) == FileType::Socket => {
            rustix::fs::unlinkat(&dirfd, name, AtFlags::empty())?;
        }
        Ok(_) => {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("{} exists and is not a socket", path.display()),
            ));
        }
        Err(rustix::io::Errno::NOENT) => {}
        Err(e) => return Err(e.into()),
    }
    // Bound through the opened directory, so a directory renamed or replaced since is not
    // the one used.
    let listener = UnixListener::bind(through(&dirfd).join(name))?;
    // The socket's own inode, never a link put in its place since the bind.
    let socket = rustix::fs::openat(
        &dirfd,
        name,
        OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    let st = rustix::fs::fstat(&socket)?;
    // A second name for the socket would be a way to it the directory's mode does not guard.
    if FileType::from_raw_mode(st.st_mode) != FileType::Socket || st.st_nlink != 1 {
        return Err(refused(format!("{} was replaced", path.display())));
    }
    rustix::fs::chmod(through(&socket), Mode::RUSR | Mode::WUSR)?;
    rustix::fs::chownat(&socket, "", Some(owner), Some(group), AtFlags::EMPTY_PATH)?;
    let st = rustix::fs::fstat(&socket)?;
    if st.st_uid != uid || st.st_mode & 0o777 != 0o600 {
        return Err(refused(format!(
            "{} must be owned by uid {uid} with mode 0600",
            path.display()
        )));
    }
    Ok(Bound {
        listener,
        path: path.to_path_buf(),
        _lock: File::from(lock),
        within: Some((dirfd, name.to_owned())),
    })
}

/// Opens the lock beside the socket `name` in `dirfd` for [`bind_for`]: made fresh with
/// `O_EXCL`, or, left by an earlier run, opened without following a link and without
/// blocking on a FIFO, and accepted only as a regular file with one name, owned by `uid` or
/// by this process, so changing its owner cannot reach any other file.
fn lock_for(
    dirfd: &std::os::fd::OwnedFd,
    name: &std::ffi::OsStr,
    path: &Path,
    uid: u32,
) -> io::Result<std::os::fd::OwnedFd> {
    use rustix::fs::{FileType, Mode, OFlags};
    let mut lock_name = name.to_owned();
    lock_name.push(".lock");
    let flags = OFlags::WRONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let lock = match rustix::fs::openat(
        dirfd,
        lock_name.as_os_str(),
        flags | OFlags::CREATE | OFlags::EXCL,
        Mode::RUSR | Mode::WUSR,
    ) {
        Err(rustix::io::Errno::EXIST) => {
            rustix::fs::openat(dirfd, lock_name.as_os_str(), flags, Mode::empty())?
        }
        other => other?,
    };
    let st = rustix::fs::fstat(&lock)?;
    let own = rustix::process::geteuid().as_raw();
    if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile
        || st.st_nlink != 1
        || (st.st_uid != uid && st.st_uid != own)
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "{}.lock must be a regular file with one name, owned by uid {uid}",
                path.display()
            ),
        ));
    }
    Ok(lock)
}

/// The process id, user id and group id of the process at the other end, as the kernel
/// recorded them when that end connected or listened.
#[must_use]
pub fn peer_cred(stream: &UnixStream) -> Option<(u32, u32, u32)> {
    rustix::net::sockopt::socket_peercred(stream).ok().map(|c| {
        (
            c.pid.as_raw_nonzero().get().unsigned_abs(),
            c.uid.as_raw(),
            c.gid.as_raw(),
        )
    })
}

/// Whether the process at the other end runs as `uid`.
#[must_use]
pub fn peer_is_user(stream: &UnixStream, uid: u32) -> bool {
    peer_cred(stream).is_some_and(|(_, peer, _)| peer == uid)
}

/// Whether the process at the other end runs as the current user.
#[must_use]
pub fn peer_is_current_user(stream: &UnixStream) -> bool {
    peer_is_user(stream, current_uid())
}

/// Connects to `path` and refuses a server running as another user.
///
/// # Errors
/// Fails if connecting fails or the server is another user.
pub fn connect(path: &Path) -> io::Result<UnixStream> {
    connect_allowing_root(path, false)
}

/// Connects to `path` and refuses a server running as another user, or, when
/// `allow_root`, as anyone but the current user or root. A root server is a privileged
/// collector under `sudo` (ADR-402 decision 3 (b)); the caller must verify it before
/// trusting what it says.
///
/// # Errors
/// Fails if connecting fails or the server is another user.
pub fn connect_allowing_root(path: &Path, allow_root: bool) -> io::Result<UnixStream> {
    let stream = UnixStream::connect(path)
        .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
    let admitted = peer_cred(&stream)
        .is_some_and(|(_, uid, _)| uid == current_uid() || (allow_root && uid == 0));
    if !admitted {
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

    fn own_ids() -> (u32, u32) {
        (current_uid(), rustix::process::getgid().as_raw())
    }

    #[test]
    fn should_bind_for_a_user_through_the_directory() {
        let dir = scratch();
        let path = dir.join("s.sock");
        let (uid, gid) = own_ids();
        let bound = bind_for(&path, uid, gid).unwrap();
        let meta = fs::symlink_metadata(&path).unwrap();
        assert!(meta.file_type().is_socket());
        assert_eq!((meta.uid(), meta.mode() & 0o777), (uid, 0o600));
        assert_eq!(fs::metadata(&dir).unwrap().mode() & 0o777, 0o700);
        let client = connect(&path).unwrap();
        let (server_side, _) = bound.listener.accept().unwrap();
        let (pid, peer_uid, _) = peer_cred(&server_side).unwrap();
        assert_eq!((pid, peer_uid), (std::process::id(), uid));
        assert_eq!(
            bind_for(&path, uid, gid).err().unwrap().kind(),
            io::ErrorKind::AddrInUse
        );
        drop((client, bound));
        assert!(!path.exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn should_refuse_a_link_planted_in_place_of_the_directory() {
        let dir = scratch();
        let target = dir.with_extension("target");
        let _ = fs::remove_dir_all(&target);
        fs::create_dir_all(&target).unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o700)).unwrap();
        std::os::unix::fs::symlink(&target, &dir).unwrap();
        let (uid, gid) = own_ids();
        let err = bind_for(&dir.join("s.sock"), uid, gid).err().unwrap();
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
        assert!(!target.join("s.sock").exists());
        fs::remove_file(&dir).unwrap();
        fs::remove_dir_all(target).unwrap();
    }

    #[test]
    fn should_refuse_a_lock_that_is_a_second_name_or_a_fifo() {
        let dir = scratch();
        fs::create_dir_all(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        let (uid, gid) = own_ids();
        // A hard link to another file at the lock's name: changing the lock's owner would
        // change that file's.
        let other = dir.join("other");
        fs::write(&other, b"x").unwrap();
        fs::hard_link(&other, dir.join("s.sock.lock")).unwrap();
        let err = bind_for(&dir.join("s.sock"), uid, gid).err().unwrap();
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied, "{err}");
        // A FIFO there: opened without blocking, and refused.
        fs::remove_file(dir.join("s.sock.lock")).unwrap();
        rustix::fs::mknodat(
            rustix::fs::CWD,
            dir.join("s.sock.lock"),
            rustix::fs::FileType::Fifo,
            rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR,
            0,
        )
        .unwrap();
        let err = bind_for(&dir.join("s.sock"), uid, gid).err().unwrap();
        assert!(
            matches!(
                err.kind(),
                io::ErrorKind::PermissionDenied | io::ErrorKind::NotFound | io::ErrorKind::Other
            ) || err.raw_os_error() == Some(6),
            "{err:?}"
        );
        // A lock left by an earlier run is reused.
        fs::remove_file(dir.join("s.sock.lock")).unwrap();
        drop(bind_for(&dir.join("s.sock"), uid, gid).unwrap());
        assert!(dir.join("s.sock.lock").exists());
        drop(bind_for(&dir.join("s.sock"), uid, gid).unwrap());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn should_unlink_the_socket_through_its_directory() {
        let dir = scratch();
        let path = dir.join("s.sock");
        let (uid, gid) = own_ids();
        let bound = bind_for(&path, uid, gid).unwrap();
        // The directory is renamed and another put in its place with a file at the
        // socket's name: dropping removes the real socket, not that file.
        let moved = dir.with_extension("moved");
        let _ = fs::remove_dir_all(&moved);
        fs::rename(&dir, &moved).unwrap();
        fs::create_dir_all(&dir).unwrap();
        fs::write(&path, b"keep").unwrap();
        drop(bound);
        assert!(path.exists(), "the file at the old path is untouched");
        assert!(!moved.join("s.sock").exists(), "the socket itself is gone");
        fs::remove_dir_all(dir).unwrap();
        fs::remove_dir_all(moved).unwrap();
    }

    #[test]
    fn should_refuse_a_link_planted_at_the_socket() {
        let dir = scratch();
        fs::create_dir_all(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        let victim = dir.join("victim");
        fs::write(&victim, b"x").unwrap();
        fs::set_permissions(&victim, fs::Permissions::from_mode(0o644)).unwrap();
        std::os::unix::fs::symlink(&victim, dir.join("s.sock")).unwrap();
        let (uid, gid) = own_ids();
        let err = bind_for(&dir.join("s.sock"), uid, gid).err().unwrap();
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(
            fs::metadata(&victim).unwrap().permissions().mode() & 0o777,
            0o644,
            "the link's target is untouched"
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
