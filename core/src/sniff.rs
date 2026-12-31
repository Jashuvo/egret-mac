//! What a large file is, going by its first bytes and not by its name.
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Is {
    /// The disk of a virtual machine, a container tool or an emulator.
    VmDisk,
    MacImage,
    Installer,
    Archive,
    Video,
    Sound,
    Picture,
    Model,
    Database,
    IosImage,
    Memory,
    Unknown,
}

impl Is {
    pub fn words(self) -> &'static str {
        match self {
            Is::VmDisk => "the disk of a virtual machine or emulator",
            Is::MacImage => "a disk image",
            Is::Installer => "an installer",
            Is::Archive => "an archive",
            Is::Video => "a video",
            Is::Sound => "a sound file",
            Is::Picture => "a picture",
            Is::Model => "an AI model",
            Is::Database => "a database",
            Is::IosImage => "an iPhone or iPad system file",
            Is::Memory => "a copy of a machine's memory",
            Is::Unknown => "a file of a kind I don't know",
        }
    }
}

/// The start and the end of a file, enough to know it by.
pub fn peek(p: &Path) -> Option<(Vec<u8>, Vec<u8>)> {
    let mut f = File::open(p).ok()?;
    let len = f.metadata().ok()?.len();
    let mut head = vec![];
    (&mut f).take(66 * 1024).read_to_end(&mut head).ok()?;
    let mut tail = vec![];
    f.seek(SeekFrom::Start(len.saturating_sub(512))).ok()?;
    f.take(512).read_to_end(&mut tail).ok()?;
    Some((head, tail))
}

pub fn sniff(head: &[u8], tail: &[u8], name: &str) -> Is {
    let at = |o: usize, m: &[u8]| head.get(o..o + m.len()) == Some(m);
    let ext = name.rsplit_once('.').map(|x| x.1.to_lowercase()).unwrap_or_default();
    let ext = ext.as_str();
    // Disks of virtual machines, in every wrapping.
    if at(0, b"QFI\xfb") || at(0, b"KDMV") || at(0, b"COWD") || at(0, b"# Disk DescriptorFile") || at(0, b"vhdxfile") || at(0, b"conectix") || at(64, &[0x7f, 0x10, 0xda, 0xbe]) || at(0, b"<<< ") && at(4, b"Oracle VM VirtualBox") {
        return Is::VmDisk;
    }
    if tail.starts_with(b"koly") || (at(0, b"encrcdsa") || at(0, b"cdsaencr")) && ext != "img" {
        return Is::MacImage;
    }
    if at(0, b"xar!") || ext == "pkg" || ext == "mpkg" || ext == "xip" {
        return Is::Installer;
    }
    if at(0, b"GGUF") || ["safetensors", "gguf", "ggml", "onnx", "ckpt", "pth", "mlmodelc"].contains(&ext) || (ext == "bin" && at(0, b"lmgg")) {
        return Is::Model;
    }
    if at(4, b"ftyp") {
        return if ["m4a", "m4b"].contains(&ext) || at(8, b"M4A") {
            Is::Sound
        } else if at(8, b"heic") || at(8, b"mif1") || at(8, b"avif") {
            Is::Picture
        } else {
            Is::Video
        };
    }
    if at(0, &[0x1a, 0x45, 0xdf, 0xa3]) || (at(0, b"RIFF") && at(8, b"AVI ")) || at(4, b"moov") || at(4, b"mdat") || at(4, b"wide") {
        return Is::Video;
    }
    if (at(0, b"RIFF") && at(8, b"WAVE")) || at(0, b"FORM") || at(0, b"fLaC") || at(0, b"ID3") || at(0, b"caff") || at(0, b"OggS") {
        return Is::Sound;
    }
    if at(0, b"\x89PNG") || at(0, &[0xff, 0xd8, 0xff]) || at(0, b"8BPS") || at(0, b"II*\0") || at(0, b"MM\0*") {
        return Is::Picture;
    }
    if at(0, b"SQLite format 3") {
        return Is::Database;
    }
    if at(0, b"PK\x03\x04") {
        return match ext {
            "ipsw" => Is::IosImage,
            "pt" | "npz" => Is::Model,
            _ => Is::Archive,
        };
    }
    if at(0, &[0x1f, 0x8b]) || at(0, b"BZh") || at(0, &[0xfd, b'7', b'z', b'X', b'Z']) || at(0, b"7z\xbc\xaf") || at(0, b"Rar!") || at(0, &[0x28, 0xb5, 0x2f, 0xfd]) || at(257, b"ustar") || at(0, b"AA01") || at(0, b"pbze") {
        return Is::Archive;
    }
    if at(0, b"QEVM") || ext == "vmem" || ext == "vmss" || name == "ram.bin" || name == "ram.img" {
        return Is::Memory;
    }
    // A bare disk: a table of parts, or straight away a Linux file system. Before that, whole-disk pictures.
    if at(0x8001, b"CD001") || ["iso", "cdr"].contains(&ext) {
        return Is::MacImage;
    }
    let linux = at(0x438, &[0x53, 0xef]) || at(0, b"XFSB") || at(0x10040, b"_BHRfS_M") || at(1024, &[0x10, 0x20, 0xf5, 0xf2]);
    if linux || at(512, b"EFI PART") || at(32, b"NXSB") || (at(510, &[0x55, 0xaa]) && head.get(446).is_some_and(|b| *b == 0 || *b == 0x80)) {
        return Is::VmDisk;
    }
    if ["raw", "img", "qcow2", "vmdk", "vdi", "vhd", "hdd", "sparseimage", "sparsebundle"].contains(&ext) && !at(0, b"II") {
        return if ext.starts_with("sparse") { Is::MacImage } else { Is::VmDisk };
    }
    if ext == "dmg" {
        return Is::MacImage;
    }
    Is::Unknown
}

