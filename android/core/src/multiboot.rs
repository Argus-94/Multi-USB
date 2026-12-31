//! Ventoy-compatible multiboot USB creation. This is deliberately separate
//! from `flash` (Windows/FAT32) and `dd` (raw ISO) so their existing layouts
//! and behaviour remain unchanged.

use std::fs::File;
use std::io::{self, Cursor, Read, Seek, SeekFrom, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use fs_core as rust_fs_core;
use fs_core::{BlockDevice as FsBlockDevice, BlockRead};
use fs_exfat as rust_fs_exfat;
use rust_fs_exfat::{mkfs, volume::Volume, write::WriteVolume};

use crate::block::BlockDevice;
use crate::flash::Reporter;
use crate::log;
use crate::util::random_bytes;

const SECTOR: u64 = 512;
const SECTOR_USIZE: usize = 512;
const DATA_START_LBA: u64 = 2048;
const EFI_BLOCKS: u64 = 65_536;
const EFI_BYTES: usize = (EFI_BLOCKS * SECTOR) as usize;
const CORE_BLOCKS: u64 = DATA_START_LBA - 1;
const CORE_BYTES: usize = (CORE_BLOCKS * SECTOR) as usize;
const ALIGN_BLOCKS: u64 = 8;
const MIB: u64 = 1024 * 1024;
const MIN_DATA_BYTES: u64 = 64 * MIB;
const FREE_RESERVE_BYTES: u64 = 64 * MIB;
const COPY_CHUNK: usize = 1 << 20;
const SUPPORTED_EXTENSIONS: &[&str] = &["iso", "wim", "img", "vhd", "vhdx", "efi"];
const EMBEDDED_ASSETS: &[(&str, &[u8])] = &[
    (
        "/ventoy/ventoy.json",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/multiboot/ventoy.json"
        )),
    ),
    (
        "/ventoy/theme/dark-gold/theme.txt",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/multiboot/theme/dark-gold/theme.txt"
        )),
    ),
    (
        "/ventoy/theme/dark-gold/background.png",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/multiboot/theme/dark-gold/background.png"
        )),
    ),
    (
        "/ventoy/theme/dark-gold/item_nw.png",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/multiboot/theme/dark-gold/item_nw.png"
        )),
    ),
    (
        "/ventoy/theme/dark-gold/item_n.png",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/multiboot/theme/dark-gold/item_n.png"
        )),
    ),
    (
        "/ventoy/theme/dark-gold/item_ne.png",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/multiboot/theme/dark-gold/item_ne.png"
        )),
    ),
    (
        "/ventoy/theme/dark-gold/item_w.png",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/multiboot/theme/dark-gold/item_w.png"
        )),
    ),
    (
        "/ventoy/theme/dark-gold/item_c.png",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/multiboot/theme/dark-gold/item_c.png"
        )),
    ),
    (
        "/ventoy/theme/dark-gold/item_e.png",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/multiboot/theme/dark-gold/item_e.png"
        )),
    ),
    (
        "/ventoy/theme/dark-gold/item_sw.png",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/multiboot/theme/dark-gold/item_sw.png"
        )),
    ),
    (
        "/ventoy/theme/dark-gold/item_s.png",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/multiboot/theme/dark-gold/item_s.png"
        )),
    ),
    (
        "/ventoy/theme/dark-gold/item_se.png",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/multiboot/theme/dark-gold/item_se.png"
        )),
    ),
    (
        "/ventoy/theme/dark-gold/selected_nw.png",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/multiboot/theme/dark-gold/selected_nw.png"
        )),
    ),
    (
        "/ventoy/theme/dark-gold/selected_n.png",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/multiboot/theme/dark-gold/selected_n.png"
        )),
    ),
    (
        "/ventoy/theme/dark-gold/selected_ne.png",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/multiboot/theme/dark-gold/selected_ne.png"
        )),
    ),
    (
        "/ventoy/theme/dark-gold/selected_w.png",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/multiboot/theme/dark-gold/selected_w.png"
        )),
    ),
    (
        "/ventoy/theme/dark-gold/selected_c.png",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/multiboot/theme/dark-gold/selected_c.png"
        )),
    ),
    (
        "/ventoy/theme/dark-gold/selected_e.png",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/multiboot/theme/dark-gold/selected_e.png"
        )),
    ),
    (
        "/ventoy/theme/dark-gold/selected_sw.png",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/multiboot/theme/dark-gold/selected_sw.png"
        )),
    ),
    (
        "/ventoy/theme/dark-gold/selected_s.png",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/multiboot/theme/dark-gold/selected_s.png"
        )),
    ),
    (
        "/ventoy/theme/dark-gold/selected_se.png",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/multiboot/theme/dark-gold/selected_se.png"
        )),
    ),
    (
        "/ventoy/theme/dark-gold/icons/vtoyiso.png",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/multiboot/theme/dark-gold/icons/vtoyiso.png"
        )),
    ),
    (
        "/ventoy/theme/dark-gold/icons/vtoywim.png",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/multiboot/theme/dark-gold/icons/vtoywim.png"
        )),
    ),
    (
        "/ventoy/theme/dark-gold/icons/vtoyefi.png",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/multiboot/theme/dark-gold/icons/vtoyefi.png"
        )),
    ),
    (
        "/ventoy/theme/dark-gold/unifont-14.pf2",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/multiboot/theme/dark-gold/unifont-14.pf2"
        )),
    ),
    (
        "/ventoy/theme/dark-gold/unifont-16.pf2",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/multiboot/theme/dark-gold/unifont-16.pf2"
        )),
    ),
    (
        "/ventoy/theme/dark-gold/unifont-18.pf2",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/multiboot/theme/dark-gold/unifont-18.pf2"
        )),
    ),
    (
        "/ventoy/theme/dark-gold/unifont-24.pf2",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/multiboot/theme/dark-gold/unifont-24.pf2"
        )),
    ),
    (
        "/ventoy/theme/dark-gold/karat-unicode-24.pf2",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/multiboot/theme/dark-gold/karat-unicode-24.pf2"
        )),
    ),
];

