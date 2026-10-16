//! The host's firmware, read once at start (ADR-305 §11).
//!
//! Every file read here is world-readable: the DMI table's `bios_vendor`, `bios_version`,
//! `bios_date` and `board_name`; a listing of `/sys/firmware/efi/efivars`, counted and never
//! opened; the TPM's `tpm_version_major`; the `microcode` lines of `/proc/cpuinfo`; each DRM
//! card's `device/vbios_version`; and each NVMe controller's `firmware_rev`. Serial numbers,
//! UUIDs and asset tags are never read, though an NVMe controller's `serial` is world-readable;
//! nor is any variable's contents. A file or directory whose mode would not let every user read
//! it is refused, whatever this process's privilege: a privileged collector must not send
//! anything the user could not read without privilege (ADR-401), so the firmware can go out in
//! every mode, `--conceal` included. A host without DMI, EFI, a TPM or any of the devices reads
//! as having none: nothing here fails the collector.
//!
//! The firmware cannot change while the host runs, short of a firmware update or a hot-plugged
//! device, so it is read once and sent in every snapshot.

use std::{
    fs::{self, File, ReadDir},
    os::unix::fs::MetadataExt,
    path::Path,
    time::{Duration, Instant},
};

use procscape_protocol::{
    DeviceFirmware, Efi, Firmware, SystemFirmware,
    firmware::{MAX_DEVICES, clean},
};

use crate::procfs::read_file;

/// The most bytes read from one `/sys` attribute: a page, which no attribute exceeds.
const ATTRIBUTE_LIMIT: usize = 4096;
/// The most bytes read from `/proc/cpuinfo`: about 1.5 KiB a CPU, so room for thousands.
const CPUINFO_LIMIT: usize = 8 << 20;
/// The mode bits that let every user read a file.
const WORLD_READ: u32 = 0o004;
/// The mode bits that let every user list a directory.
const WORLD_LIST: u32 = 0o005;

/// What reading the firmware cost, for `--dump`.
#[derive(Clone, Copy, Debug, Default)]
pub struct ReadCost {
    /// Wall time of the whole read.
    pub elapsed: Duration,
    /// Files opened and directories listed.
    pub reads: usize,
}

/// Reads the firmware of this host from `/sys` and `/proc`.
pub fn read() -> (Firmware, ReadCost) {
    read_from(Path::new("/sys"), Path::new("/proc"))
}

/// Reads the firmware from a `/sys` tree at `sys` and a `/proc` tree at `proc`.
pub fn read_from(sys: &Path, proc: &Path) -> (Firmware, ReadCost) {
    let started = Instant::now();
    let mut reader = Reader {
        buf: Vec::new(),
        reads: 0,
    };
    let firmware = Firmware {
        system: reader.system(&sys.join("class/dmi/id")),
        efi: reader.efi(&sys.join("firmware/efi")),
        tpm: reader
            .attribute(&sys.join("class/tpm/tpm0/tpm_version_major"))
            .and_then(|v| v.parse().ok()),
        microcode: reader.microcode(&proc.join("cpuinfo")),
        gpus: reader.devices(&sys.join("class/drm"), "card", "device/vbios_version"),
        disks: reader.devices(&sys.join("class/nvme"), "nvme", "firmware_rev"),
    };
    let cost = ReadCost {
        elapsed: started.elapsed(),
        reads: reader.reads,
    };
    (firmware, cost)
}

/// Reads files through one buffer, counting them.
struct Reader {
    buf: Vec<u8>,
    reads: usize,
}

impl Reader {
    /// The text of a file, cut at `limit` bytes, or `None` when it cannot be read or not every
    /// user may read it.
    fn text(&mut self, path: &Path, limit: usize) -> Option<String> {
        self.reads += 1;
        let file = File::open(path).ok()?;
        // Checked on the descriptor read from, so privilege never widens what is sent.
        if file.metadata().ok()?.mode() & WORLD_READ != WORLD_READ {
            return None;
        }
        read_file(file, &mut self.buf, limit).ok()?;
        Some(String::from_utf8_lossy(&self.buf).into_owned())
    }

    /// A directory's entries, or `None` when it cannot be listed or not every user may list it.
    fn listing(&mut self, dir: &Path) -> Option<ReadDir> {
        self.reads += 1;
        if fs::metadata(dir).ok()?.mode() & WORLD_LIST != WORLD_LIST {
            return None;
        }
        fs::read_dir(dir).ok()
    }

    /// A `/sys` attribute made fit to send, or `None` when it cannot be read or is blank.
    fn attribute(&mut self, path: &Path) -> Option<String> {
        let text = clean(&self.text(path, ATTRIBUTE_LIMIT)?);
        (!text.is_empty()).then_some(text)
    }

    /// The system firmware's identity, when the host has a DMI table.
    fn system(&mut self, dmi: &Path) -> Option<SystemFirmware> {
        if !dmi.is_dir() {
            return None;
        }
        let mut field = |name: &str| self.attribute(&dmi.join(name)).unwrap_or_default();
        let system = SystemFirmware {
            vendor: field("bios_vendor"),
            version: field("bios_version"),
            date: field("bios_date"),
            board: field("board_name"),
        };
        (system != SystemFirmware::default()).then_some(system)
    }