pub fn look(p: &Path, name: &str) -> Is {
    match peek(p) {
        Some((h, t)) => sniff(&h, &t, name),
        None => sniff(&[], &[], name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn with(at: usize, m: &[u8]) -> Vec<u8> {
        let mut v = vec![0; 66 * 1024];
        v[at..at + m.len()].copy_from_slice(m);
        v
    }
    #[test]
    fn disks_by_any_name() {
        for (at, m) in [(0, &b"QFI\xfb"[..]), (0, b"KDMV"), (0x438, &[0x53, 0xef]), (512, b"EFI PART"), (64, &[0x7f, 0x10, 0xda, 0xbe]), (0x10040, b"_BHRfS_M")] {
            assert_eq!(sniff(&with(at, m), &[], "holiday photos.doc"), Is::VmDisk);
        }
        let mut mbr = with(510, &[0x55, 0xaa]);
        mbr[446] = 0x80;
        assert_eq!(sniff(&mbr, &[], "Docker.raw"), Is::VmDisk);
        // Still empty at the start: the name decides.
        assert_eq!(sniff(&with(0, b"\0"), &[], "Docker.raw"), Is::VmDisk);
    }
    #[test]
    fn others() {
        assert_eq!(sniff(&with(0, b"anything"), b"koly\0\0", "x.dmg"), Is::MacImage);
        assert_eq!(sniff(&with(4, b"ftypisom"), &[], "clip.mp4"), Is::Video);
        assert_eq!(sniff(&with(4, b"ftypM4A "), &[], "song.m4a"), Is::Sound);
        assert_eq!(sniff(&with(0, b"GGUF"), &[], "sha256-abc"), Is::Model);
        assert_eq!(sniff(&with(0, b"PK\x03\x04"), &[], "a.ipsw"), Is::IosImage);
        assert_eq!(sniff(&with(0, b"SQLite format 3\0"), &[], "x"), Is::Database);
        assert_eq!(sniff(&with(0, b"II*\0"), &[], "photo.raw"), Is::Picture);
        assert_eq!(sniff(&[], &[], ""), Is::Unknown);
        assert_eq!(sniff(&with(0, b"hello"), &[], "notes"), Is::Unknown);
    }
}