/// A selected image whose descriptor is owned by the native operation.
pub struct Image {
    pub file: File,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub data_start: u64,
    pub data_blocks: u64,
    pub efi_start: u64,
    pub efi_blocks: u64,
    pub device_blocks: u64,
}

impl Layout {
    pub fn data_bytes(self) -> u64 {
        self.data_blocks * SECTOR
    }
}

/// A complete multiboot write. No drive writes happen until the image list,
/// capacity, bundled Ventoy assets, and MBR layout have all passed preflight.
pub fn install(
    dev: &mut dyn BlockDevice,
    drive_name: &str,
    images: &mut [Image],
    boot_img: &[u8],
    core_xz: &[u8],
    efi_xz: &[u8],
    cancel: &AtomicBool,
    reporter: &dyn Reporter,
) -> Result<(), String> {
    let layout = plan_layout(dev.block_size(), dev.block_count())?;
    let image_sizes = validate_images(images)?;
    let cluster_bytes = if layout.data_bytes() <= 32 * 1024 * MIB {
        32 * 1024
    } else {
        128 * 1024
    };
    let embedded_sizes: Vec<u64> = EMBEDDED_ASSETS
        .iter()
        .map(|(_, data)| data.len() as u64)
        .collect();
    ensure_capacity(
        layout.data_bytes(),
        &image_sizes,
        &embedded_sizes,
        cluster_bytes,
    )?;

    if boot_img.len() != SECTOR_USIZE || boot_img[510..512] != [0x55, 0xAA] {
        return Err("Bundled Ventoy MBR asset is invalid".into());
    }
    let core = decompress_xz(core_xz, CORE_BYTES, "Ventoy Legacy BIOS core")?;
    let efi = decompress_xz(efi_xz, EFI_BYTES, "Ventoy EFI filesystem")?;
    let mut uuid = random_bytes::<16>();
    if uuid == [0; 16] {
        uuid[0] = 1;
    }
    let mbr = build_mbr(boot_img, layout, uuid)?;
    check_cancel(cancel)?;

    log(
        "multiboot",
        &format!(
            "preflight passed: {} images, {} MiB data partition, {} MiB EFI partition",
            images.len(),
            layout.data_bytes() / MIB,
            EFI_BYTES as u64 / MIB
        ),
    );
    reporter.progress("Preparing multiboot boot menu...", 0.02);

    // Clear the MBR/GPT headers and the 1 MiB BIOS boot-code gap. Ventoy's
    // core image fills LBAs 1..2047; the new MBR is written last in that range.
    dev.zero_blocks(0, DATA_START_LBA)
        .map_err(|e| format!("Could not clear old partition metadata: {e}"))?;
    let efi_end = layout.efi_start + layout.efi_blocks;
    if efi_end < layout.device_blocks {
        dev.zero_blocks(efi_end, layout.device_blocks - efi_end)
            .map_err(|e| format!("Could not clear the old backup partition table: {e}"))?;
    }
    write_blocks(dev, 1, &core).map_err(|e| format!("Could not write Ventoy BIOS core: {e}"))?;
    write_blocks(dev, layout.efi_start, &efi)
        .map_err(|e| format!("Could not write Ventoy EFI filesystem: {e}"))?;
    dev.write_blocks(0, &mbr)
        .map_err(|e| format!("Could not write the multiboot MBR: {e}"))?;
    dev.flush()
        .map_err(|e| format!("Could not sync the boot layout: {e}"))?;
    check_cancel(cancel)?;

    let shared = Arc::new(Mutex::new(dev));
    let data_device = UsbSlice::new(shared.clone(), layout.data_start, layout.data_blocks);
    let mut options = mkfs::FormatOptions::default();
    options.size_bytes = Some(layout.data_bytes());
    options.bytes_per_sector = Some(SECTOR_USIZE as u32);
    options.cluster_size = Some(cluster_bytes);
    options.number_of_fats = 1;
    options.label = Some("WINDUSB".into());
    options.volume_serial = Some(u32::from_le_bytes(random_bytes::<4>()));
    options.partition_offset = layout.data_start;
    reporter.progress(&format!("Formatting multiboot drive {drive_name}..."), 0.04);
    mkfs::format(&data_device, &options)
        .map_err(|e| format!("Could not format the multiboot data partition: {e}"))?;
    check_cancel(cancel)?;

    let total_bytes: u64 = image_sizes.iter().chain(&embedded_sizes).sum();
    let mut copied = 0u64;
    let mut volume = WriteVolume::mount(data_device.clone())
        .map_err(|e| format!("Could not open the exFAT data partition: {e}"))?;
    for (index, image) in images.iter_mut().enumerate() {
        let expected_size = image_sizes[index];
        check_cancel(cancel)?;
        image
            .file
            .seek(SeekFrom::Start(0))
            .map_err(|e| format!("Could not read {}: {e}", image.name))?;
        volume
            .create(&image.name)
            .map_err(|e| format!("Could not create {} on the USB drive: {e}", image.name))?;
        let mut offset = 0u64;
        let mut buffer = vec![0u8; COPY_CHUNK];
        loop {
            check_cancel(cancel)?;
            let count = image
                .file
                .read(&mut buffer)
                .map_err(|e| format!("Could not read {}: {e}", image.name))?;
            if count == 0 {
                break;
            }
            volume
                .pwrite(&image.name, offset, &buffer[..count])
                .map_err(|e| format!("Could not write {} to the USB drive: {e}", image.name))?;
            offset += count as u64;
            copied += count as u64;
            let fraction = 0.05 + 0.82 * copied as f64 / total_bytes.max(1) as f64;
            reporter.progress("Copying boot images...", fraction.min(0.87));
        }
        if offset != expected_size {
            return Err(format!(
                "Image became shorter while reading: {}",
                image.name
            ));
        }
        if file_len(&image.file)? != expected_size {
            return Err(format!("Image size changed while reading: {}", image.name));
        }
        log(
            "multiboot",
            &format!("stored image: {} ({} bytes)", image.name, offset),
        );
    }
    volume
        .mkdir_all("/ventoy/theme/dark-gold")
        .map_err(|e| format!("Could not create the Ventoy theme directory: {e}"))?;
    volume
        .mkdir_all("/ventoy/theme/dark-gold/icons")
        .map_err(|e| format!("Could not create the Ventoy icon directory: {e}"))?;
    for (index, (path, data)) in EMBEDDED_ASSETS.iter().enumerate() {
        check_cancel(cancel)?;
        volume
            .write_file(path, data)
            .map_err(|e| format!("Could not write Ventoy boot-menu asset {path}: {e}"))?;
        copied += embedded_sizes[index];
        let fraction = 0.05 + 0.82 * copied as f64 / total_bytes.max(1) as f64;
        reporter.progress("Copying boot images...", fraction.min(0.87));
    }
    check_cancel(cancel)?;
    reporter.pulse("Finishing multiboot filesystem...");
    volume
        .unmount()
        .map_err(|e| format!("Could not finish the exFAT filesystem: {e}"))?;
    {
        let mut usb = lock_usb(&shared)?;
        usb.flush()
            .map_err(|e| format!("Could not sync multiboot data: {e}"))?;
    }

    // Read the finished filesystem through its strict reader and compare every
    // image byte-for-byte with its original document, not just metadata.
    reporter.progress("Verifying multiboot boot files...", 0.89);
    let whole_device = UsbSlice::new(shared.clone(), 0, layout.device_blocks);
    verify_region(&whole_device, 0, &mbr, "MBR")?;
    verify_region(&whole_device, SECTOR, &core, "Ventoy BIOS core")?;
    verify_region(
        &whole_device,
        layout.efi_start * SECTOR,
        &efi,
        "Ventoy EFI filesystem",
    )?;
    verify_images(&data_device, images, &image_sizes, cancel, reporter)?;
    verify_embedded_assets(&data_device)?;
    {
        let mut usb = lock_usb(&shared)?;
        usb.flush()
            .map_err(|e| format!("Could not finish USB synchronization: {e}"))?;
    }
    drop(whole_device);
    drop(data_device);
    drop(shared);
    reporter.progress("Multiboot USB is ready.", 1.0);
    log(
        "multiboot",
        "boot layout and all image files passed read-back verification",
    );
    Ok(())
}

