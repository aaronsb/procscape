//! Process categories from SPEC §6: ordered name rules, first match wins.
//!
//! A first pass built from the spec's examples; milestone 5 refines the rule set.

/// Category indices, in the order of SPEC §6 and [`crate::palette::CATEGORIES`].
pub const GRAPHICS: usize = 0;
const STORAGE: usize = 1;
const MEMORY: usize = 2;
const NETWORK: usize = 3;
const DEVICES: usize = 4;
const SECURITY: usize = 5;
const MESSAGE_BUS: usize = 6;
const MEDIA: usize = 7;
/// Kernel workers and other kernel-core threads.
pub const KERNEL_CORE: usize = 8;
const SERVICES: usize = 9;
const SHELL_DEV: usize = 10;
const APPS: usize = 11;
/// Anything unmatched.
pub const OTHER: usize = 12;

/// Name prefixes per category, checked in order.
const RULES: &[(usize, &[&str])] = &[
    (
        GRAPHICS,
        &[
            "ttm",
            "sdma",
            "gfx",
            "vcn",
            "crtc",
            "amdgpu",
            "kwin",
            "xwayland",
            "plasmashell",
            "sddm",
            "gnome-shell",
            "mutter",
            "xorg",
        ],
    ),
    (
        STORAGE,
        &[
            "kblockd",
            "btrfs",
            "scsi_eh",
            "nvme",
            "writeback",
            "udisksd",
            "baloo",
            "fuse",
            "postgres",
            "jbd2",
            "ext4",
            "xfs",
            "loop",
            "dm_",
            "kdmflush",
        ],
    ),
    (
        MEMORY,
        &[
            "mm_percpu_wq",
            "kswapd",
            "kcompactd",
            "khugepaged",
            "ksmd",
            "zswap",
            "oom_reaper",
        ],
    ),
    (
        NETWORK,
        &[
            "netns",
            "ipv6_addrconf",
            "iwlwifi",
            "cfg80211",
            "networkmanager",
            "sshd",
            "avahi",
            "wpa_supplicant",
            "dhcpcd",
            "systemd-resolve",
            "tailscale",
        ],
    ),
    (
        DEVICES,
        &[
            "irq/",
            "acpi",
            "amd-vi",
            "hci",
            "tpm",
            "udevd",
            "systemd-udevd",
            "upowerd",
            "bluetoothd",
            "upsd",
            "usb",
            "card",
        ],
    ),
    (
        SECURITY,
        &[
            "kauditd",
            "gpg-agent",
            "kwalletd",
            "ksecretd",
            "polkit",
            "ssh-agent",
            "keyring",
        ],
    ),
    (MESSAGE_BUS, &["dbus", "at-spi", "xdg-", "dconf"]),
    (MEDIA, &["pipewire", "wireplumber", "pulseaudio", "spotify"]),
    (
        KERNEL_CORE,
        &[
            "kworker",
            "migration",
            "ksoftirqd",
            "cpuhp",
            "rcu",
            "idle_inject",
            "kthreadd",
            "watchdog",
            "kthread",
            "ksys",
        ],
    ),
    (
        SERVICES,
        &[
            "systemd",
            "containerd",
            "dockerd",
            "cron",
            "agetty",
            "init",
            "rtkit",
            "colord",
        ],
    ),
    (
        SHELL_DEV,
        &[
            "zsh", "bash", "fish", "tmux", "node", "npm", "python", "make", "cargo", "rustc",
            "claude", "nvim", "vim", "git", "ssh",
        ],
    ),
    (
        APPS,
        &[
            "chrome", "firefox", "steam", "discord", "slack", "dolphin", "konsole", "code",
            "electron", "spotify",
        ],
    ),
];

/// The category of a process name.
pub fn of(name: &str) -> usize {
    let name = name.to_ascii_lowercase();
    RULES
        .iter()
        .find(|(_, prefixes)| prefixes.iter().any(|p| name.starts_with(p)))
        .map_or(OTHER, |(category, _)| *category)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_classify_examples_from_the_spec() {
        assert_eq!(of("kworker/3:1-mm_percpu_wq"), KERNEL_CORE);
        assert_eq!(of("kwin_wayland"), GRAPHICS);
        assert_eq!(of("Xwayland"), GRAPHICS);
        assert_eq!(of("btrfs-cleaner"), STORAGE);
        assert_eq!(of("kswapd0"), MEMORY);
        assert_eq!(of("NetworkManager"), NETWORK);
        assert_eq!(of("irq/42-nvme0q1"), DEVICES);
        assert_eq!(of("gpg-agent"), SECURITY);
        assert_eq!(of("dbus-broker"), MESSAGE_BUS);
        assert_eq!(of("wireplumber"), MEDIA);
        assert_eq!(of("systemd-journald"), SERVICES);
        assert_eq!(of("zsh"), SHELL_DEV);
        assert_eq!(of("chrome"), APPS);
        assert_eq!(of("mystery-daemon"), OTHER);
    }
}
