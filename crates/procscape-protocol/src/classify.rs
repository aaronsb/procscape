//! The one region classifier (SPEC §3.1), shared so the collector and the viewer agree.

use crate::Perms;

/// What a region is for; drives its color. A new role goes into [`Role::ALL`] as well as
/// [`Role::index`]: tallies sized by `ALL` are indexed by `index`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Role {
    /// No read, write or execute permission.
    Guard,
    /// Kernel-provided pages (`[vdso]`, `[vvar]`, ...).
    Kernel,
    /// The main thread's stack; the kernel no longer names other threads' stacks.
    Stack,
    /// The `brk` heap.
    Heap,
    /// Shared memory.
    Shared,
    /// Executable.
    Code,
    /// Writable data.
    Writable,
    /// Read-only data.
    ReadOnly,
}

impl Role {
    /// Every role, in the order of SPEC §3.1.
    pub const ALL: [Self; 8] = [
        Self::Guard,
        Self::Kernel,
        Self::Stack,
        Self::Heap,
        Self::Shared,
        Self::Code,
        Self::Writable,
        Self::ReadOnly,
    ];

    /// Its position in [`Role::ALL`].
    #[must_use]
    pub fn index(self) -> usize {
        match self {
            Self::Guard => 0,
            Self::Kernel => 1,
            Self::Stack => 2,
            Self::Heap => 3,
            Self::Shared => 4,
            Self::Code => 5,
            Self::Writable => 6,
            Self::ReadOnly => 7,
        }
    }

    /// The role's color as sRGB bytes (SPEC §3.1).
    #[must_use]
    pub fn rgb(self) -> [u8; 3] {
        match self {
            Self::Guard => [0x0f, 0x1d, 0x26],
            Self::Kernel => [0x7a, 0x86, 0x96],
            Self::Stack => [0xab, 0x8a, 0xdd],
            Self::Heap => [0x6c, 0xda, 0x92],
            Self::Shared => [0xe8, 0xa6, 0x5a],
            Self::Code => [0x5d, 0xda, 0xd4],
            Self::Writable => [0x34, 0x7d, 0x91],
            Self::ReadOnly => [0x24, 0x4b, 0x5e],
        }
    }

    /// Short label for legends and tooltips.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Guard => "guard",
            Self::Kernel => "kernel",
            Self::Stack => "stack",
            Self::Heap => "heap",
            Self::Shared => "shared",
            Self::Code => "code",
            Self::Writable => "writable",
            Self::ReadOnly => "read-only",
        }
    }
}

/// What is mapped.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Object {
    /// A shared library.
    Library,
    /// Any other file.
    File,
    /// Anonymous memory a program named with `PR_SET_VMA_ANON_NAME`.
    NamedAnonymous,
    /// Any other bracketed kernel name.
    Pseudo,
    /// Anonymous memory with no name.
    Anonymous,
}

/// The classification of one region.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Class {
    /// Role, for color.
    pub role: Role,
    /// Object kind, for grouping and labels.
    pub object: Object,
    /// The path carries the kernel's ` (deleted)` suffix. The kernel adds it to every
    /// anonymous shared-memory name too (`memfd`, System V, `/dev/zero`), so see
    /// [`Class::unlinked_file`] for a file deleted under a running process.
    pub deleted: bool,
    /// A real file deleted since it was mapped: an upgrade under a running process, or a
    /// hidden binary. Never set for shared-memory and `memfd` names.
    pub unlinked_file: bool,
    /// A guard region of at least [`RESERVATION_BYTES`]: an address-space cage.
    pub reservation: bool,
}

/// Guard regions at least this large are flagged as reservations.
pub const RESERVATION_BYTES: u64 = 1 << 30;

const DELETED_SUFFIX: &str = " (deleted)";

/// The path with any ` (deleted)` suffix removed.
#[must_use]
pub fn object_path(path: &str) -> &str {
    path.strip_suffix(DELETED_SUFFIX).unwrap_or(path)
}