fn plan_layout(block_size: u32, blocks: u64) -> Result<Layout, String> {
    if block_size != SECTOR as u32 {
        return Err("Ventoy multiboot requires 512-byte logical sectors".into());
    }
    if blocks > u32::MAX as u64 + 1 {
        return Err("Ventoy MBR cannot address USB drives larger than 2 TiB".into());
    }
    if blocks <= EFI_BLOCKS + DATA_START_LBA {
        return Err("USB drive is too small for the multiboot layout".into());
    }
    let efi_start = ((blocks - EFI_BLOCKS) / ALIGN_BLOCKS) * ALIGN_BLOCKS;
    let data_blocks = efi_start.saturating_sub(DATA_START_LBA);
    if data_blocks.saturating_mul(SECTOR) < MIN_DATA_BYTES {
        return Err("USB drive is too small for a usable multiboot data partition".into());
    }
    Ok(Layout {
        data_start: DATA_START_LBA,
        data_blocks,
        efi_start,
        efi_blocks: EFI_BLOCKS,
        device_blocks: blocks,
    })
}

fn validate_images(images: &mut [Image]) -> Result<Vec<u64>, String> {
    if images.is_empty() {
        return Err("Select at least one boot image".into());
    }
    let mut sizes = Vec::with_capacity(images.len());
    let mut names = std::collections::HashSet::new();
    for image in images.iter_mut() {
        validate_name(&image.name)?;
        let key = image.name.to_uppercase();
        if !names.insert(key) {
            return Err(format!("Duplicate image name: {}", image.name));
        }
        let len = image
            .file
            .seek(SeekFrom::End(0))
            .map_err(|e| format!("Could not read {}: {e}", image.name))?;
        if len == 0 {
            return Err(format!("Image is empty: {}", image.name));
        }
        image
            .file
            .seek(SeekFrom::Start(0))
            .map_err(|e| format!("Could not seek {}: {e}", image.name))?;
        sizes.push(len);
    }
    Ok(sizes)
}

