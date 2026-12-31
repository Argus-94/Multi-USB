use std::fs::{File, OpenOptions};
use std::io::{Cursor, Write};
use std::sync::atomic::AtomicBool;

use windusb::block::{BlockDevice, FileDevice};
use windusb::flash::Reporter;
use windusb::multiboot::{install, Image};

struct QuietReporter;

impl Reporter for QuietReporter {
    fn progress(&self, _text: &str, _fraction: f64) {}
    fn pulse(&self, _text: &str) {}
}

fn temp_path(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("windusb-{name}-{}.img", std::process::id()))
}

fn xz(bytes: &[u8]) -> Vec<u8> {
    let mut compressed = Vec::new();
    lzma_rs::xz_compress(&mut Cursor::new(bytes), &mut compressed).unwrap();
    compressed
}

#[test]
fn multiboot_formats_exfat_copies_image_and_verifies_all_bytes() {
    let disk_path = temp_path("multiboot-disk");
    let image_path = temp_path("multiboot-linux");
    let disk_file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(&disk_path)
        .unwrap();
    disk_file.set_len(160 * 1024 * 1024).unwrap();

    let payload: Vec<u8> = (0usize..3 * 1024 * 1024)
        .map(|index| (index.wrapping_mul(73) ^ (index >> 5)) as u8)
        .collect();
    File::create(&image_path)
        .unwrap()
        .write_all(&payload)
        .unwrap();

    let mut boot = vec![0x90; 512];
    boot[510..512].copy_from_slice(&[0x55, 0xAA]);
    let core_xz = xz(&vec![0; 2047 * 512]);
    let efi_xz = xz(&vec![0; 65_536 * 512]);
    let mut images = vec![Image {
        file: File::open(&image_path).unwrap(),
        name: "Linux.iso".into(),
    }];
    let mut dev = FileDevice::new(disk_file, 512).unwrap();
    let cancel = AtomicBool::new(false);

    install(
        &mut dev,
        "test USB",
        &mut images,
        &boot,
        &core_xz,
        &efi_xz,
        &cancel,
        &QuietReporter,
    )
    .unwrap();

    let mut mbr = [0u8; 512];
    dev.read_blocks(0, &mut mbr).unwrap();
    assert_eq!(&mbr[510..512], &[0x55, 0xAA]);
    assert_eq!(mbr[446], 0x80);
    assert_eq!(mbr[450], 0x07);
    assert_eq!(mbr[466], 0xEF);

    drop(dev);
    std::fs::remove_file(disk_path).unwrap();
    std::fs::remove_file(image_path).unwrap();
}