/// Whether a file name names a shared library: ending in `.so`, in `.so.` plus a version
/// (`libc.so.6`, not `ld.so.cache`), or in `.node` for native Node addons.
fn is_library(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    let extension = std::path::Path::new(name).extension();
    if matches!(
        extension.and_then(std::ffi::OsStr::to_str),
        Some("so" | "node")
    ) {
        return true;
    }
    name.match_indices(".so.").any(|(i, m)| {
        let version = &name[i + m.len()..];
        !version.is_empty() && version.chars().all(|c| c.is_ascii_digit() || c == '.')
    })
}

fn is_kernel_page(path: &str) -> bool {
    matches!(path, "[vdso]" | "[vvar]" | "[vvar_vclock]" | "[vsyscall]")
}

/// POSIX and System V shared memory; a private `memfd` (JIT code, for one) follows its perms.
fn is_shared_memory(path: &str) -> bool {
    path.starts_with("/dev/shm/") || path.starts_with("/SYSV")
}

/// Names the kernel gives memory that is not a file on disk, and always marks deleted:
/// `memfd`s, shared anonymous memory (`/dev/zero`, `/anon_hugepage`) and shared memory,
/// which programs routinely unlink once mapped.
fn is_memory_object(path: &str) -> bool {
    path.starts_with("/memfd:")
        || path == "/dev/zero"
        || path.starts_with("/anon_hugepage")
        || is_shared_memory(path)
}