fn validate_name(name: &str) -> Result<(), String> {
    if name.is_empty()
        || name.trim() != name
        || name == "."
        || name == ".."
        || name.ends_with('.')
        || name.encode_utf16().count() > 255
        || name.chars().any(|ch| {
            ch.is_control() || matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
    {
        return Err(format!("Unsupported image filename: {name}"));
    }
    let extension = std::path::Path::new(name)
        .extension()
        .and_then(|part| part.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !SUPPORTED_EXTENSIONS.contains(&extension.as_str()) {
        return Err(format!(
            "Unsupported image type for {name}. Choose ISO, WIM, IMG, VHD, VHDX, or EFI files."
        ));
    }
    Ok(())
}

fn ensure_capacity(
    data_bytes: u64,
    image_sizes: &[u64],
    embedded_sizes: &[u64],
    cluster_bytes: u32,
) -> Result<(), String> {
    let mut needed = FREE_RESERVE_BYTES;
    for &size in image_sizes.iter().chain(embedded_sizes) {
        let clusters = size.div_ceil(cluster_bytes as u64);
        needed = needed
            .checked_add(clusters.saturating_mul(cluster_bytes as u64))
            .ok_or_else(|| "Selected images are too large".to_string())?;
    }
    let root_reserve = (image_sizes.len() as u64 + 16)
        .saturating_mul(cluster_bytes as u64)
        .min(256 * MIB);
    needed = needed.saturating_add(root_reserve);
    if needed > data_bytes {
        return Err(format!(
            "USB drive is too small: boot files need about {} MB plus reserve; data partition has {} MB",
            needed / MIB,
            data_bytes / MIB
        ));
    }
    Ok(())
}

fn file_len(file: &File) -> Result<u64, String> {
    file.metadata()
        .map(|metadata| metadata.len())
        .map_err(|e| format!("Could not determine image size: {e}"))
}

fn decompress_xz(asset: &[u8], expected: usize, label: &str) -> Result<Vec<u8>, String> {
    let mut output = LimitedVec::new(expected);
    lzma_rs::xz_decompress(&mut Cursor::new(asset), &mut output)
        .map_err(|e| format!("Bundled {label} asset cannot be decompressed: {e}"))?;
    if output.bytes.len() != expected {
        return Err(format!(
            "Bundled {label} asset has the wrong size ({} bytes, expected {expected})",
            output.bytes.len()
        ));
    }
    Ok(output.bytes)
}

struct LimitedVec {
    bytes: Vec<u8>,
    limit: usize,
}

impl LimitedVec {
    fn new(limit: usize) -> Self {
        Self {
            bytes: Vec::with_capacity(limit),
            limit,
        }
    }
}

impl Write for LimitedVec {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let end = self
            .bytes
            .len()
            .checked_add(bytes.len())
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "asset size overflow"))?;
        if end > self.limit {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "asset expands beyond its expected size",
            ));
        }
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn build_mbr(
    boot_img: &[u8],
    layout: Layout,
    uuid: [u8; 16],
) -> Result<[u8; SECTOR_USIZE], String> {
    if boot_img.len() < 446 {
        return Err("Ventoy MBR boot code is truncated".into());
    }
    if layout.data_start > u32::MAX as u64
        || layout.data_blocks > u32::MAX as u64
        || layout.efi_start > u32::MAX as u64
        || layout.efi_blocks > u32::MAX as u64
    {
        return Err("Ventoy MBR partition fields overflow".into());
    }
    let mut mbr = [0u8; SECTOR_USIZE];
    mbr[..446].copy_from_slice(&boot_img[..446]);
    mbr[384..400].copy_from_slice(&uuid);
    mbr[440..444].copy_from_slice(&uuid[12..16]);
    write_partition_entry(
        &mut mbr[446..462],
        true,
        0x07,
        layout.data_start as u32,
        layout.data_blocks as u32,
    );
    write_partition_entry(
        &mut mbr[462..478],
        false,
        0xEF,
        layout.efi_start as u32,
        layout.efi_blocks as u32,
    );
    mbr[510..512].copy_from_slice(&[0x55, 0xAA]);
    Ok(mbr)
}

