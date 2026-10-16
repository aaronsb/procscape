//! The demo's synthetic firmware (ADR-305 §11): every piece a desktop's firmware shows, so
//! bedrock draws each kind of tablet and the TPM's cube without a collector. Every value is
//! made up.

use procscape_protocol::{DeviceFirmware, Efi, Firmware, SystemFirmware};

/// A desktop's firmware: a DMI table, EFI variables, a TPM 2, microcode, one GPU and two NVMe
/// controllers.
pub(crate) fn firmware() -> Firmware {
    let device = |name: &str, version: &str| DeviceFirmware {
        name: name.to_owned(),
        version: version.to_owned(),
    };
    Firmware {
        system: Some(SystemFirmware {
            vendor: "Demo Firmware Inc.".to_owned(),
            version: "1.07".to_owned(),
            date: "03/14/2026".to_owned(),
            board: "DEMO-BOARD X1".to_owned(),
        }),
        efi: Efi::Variables(87),
        tpm: Some(2),
        microcode: vec!["0xa20120e".to_owned()],
        gpus: vec![device("card0", "113-DEMO-001")],
        disks: vec![device("nvme0", "DEMO1R01"), device("nvme1", "DEMO2R04")],
    }
}
