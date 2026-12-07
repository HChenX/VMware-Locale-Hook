//! Minimal PE header inspection.
//!
//! VMware ships a 32-bit `vmware.exe` (Workstation 25H2) next to 64-bit helper
//! executables in `x64\`. A process can only inject a DLL of its own
//! architecture, so the launcher has to know which runtime to start. Reading the
//! `Machine` field of the COFF header is enough and needs no Windows API.

use std::path::Path;

const IMAGE_FILE_MACHINE_I386: u16 = 0x014c;
const IMAGE_FILE_MACHINE_AMD64: u16 = 0x8664;
const IMAGE_FILE_MACHINE_ARM64: u16 = 0xaa64;
const DOS_SIGNATURE: &[u8] = b"MZ";
const NT_SIGNATURE: &[u8] = b"PE\0\0";

/// Architecture of a PE image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bitness {
    X86,
    X64,
    Arm64,
    /// A valid PE image with a machine type this build does not know.
    Other(u16),
}

impl Bitness {
    pub fn from_machine(machine: u16) -> Self {
        match machine {
            IMAGE_FILE_MACHINE_I386 => Bitness::X86,
            IMAGE_FILE_MACHINE_AMD64 => Bitness::X64,
            IMAGE_FILE_MACHINE_ARM64 => Bitness::Arm64,
            other => Bitness::Other(other),
        }
    }

    /// Pointer width in bits, when the architecture is known.
    pub fn pointer_width(self) -> Option<u32> {
        match self {
            Bitness::X86 => Some(32),
            Bitness::X64 | Bitness::Arm64 => Some(64),
            Bitness::Other(_) => None,
        }
    }
}

/// Read the machine type from the start of a PE image.
pub fn machine_from_bytes(bytes: &[u8]) -> Option<Bitness> {
    if bytes.len() < 0x40 || !bytes.starts_with(DOS_SIGNATURE) {
        return None;
    }
    let nt_offset = u32::from_le_bytes(bytes.get(0x3c..0x40)?.try_into().ok()?) as usize;
    if !bytes.get(nt_offset..)?.starts_with(NT_SIGNATURE) {
        return None;
    }
    let machine = u16::from_le_bytes(bytes.get(nt_offset + 4..nt_offset + 6)?.try_into().ok()?);
    Some(Bitness::from_machine(machine))
}

/// Architecture of a PE file on disk.
///
/// Only the headers are read; the file may be large.
pub fn read(path: &Path) -> Option<Bitness> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut header = [0u8; 1024];
    let length = std::io::Read::read(&mut file, &mut header).ok()?;
    machine_from_bytes(&header[..length])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(machine: u16) -> Vec<u8> {
        let mut bytes = vec![0u8; 0x200];
        bytes[0..2].copy_from_slice(DOS_SIGNATURE);
        bytes[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        bytes[0x80..0x84].copy_from_slice(NT_SIGNATURE);
        bytes[0x84..0x86].copy_from_slice(&machine.to_le_bytes());
        bytes
    }

    #[test]
    fn detects_known_machines() {
        assert_eq!(machine_from_bytes(&image(0x014c)), Some(Bitness::X86));
        assert_eq!(machine_from_bytes(&image(0x8664)), Some(Bitness::X64));
        assert_eq!(machine_from_bytes(&image(0xaa64)), Some(Bitness::Arm64));
        assert_eq!(
            machine_from_bytes(&image(0x5064)),
            Some(Bitness::Other(0x5064))
        );
    }

    #[test]
    fn rejects_non_pe_and_truncated_input() {
        assert_eq!(machine_from_bytes(b"MZ"), None);
        assert_eq!(machine_from_bytes(b"not a pe file at all"), None);
        let mut broken = image(0x8664);
        broken[0x80..0x84].copy_from_slice(b"XX\0\0");
        assert_eq!(machine_from_bytes(&broken), None);
    }

    #[test]
    fn maps_pointer_width() {
        assert_eq!(Bitness::X86.pointer_width(), Some(32));
        assert_eq!(Bitness::X64.pointer_width(), Some(64));
        assert_eq!(Bitness::Other(1).pointer_width(), None);
    }
}