fn write_partition_entry(entry: &mut [u8], active: bool, kind: u8, start: u32, count: u32) {
    entry.fill(0);
    entry[0] = if active { 0x80 } else { 0 };
    entry[1..4].copy_from_slice(&[0xFE, 0xFF, 0xFF]);
    entry[4] = kind;
    entry[5..8].copy_from_slice(&[0xFE, 0xFF, 0xFF]);
    entry[8..12].copy_from_slice(&start.to_le_bytes());
    entry[12..16].copy_from_slice(&count.to_le_bytes());
}

fn write_blocks(dev: &mut dyn BlockDevice, start: u64, bytes: &[u8]) -> io::Result<()> {
    if dev.block_size() != SECTOR as u32 || !bytes.len().is_multiple_of(SECTOR_USIZE) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "unaligned 512-byte write",
        ));
    }
    for (index, chunk) in bytes.chunks(COPY_CHUNK).enumerate() {
        dev.write_blocks(start + index as u64 * (COPY_CHUNK as u64 / SECTOR), chunk)?;
    }
    Ok(())
}

fn verify_region(
    device: &UsbSlice<'_>,
    offset: u64,
    expected: &[u8],
    label: &str,
) -> Result<(), String> {
    let mut actual = vec![0u8; COPY_CHUNK.min(expected.len())];
    let mut done = 0usize;
    while done < expected.len() {
        let count = actual.len().min(expected.len() - done);
        device
            .read_at(offset + done as u64, &mut actual[..count])
            .map_err(|e| format!("Could not read back {label}: {e}"))?;
        if actual[..count] != expected[done..done + count] {
            return Err(format!("Read-back verification failed for {label}"));
        }
        done += count;
    }
    Ok(())
}

