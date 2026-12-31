use std::env;
use std::error::Error;
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use windusb::block::FileDevice;
use windusb::flash::Reporter;
use windusb::multiboot::{install, Image};

struct ConsoleReporter;

impl Reporter for ConsoleReporter {
    fn progress(&self, text: &str, fraction: f64) {
        println!("{:>3.0}% {text}", fraction.clamp(0.0, 1.0) * 100.0);
    }

    fn pulse(&self, text: &str) {
        println!("... {text}");
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args_os().skip(1);
    let output = args.next().map(PathBuf::from).ok_or(
        "usage: cargo run --release --example multiboot_image -- <disk.img> <image.iso> [more.iso ...]",
    )?;
    let inputs: Vec<PathBuf> = args.map(PathBuf::from).collect();
    if inputs.is_empty() {
        return Err("select at least one ISO/WIM/IMG/VHD/VHDX/EFI input".into());
    }

    let mut total_input_bytes = 0u64;
    let mut images = Vec::with_capacity(inputs.len());
    for input in &inputs {
        let name = Path::new(input)
            .file_name()
            .and_then(|part| part.to_str())
            .ok_or_else(|| format!("input filename is not valid UTF-8: {}", input.display()))?
            .to_owned();
        let file = File::open(input)?;
        total_input_bytes = total_input_bytes
            .checked_add(file.metadata()?.len())
            .ok_or("total input size overflow")?;
        images.push(Image { file, name });
    }

    // Leave more than the EFI partition, exFAT reserve, and cluster rounding;
    // the writer itself still performs its exact capacity preflight.
    const HEADROOM: u64 = 512 * 1024 * 1024;
    const ALIGNMENT: u64 = 1024 * 1024;
    let disk_bytes = total_input_bytes
        .checked_add(HEADROOM)
        .and_then(|bytes| bytes.checked_add(ALIGNMENT - 1))
        .ok_or("disk image size overflow")?
        / ALIGNMENT
        * ALIGNMENT;

    let disk_file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(&output)?;
    disk_file.set_len(disk_bytes)?;
    let mut device = FileDevice::new(disk_file, 512)?;

    let boot_img: &[u8] = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../app/src/main/assets/ventoy/boot.img"
    ));
    let core_xz: &[u8] = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../app/src/main/assets/ventoy/core.img.xz"
    ));
    let efi_xz: &[u8] = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../app/src/main/assets/ventoy/vtoyefi.img.xz"
    ));
    let cancel = AtomicBool::new(false);

    println!(
        "Writing {} image(s) with the host Rust core to {} ({} MiB). This does not run the Android APK.",
        images.len(),
        output.display(),
        disk_bytes / (1024 * 1024)
    );
    install(
        &mut device,
        &output.display().to_string(),
        &mut images,
        boot_img,
        core_xz,
        efi_xz,
        &cancel,
        &ConsoleReporter,
    )?;
    println!("Bootable Ventoy disk image ready: {}", output.display());
    Ok(())
}