/// Classifies a region from its permissions, path (empty if none) and size.
#[must_use]
pub fn classify(perms: Perms, path: &str, len: u64) -> Class {
    let deleted = path.ends_with(DELETED_SUFFIX);
    let path = object_path(path);
    let guard = !perms.read() && !perms.write() && !perms.exec();

    let role = if guard {
        Role::Guard
    } else if is_kernel_page(path) {
        Role::Kernel
    } else if path == "[stack]" {
        Role::Stack
    } else if path == "[heap]" {
        Role::Heap
    } else if perms.shared() || is_shared_memory(path) {
        Role::Shared
    } else if perms.exec() {
        Role::Code
    } else if perms.write() {
        Role::Writable
    } else {
        Role::ReadOnly
    };

    let object = if path.is_empty() {
        Object::Anonymous
    } else if path.starts_with("[anon:") || path.starts_with("[anon_shmem:") {
        Object::NamedAnonymous
    } else if path.starts_with('[') || path.starts_with("anon_inode:") {
        Object::Pseudo
    } else if is_library(path) {
        Object::Library
    } else {
        Object::File
    };

    Class {
        role,
        object,
        deleted,
        unlinked_file: deleted && !is_memory_object(path),
        reservation: guard && len >= RESERVATION_BYTES,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const R: u8 = Perms::READ;
    const W: u8 = Perms::WRITE;
    const X: u8 = Perms::EXEC;
    const S: u8 = Perms::SHARED;

    fn role(perms: u8, path: &str) -> Role {
        classify(Perms(perms), path, 4096).role
    }

    fn object(path: &str) -> Object {
        classify(Perms(R), path, 4096).object
    }

    #[test]
    fn should_assign_roles_in_rule_order() {
        assert_eq!(role(0, "/usr/lib/libc.so.6"), Role::Guard);
        assert_eq!(role(R | X, "[vdso]"), Role::Kernel);
        assert_eq!(role(R, "[vvar]"), Role::Kernel);
        assert_eq!(role(R | W, "[stack]"), Role::Stack);
        // The kernel stopped naming thread stacks in 2016; they read as writable.
        assert_eq!(role(R | W, "[stack:1234]"), Role::Writable);
        assert_eq!(role(R | W, "[heap]"), Role::Heap);
        assert_eq!(role(R | W | S, "/home/u/.cache/x.db"), Role::Shared);
        assert_eq!(
            role(R | W | S, "/memfd:wayland-shm (deleted)"),
            Role::Shared
        );
        assert_eq!(role(R | X, "/memfd:JITCode:QtQml (deleted)"), Role::Code);
        assert_eq!(role(R | W, "/dev/shm/pulse-shm-1"), Role::Shared);
        assert_eq!(role(R | W, "/SYSV00000000"), Role::Shared);
        assert_eq!(role(R | X, "/usr/bin/zsh"), Role::Code);
        assert_eq!(role(R | W, ""), Role::Writable);
        assert_eq!(role(R, "/usr/lib/locale/locale-archive"), Role::ReadOnly);
    }

    #[test]
    fn should_recognise_libraries_by_file_name() {
        for lib in [
            "/usr/lib/libc.so.6",
            "/usr/lib/libfoo.so",
            "/opt/x/libbar.so.1.2.3",
            "/usr/lib/ld-linux-x86-64.so.2",
            "/opt/discord/discord_voice.node",
            "/usr/lib/python3.14/lib-dynload/_pickle.cpython-314-x86_64-linux-gnu.so (deleted)",
        ] {
            assert_eq!(object(lib), Object::Library, "{lib}");
        }
        for not_lib in [
            "/etc/ld.so.cache",
            "/run/user/1000/x.socket",
            "/usr/share/foo.sock",
            "/data/also.sources",
            "/usr/lib.so.d/conf",
        ] {
            assert_eq!(object(not_lib), Object::File, "{not_lib}");
        }
    }

    #[test]
    fn should_name_objects() {
        assert_eq!(object(""), Object::Anonymous);
        assert_eq!(object("[anon:v8]"), Object::NamedAnonymous);
        assert_eq!(object("[anon_shmem:shared]"), Object::NamedAnonymous);
        assert_eq!(object("[heap]"), Object::Pseudo);
        assert_eq!(object("anon_inode:[io_uring]"), Object::Pseudo);
        assert_eq!(object("/usr/share/fonts/x.ttf"), Object::File);
    }

    #[test]
    fn should_flag_deleted_files_and_strip_the_suffix() {
        let class = classify(Perms(R | X), "/usr/lib/libgone.so.1 (deleted)", 4096);
        assert!(class.deleted);
        assert_eq!(class.object, Object::Library);
        assert_eq!(object_path("/tmp/x (deleted)"), "/tmp/x");
    }

    #[test]
    fn should_flag_only_large_guard_regions_as_reservations() {
        assert!(classify(Perms(0), "", RESERVATION_BYTES).reservation);
        assert!(!classify(Perms(0), "", RESERVATION_BYTES - 1).reservation);
        assert!(!classify(Perms(R | W), "", RESERVATION_BYTES * 4).reservation);
    }

    #[test]
    fn should_index_each_role_at_its_place_in_all() {
        for (i, role) in Role::ALL.iter().enumerate() {
            assert_eq!(role.index(), i, "{role:?}");
        }
    }

    #[test]
    fn should_call_only_real_files_unlinked() {
        let unlinked = |perms: u8, path: &str| classify(Perms(perms), path, 4096).unlinked_file;
        assert!(unlinked(R | X, "/usr/lib/libssl.so.3 (deleted)"));
        assert!(unlinked(R, "/home/u/.cache/blob (deleted)"));
        for memory in [
            "/memfd:wayland-shm (deleted)",
            "/memfd:jit-cache (deleted)",
            "/SYSV00000000 (deleted)",
            "/dev/zero (deleted)",
            "/anon_hugepage (deleted)",
            "/dev/shm/.org.chromium.Chromium.abc (deleted)",
        ] {
            assert!(!unlinked(R | W | Perms::SHARED, memory), "{memory}");
            assert!(
                classify(Perms(R | W), memory, 4096).deleted,
                "{memory} keeps the suffix flag"
            );
        }
        assert!(!unlinked(R, "/usr/lib/libssl.so.3"));
    }
}