fn verify_images(
    device: &UsbSlice<'_>,
    images: &mut [Image],
    image_sizes: &[u64],
    cancel: &AtomicBool,
    reporter: &dyn Reporter,
) -> Result<(), String> {
    let volume = Volume::open(device.clone())
        .map_err(|e| format!("Could not read back the exFAT partition: {e}"))?;
    let root = volume
        .root_directory()
        .map_err(|e| format!("Could not read the multiboot file list: {e}"))?;
    let total_bytes: u64 = image_sizes.iter().sum();
    let mut verified = 0u64;
    let mut expected = vec![0u8; COPY_CHUNK];
    let mut actual = vec![0u8; COPY_CHUNK];
    for (index, image) in images.iter_mut().enumerate() {
        let expected_len = image_sizes[index];
        check_cancel(cancel)?;
        image
            .file
            .seek(SeekFrom::Start(0))
            .map_err(|e| format!("Could not rewind {} for verification: {e}", image.name))?;
        let entry = root
            .iter()
            .find(|entry| !entry.is_directory() && entry.name().eq_ignore_ascii_case(&image.name))
            .ok_or_else(|| format!("Image missing from multiboot file list: {}", image.name))?;
        let reader = volume
            .open_file(entry)
            .map_err(|e| format!("Could not open {} for verification: {e}", image.name))?;
        if reader.len() != expected_len {
            return Err(format!("Read-back size mismatch for {}", image.name));
        }
        let mut offset = 0u64;
        while offset < expected_len {
            check_cancel(cancel)?;
            let count = (expected_len - offset).min(COPY_CHUNK as u64) as usize;
            image
                .file
                .read_exact(&mut expected[..count])
                .map_err(|e| format!("Could not reread {}: {e}", image.name))?;
            let got = reader
                .read_at(offset, &mut actual[..count])
                .map_err(|e| format!("Could not read back {}: {e}", image.name))?;
            if got != count || expected[..count] != actual[..count] {
                return Err(format!("Read-back verification failed for {}", image.name));
            }
            offset += count as u64;
            verified += count as u64;
            let fraction = 0.90 + 0.10 * verified as f64 / total_bytes.max(1) as f64;
            reporter.progress("Verifying boot images...", fraction.min(1.0));
        }
        if file_len(&image.file)? != expected_len {
            return Err(format!(
                "Image size changed during verification: {}",
                image.name
            ));
        }
    }
    Ok(())
}

fn verify_embedded_assets(device: &UsbSlice<'_>) -> Result<(), String> {
    let volume = Volume::open(device.clone())
        .map_err(|e| format!("Could not read back the Ventoy theme files: {e}"))?;
    let mut actual = vec![0u8; COPY_CHUNK];
    for (path, expected) in EMBEDDED_ASSETS {
        let node = volume
            .lookup(path)
            .map_err(|e| format!("Ventoy boot-menu asset is missing ({path}): {e}"))?;
        let entry = node
            .entry()
            .ok_or_else(|| format!("Ventoy boot-menu asset is not a file: {path}"))?;
        if entry.is_directory() {
            return Err(format!("Read-back verification failed for {path}"));
        }
        let reader = volume
            .open_file(entry)
            .map_err(|e| format!("Could not open Ventoy boot-menu asset {path}: {e}"))?;
        if reader.len() != expected.len() as u64 {
            return Err(format!("Read-back size mismatch for Ventoy asset {path}"));
        }
        let mut offset = 0usize;
        while offset < expected.len() {
            let count = actual.len().min(expected.len() - offset);
            let got = reader
                .read_at(offset as u64, &mut actual[..count])
                .map_err(|e| format!("Could not read back Ventoy asset {path}: {e}"))?;
            if got != count || actual[..count] != expected[offset..offset + count] {
                return Err(format!(
                    "Read-back verification failed for Ventoy asset {path}"
                ));
            }
            offset += count;
        }
    }
    Ok(())
}

fn check_cancel(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        Err("Cancelled".into())
    } else {
        Ok(())
    }
}

type SharedUsb<'a> = Arc<Mutex<&'a mut dyn BlockDevice>>;

fn lock_usb<'guard, 'device>(
    usb: &'guard SharedUsb<'device>,
) -> Result<MutexGuard<'guard, &'device mut dyn BlockDevice>, String> {
    usb.lock()
        .map_err(|_| "USB block-device lock is poisoned".to_string())
}

#[derive(Clone)]
struct UsbSlice<'a> {
    usb: SharedUsb<'a>,
    first_lba: u64,
    blocks: u64,
}

impl<'a> UsbSlice<'a> {
    fn new(usb: SharedUsb<'a>, first_lba: u64, blocks: u64) -> Self {
        Self {
            usb,
            first_lba,
            blocks,
        }
    }