    /// The EFI variables: their count when `efivarfs` lists them. An EFI host always holds
    /// some (its boot entries at least), so an empty listing is an unmounted `efivarfs`.
    fn efi(&mut self, efi: &Path) -> Efi {
        if !efi.is_dir() {
            return Efi::Absent;
        }
        let Some(listing) = self.listing(&efi.join("efivars")) else {
            return Efi::Unlisted;
        };
        let count = listing.flatten().count();
        match u32::try_from(count) {
            Ok(0) => Efi::Unlisted,
            Ok(n) => Efi::Variables(n),
            Err(_) => Efi::Variables(u32::MAX),
        }
    }

    /// The distinct microcode revisions `cpuinfo` gives, in the order first met.
    fn microcode(&mut self, cpuinfo: &Path) -> Vec<String> {
        let Some(text) = self.text(cpuinfo, CPUINFO_LIMIT) else {
            return Vec::new();
        };
        let mut revisions: Vec<String> = Vec::new();
        for line in text.lines() {
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            if key.trim() != "microcode" {
                continue;
            }
            let value = clean(value);
            if !value.is_empty() && !revisions.contains(&value) {
                revisions.push(value);
                if revisions.len() == MAX_DEVICES {
                    break;
                }
            }
        }
        revisions
    }

    /// Each device in the class directory `class` named `prefix` and a number, in number
    /// order, whose attribute `attribute` holds a revision; at most [`MAX_DEVICES`].
    fn devices(&mut self, class: &Path, prefix: &str, attribute: &str) -> Vec<DeviceFirmware> {
        let Some(listing) = self.listing(class) else {
            return Vec::new();
        };
        let mut numbered: Vec<(u32, String)> = listing
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                let n = name.strip_prefix(prefix)?.parse().ok()?;
                Some((n, name))
            })
            .collect();
        numbered.sort_unstable();
        numbered
            .into_iter()
            .filter_map(|(_, name)| {
                let version = self.attribute(&class.join(&name).join(attribute))?;
                Some(DeviceFirmware { name, version })
            })
            .take(MAX_DEVICES)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::{fmt::Write as _, path::PathBuf};

    use super::*;

    /// A scratch tree that removes itself.
    struct Tree(PathBuf);

    impl Tree {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("procscape-firmware-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn file(&self, path: &str, text: &str) -> &Self {
            let path = self.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
            self
        }

        fn dir(&self, path: &str) -> &Self {
            fs::create_dir_all(self.0.join(path)).unwrap();
            self
        }

        fn read(&self) -> Firmware {
            self.read_counted().0
        }

        fn read_counted(&self) -> (Firmware, ReadCost) {
            read_from(&self.0.join("sys"), &self.0.join("proc"))
        }

        fn mode(&self, path: &str, mode: u32) -> &Self {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(self.0.join(path), fs::Permissions::from_mode(mode)).unwrap();
            self
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const CPUINFO: &str = "processor\t: 0\nvendor_id\t: AuthenticAMD\nmicrocode\t: 0xb404035\n\n\
                           processor\t: 1\nmicrocode\t: 0xb404035\n\n\
                           processor\t: 2\nmicrocode\t: 0xb404032\n";

    #[test]
    fn should_read_a_desktops_firmware_and_never_its_serials() {
        let tree = Tree::new("desktop");
        tree.file(
            "sys/class/dmi/id/bios_vendor",
            "American Megatrends International, LLC.\n",
        )
        .file("sys/class/dmi/id/bios_version", "2.A91\n")
        .file("sys/class/dmi/id/bios_date", "09/09/2025\n")
        .file(
            "sys/class/dmi/id/board_name",
            "MAG X870E TOMAHAWK WIFI (MS-7E59)\n",
        )
        .file("sys/class/dmi/id/board_serial", "SERIAL-NEVER-READ\n")
        .file("sys/class/dmi/id/product_uuid", "UUID-NEVER-READ\n")
        .file("sys/firmware/efi/efivars/Boot0000-8be4df61", "")
        .file("sys/firmware/efi/efivars/BootOrder-8be4df61", "")
        .file("sys/firmware/efi/efivars/Timeout-8be4df61", "")
        .file("sys/class/tpm/tpm0/tpm_version_major", "2\n")
        .file("proc/cpuinfo", CPUINFO)
        .file(
            "sys/class/drm/card1/device/vbios_version",
            "113-D70201-810009\n",
        )
        .file(
            "sys/class/drm/card0/device/vbios_version",
            "102-RAPHAEL-008\n",
        )
        .file(
            "sys/class/drm/card1-DP-1/device/vbios_version",
            "a connector\n",
        )
        .dir("sys/class/drm/renderD128")
        .file("sys/class/nvme/nvme10/firmware_rev", "5B2QGXA7\n")
        .file("sys/class/nvme/nvme2/firmware_rev", "0B2QNXH7  \n")
        .file("sys/class/nvme/nvme2/serial", "SERIAL-NEVER-READ\n");
        let (firmware, cost) = tree.read_counted();
        // Four DMI fields, the EFI listing, the TPM, cpuinfo, the DRM listing and two VBIOS,
        // the NVMe listing and two revisions: an open of anything else, a serial included,
        // fails here even if its value were dropped.
        assert_eq!(cost.reads, 13);
        let device = |name: &str, version: &str| DeviceFirmware {
            name: name.into(),
            version: version.into(),
        };
        assert_eq!(
            firmware,
            Firmware {
                system: Some(SystemFirmware {
                    vendor: "American Megatrends International, LLC.".into(),
                    version: "2.A91".into(),
                    date: "09/09/2025".into(),
                    board: "MAG X870E TOMAHAWK WIFI (MS-7E59)".into(),
                }),
                efi: Efi::Variables(3),
                tpm: Some(2),
                microcode: vec!["0xb404035".into(), "0xb404032".into()],
                gpus: vec![
                    device("card0", "102-RAPHAEL-008"),
                    device("card1", "113-D70201-810009")
                ],
                disks: vec![device("nvme2", "0B2QNXH7"), device("nvme10", "5B2QGXA7")],
            }
        );
        let sent = format!("{firmware:?}");
        assert!(!sent.contains("NEVER-READ"), "{sent}");
    }

    #[test]
    fn should_read_a_host_without_dmi_efi_tpm_or_devices_as_having_none() {
        let tree = Tree::new("bare");
        tree.dir("sys").dir("proc");
        assert!(tree.read().is_empty());
    }

    #[test]
    fn should_tell_an_unlisted_efivarfs_from_a_host_without_efi() {
        let tree = Tree::new("efi");
        tree.dir("sys/firmware/efi/efivars");
        assert_eq!(tree.read().efi, Efi::Unlisted, "efivarfs not mounted");
        let tree = Tree::new("efi-gone");
        tree.dir("sys/firmware/efi");
        assert_eq!(tree.read().efi, Efi::Unlisted, "no efivars directory");
    }

    #[test]
    fn should_leave_out_devices_without_firmware_and_a_tpm_of_no_version() {
        let tree = Tree::new("partial");
        tree.dir("sys/class/drm/card0/device")
            .file("sys/class/drm/card1/device/vbios_version", "\n")
            .file("sys/class/tpm/tpm0/tpm_version_major", "two\n")
            .file("sys/class/dmi/id/bios_vendor", "SeaBIOS\n")
            .file("proc/cpuinfo", "processor\t: 0\nmodel name\t: virtual\n");
        let firmware = tree.read();
        assert!(firmware.gpus.is_empty());
        assert_eq!(firmware.tpm, None);
        assert!(firmware.microcode.is_empty());
        let system = firmware.system.unwrap();
        assert_eq!(
            (system.vendor.as_str(), system.version.as_str()),
            ("SeaBIOS", "")
        );
    }

    #[test]
    fn should_refuse_what_not_every_user_may_read() {
        let tree = Tree::new("modes");
        tree.file("sys/class/dmi/id/bios_vendor", "Vendor\n")
            .file("sys/class/dmi/id/bios_version", "ROOT-ONLY\n")
            .mode("sys/class/dmi/id/bios_version", 0o400)
            .file("sys/firmware/efi/efivars/Boot0000-8be4df61", "")
            .mode("sys/firmware/efi/efivars", 0o700)
            .file("sys/class/tpm/tpm0/tpm_version_major", "2\n")
            .mode("sys/class/tpm/tpm0/tpm_version_major", 0o440)
            .file("sys/class/nvme/nvme0/firmware_rev", "1.0\n")
            .mode("sys/class/nvme", 0o750);
        let firmware = tree.read();
        let system = firmware.system.unwrap();
        assert_eq!(
            (system.vendor.as_str(), system.version.as_str()),
            ("Vendor", "")
        );
        assert_eq!(firmware.efi, Efi::Unlisted);
        assert_eq!(firmware.tpm, None);
        assert!(firmware.disks.is_empty());
        tree.mode("sys/firmware/efi/efivars", 0o755)
            .mode("sys/class/nvme", 0o755);
    }

    #[test]
    fn should_bound_what_it_sends() {
        let tree = Tree::new("many");
        for n in 0..(MAX_DEVICES + 4) {
            tree.file(&format!("sys/class/nvme/nvme{n}/firmware_rev"), "1.0\n");
        }
        let mut cpus = String::new();
        for n in 0..(MAX_DEVICES + 4) {
            writeln!(cpus, "processor\t: {n}\nmicrocode\t: 0x{n:x}\n").unwrap();
        }
        tree.file("proc/cpuinfo", &cpus);
        let firmware = tree.read();
        assert_eq!(firmware.disks.len(), MAX_DEVICES);
        assert_eq!(firmware.microcode.len(), MAX_DEVICES);
    }

    /// The read this host makes, as `--dump` reports it: whatever it holds, it never fails
    /// and stays cheap.
    #[test]
    fn should_read_this_host_quickly() {
        let (_, cost) = read();
        assert!(cost.elapsed < Duration::from_secs(1), "{cost:?}");
    }
}