    fn checked_range(
        &self,
        offset: u64,
        len: usize,
    ) -> Result<(u64, u64, usize), rust_fs_core::Error> {
        let size = self.size_bytes();
        let len = len as u64;
        let end = offset
            .checked_add(len)
            .ok_or(rust_fs_core::Error::OutOfBounds { offset, len, size })?;
        if end > size {
            return Err(rust_fs_core::Error::OutOfBounds { offset, len, size });
        }
        if len == 0 {
            return Ok((0, 0, 0));
        }
        let first = offset / SECTOR;
        let last = end.div_ceil(SECTOR);
        let byte_offset = (offset % SECTOR) as usize;
        Ok((first, last - first, byte_offset))
    }
}

impl BlockRead for UsbSlice<'_> {
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> rust_fs_core::Result<()> {
        let (first, blocks, byte_offset) = self.checked_range(offset, buf.len())?;
        if buf.is_empty() {
            return Ok(());
        }
        let raw_len = usize::try_from(blocks * SECTOR).map_err(|_| {
            rust_fs_core::Error::Io(io::Error::new(
                io::ErrorKind::InvalidInput,
                "read size overflow",
            ))
        })?;
        let mut raw = vec![0u8; raw_len];
        lock_usb(&self.usb)
            .map_err(|e| rust_fs_core::Error::Io(io::Error::other(e)))?
            .read_blocks(self.first_lba + first, &mut raw)?;
        buf.copy_from_slice(&raw[byte_offset..byte_offset + buf.len()]);
        Ok(())
    }

    fn size_bytes(&self) -> u64 {
        self.blocks * SECTOR
    }
}

impl FsBlockDevice for UsbSlice<'_> {
    fn write_at(&self, offset: u64, buf: &[u8]) -> rust_fs_core::Result<()> {
        let (first, blocks, byte_offset) = self.checked_range(offset, buf.len())?;
        if buf.is_empty() {
            return Ok(());
        }
        if byte_offset == 0 && buf.len().is_multiple_of(SECTOR_USIZE) {
            lock_usb(&self.usb)
                .map_err(|e| rust_fs_core::Error::Io(io::Error::other(e)))?
                .write_blocks(self.first_lba + first, buf)?;
            return Ok(());
        }
        let raw_len = usize::try_from(blocks * SECTOR).map_err(|_| {
            rust_fs_core::Error::Io(io::Error::new(
                io::ErrorKind::InvalidInput,
                "write size overflow",
            ))
        })?;
        let mut raw = vec![0u8; raw_len];
        let mut usb =
            lock_usb(&self.usb).map_err(|e| rust_fs_core::Error::Io(io::Error::other(e)))?;
        usb.read_blocks(self.first_lba + first, &mut raw)?;
        raw[byte_offset..byte_offset + buf.len()].copy_from_slice(buf);
        usb.write_blocks(self.first_lba + first, &raw)?;
        Ok(())
    }

    fn flush(&self) -> rust_fs_core::Result<()> {
        lock_usb(&self.usb)
            .map_err(|e| rust_fs_core::Error::Io(io::Error::other(e)))?
            .flush()?;
        Ok(())
    }

    fn is_writable(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mbr_layout_matches_ventoy_partition_map() {
        let layout = plan_layout(512, (128 * MIB / SECTOR) as u64).unwrap();
        assert_eq!(layout.data_start, 2048);
        assert_eq!(layout.efi_blocks, 65_536);
        assert_eq!(layout.efi_start % 8, 0);
        assert_eq!(layout.efi_start + layout.efi_blocks, layout.device_blocks);

        let mut boot = [0u8; SECTOR_USIZE];
        boot[510..512].copy_from_slice(&[0x55, 0xAA]);
        for (index, byte) in boot[..446].iter_mut().enumerate() {
            *byte = (index % 251) as u8;
        }
        let uuid = [0xA5; 16];
        let mbr = build_mbr(&boot, layout, uuid).unwrap();
        assert_eq!(&mbr[..384], &boot[..384]);
        assert_eq!(&mbr[384..400], &uuid);
        assert_eq!(&mbr[440..444], &uuid[12..16]);
        assert_eq!(mbr[446], 0x80);
        assert_eq!(mbr[450], 0x07);
        assert_eq!(u32::from_le_bytes(mbr[454..458].try_into().unwrap()), 2048);
        assert_eq!(mbr[462], 0);
        assert_eq!(mbr[466], 0xEF);
        assert_eq!(
            u32::from_le_bytes(mbr[470..474].try_into().unwrap()),
            layout.efi_start as u32
        );
        assert_eq!(&mbr[510..512], &[0x55, 0xAA]);
    }

    #[test]
    fn layout_refuses_unsupported_sector_size_too_small_and_over_2_tib() {
        assert!(plan_layout(4096, 128 * MIB / SECTOR).is_err());
        assert!(plan_layout(512, 80 * MIB / SECTOR).is_err());
        assert!(plan_layout(512, u32::MAX as u64 + 2).is_err());
    }

    #[test]
    fn accepts_boot_image_extensions_and_rejects_unsafe_or_duplicate_names() {
        for name in [
            "Windows.iso",
            "WinPE.wim",
            "Linux.img",
            "disk.vhd",
            "disk.vhdx",
            "loader.efi",
        ] {
            assert!(validate_name(name).is_ok(), "{name}");
        }
        for name in [
            "../linux.iso",
            "bad:name.iso",
            "name.txt",
            "trailing.iso.",
            "too\u{7f}bad.iso",
        ] {
            assert!(validate_name(name).is_err(), "{name}");
        }
    }

    #[test]
    fn xz_decoder_enforces_expected_size() {
        let mut source = Vec::new();
        lzma_rs::xz_compress(&mut Cursor::new(b"boot-data"), &mut source).unwrap();
        assert_eq!(decompress_xz(&source, 9, "test").unwrap(), b"boot-data");
        assert!(decompress_xz(&source, 8, "test").is_err());
    }

    #[test]
    fn bundled_ventoy_theme_loads_unicode_font_and_exact_branding() {
        let find = |path: &str| {
            EMBEDDED_ASSETS
                .iter()
                .find(|(asset_path, _)| *asset_path == path)
                .map(|(_, data)| *data)
                .unwrap_or_else(|| panic!("missing bundled asset: {path}"))
        };
        let config = std::str::from_utf8(find("/ventoy/ventoy.json")).unwrap();
        let theme = std::str::from_utf8(find("/ventoy/theme/dark-gold/theme.txt")).unwrap();
        assert!(config.contains("/ventoy/theme/dark-gold/theme.txt"));
        assert!(config.contains("\"VTOY_MENU_LANGUAGE\": \"ru_RU\""));
        assert!(config.contains("\"fonts\""));
        assert!(config.contains("/ventoy/theme/dark-gold/unifont-16.pf2"));
        assert!(config.contains("/ventoy/theme/dark-gold/unifont-24.pf2"));
        assert!(config.contains("/ventoy/theme/dark-gold/karat-unicode-24.pf2"));
        assert!(config.contains("\"ventoy_color\": \"#080A0D\""));
        assert!(theme.contains("desktop-image: \"background.png\""));
        assert!(theme.contains("desktop-color: \"#090909\""));
        assert!(theme.contains("Выберите образ"));
        assert!(theme.contains("item_pixmap_style = \"item_*.png\""));
        assert!(theme.contains("selected_item_pixmap_style = \"selected_*.png\""));
        assert!(theme.contains("text = \"Made in Ukraine\""));
        assert!(theme.contains("text = \"Developer 彡ҜÃƦÃT彡ᡕᠵデ气亠\""));
        assert!(theme.contains(
            "text = \"Developer 彡ҜÃƦÃT彡ᡕᠵデ气亠\"\n  font = \"Karat Unicode 24 Regular 24\""
        ));
        assert!(theme.contains("font = \"Unifont Regular 16\""));
        let font16 = find("/ventoy/theme/dark-gold/unifont-16.pf2");
        let font24 = find("/ventoy/theme/dark-gold/unifont-24.pf2");
        let custom_font = find("/ventoy/theme/dark-gold/karat-unicode-24.pf2");
        assert!(font16.starts_with(b"FILE"));
        assert!(font16.len() > 10_000);
        assert!(font24.starts_with(b"FILE"));
        assert!(font24.len() > 14_000);
        assert!(custom_font.starts_with(b"FILE"));
        assert!(custom_font.len() > 4_000);
        assert!(theme.contains("+ boot_menu {"));
        assert!(find("/ventoy/theme/dark-gold/background.png").starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(EMBEDDED_ASSETS
            .iter()
            .filter(|(path, _)| path.ends_with(".png"))
            .all(|(_, data)| data.starts_with(b"\x89PNG\r\n\x1a\n")));
        assert_eq!(EMBEDDED_ASSETS.len(), 29);
    }
}
