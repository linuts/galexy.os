//! Boot-test helper: boots a galexy.os kernel image in headless QEMU and
//! returns (exit code, serial output).
//!
//! Each boot gets its own serial log, galfs image, and QMP socket, and the
//! boot disk is opened with a private snapshot. The suite is safe to run
//! at libtest's default thread count (one test per CPU). `--test-threads=1`
//! is the serial fallback when a failure is easier to read that way.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Parsed entry from the `GALEXY_IMAGES` manifest emitted by build.rs.
pub struct Image {
    /// Kernel binary name (e.g. `galexy-os`, `test-basic`).
    pub name: String,
    /// BIOS boot image path.
    pub bios: String,
    /// UEFI boot image path.
    pub uefi: String,
    /// Kernel ELF. Empty when the manifest has no source path.
    kernel: String,
    /// Ramdisk the image boots. Empty when the manifest has no source path.
    ramdisk: String,
}

/// Parses one `name:bios,uefi,kernel,ramdisk` manifest entry.
fn parse_image(entry: &str) -> Image {
    let (name, rest) = entry.split_once(':').expect("manifest entry has ':'");
    let mut parts = rest.split(',');
    let bios = parts.next().expect("manifest has bios");
    let uefi = parts.next().expect("manifest has uefi");
    Image {
        name: name.to_string(),
        bios: bios.to_string(),
        uefi: uefi.to_string(),
        kernel: parts.next().unwrap_or("").to_string(),
        ramdisk: parts.next().unwrap_or("").to_string(),
    }
}

/// Parses the build-script manifest into image entries.
pub fn images() -> Vec<Image> {
    env!("GALEXY_IMAGES")
        .split(';')
        .filter(|entry| !entry.is_empty())
        .map(parse_image)
        .collect()
}

/// Finds the image for `name`, creating a `test-*` disk image when
/// `cargo build` left that file unwritten.
pub fn image(name: &str) -> Image {
    let img = images()
        .into_iter()
        .find(|img| img.name == name)
        .unwrap_or_else(|| panic!("no image built for kernel binary '{name}'"));
    ensure_image(&img);
    img
}

fn ensure_image(img: &Image) {
    if img.kernel.is_empty() || img.ramdisk.is_empty() {
        return;
    }
    static GATE: Mutex<()> = Mutex::new(());
    let _hold = GATE.lock().unwrap_or_else(|err| err.into_inner());
    let kernel = Path::new(&img.kernel);
    let ramdisk = Path::new(&img.ramdisk);
    let bios = Path::new(&img.bios);
    let uefi = Path::new(&img.uefi);
    if !image_fresh(bios, kernel, ramdisk) {
        bootloader::BiosBoot::new(kernel)
            .set_ramdisk(ramdisk)
            .create_disk_image(bios)
            .unwrap_or_else(|err| panic!("bios image {}: {err}", img.name));
    }
    if !image_fresh(uefi, kernel, ramdisk) {
        bootloader::UefiBoot::new(kernel)
            .set_ramdisk(ramdisk)
            .create_disk_image(uefi)
            .unwrap_or_else(|err| panic!("uefi image {}: {err}", img.name));
    }
}

fn image_fresh(image: &Path, kernel: &Path, ramdisk: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(image) else {
        return false;
    };
    let Ok(img_t) = meta.modified() else {
        return false;
    };
    for src in [kernel, ramdisk] {
        let Ok(src_meta) = std::fs::metadata(src) else {
            return false;
        };
        let Ok(src_t) = src_meta.modified() else {
            return false;
        };
        if src_t > img_t {
            return false;
        }
    }
    true
}

/// Exit code the `isa-debug-exit` device produces for `QemuExitCode::Success`.
pub const QEMU_EXIT_SUCCESS: i32 = 33;

/// How long a kernel may run before it is treated as hung.
const TEST_TIMEOUT: Duration = Duration::from_secs(60);

/// Host path that no other boot in this process, or in another `cargo test`,
/// will open. The suite runs many QEMUs at once; a shared serial log or
/// disk image would mix their output.
///
/// The file is removed up front. QEMU truncates its chardev only once the
/// machine is up, and a poll in that window must not see a previous boot.
fn scratch_path(prefix: &str, ext: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let path =
        std::env::temp_dir().join(format!("galexy-{prefix}-{}-{n}.{ext}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    path
}

/// Unique per-call serial log file path.
fn serial_log_path(name: &str) -> PathBuf {
    scratch_path(&format!("serial-{}", name.replace('-', "_")), "log")
}

/// Builds the QEMU command for `img_path`: headless, COM1 to `serial_path`,
/// writable-overlays (`-snapshot`) so parallel tests never conflict.
///
/// `-smp 2` plus either `-accel kvm -cpu host` or `-accel tcg -cpu max`.
///
/// KVM when a vCPU can be created (or `GALEXY_ACCEL=kvm`, which fails the
/// boot instead of hanging when the probe does not). Otherwise TCG.
/// `GALEXY_ACCEL=tcg` forces the software path and skips the probe.
/// `-cpu max` / `host` exposes FSGSBASE, which the per-CPU substrate
/// requires. 2 cores exercise those paths in every test.
fn apply_accel(cmd: &mut Command) {
    // `+x2apic` on the TCG path is the Milestone 65 MSR-path case. `max`
    // already includes it; `configure_accel` keeps the flag explicit.
    if let Err(err) = runner::configure_accel(cmd) {
        panic!("{err}");
    }
}

pub use runner::use_kvm;

fn qemu_command(img_path: &str, serial_path: &Path) -> Command {
    qemu_command_opts(img_path, serial_path, "q35", true, true, 2, None, true)
}

/// `machine` is `q35` (default) or `pc` (legacy IDE). `virtio_kbd` attaches
/// `virtio-keyboard-pci`; without it the guest falls back to the i8042.
fn qemu_command_opts(
    img_path: &str,
    serial_path: &Path,
    machine: &str,
    virtio_kbd: bool,
    kernel_log: bool,
    smp: u8,
    hostfwd: Option<(u16, u16)>,
    user_net: bool,
) -> Command {
    let mut cmd = Command::new("qemu-system-x86_64");
    cmd.arg("-M")
        .arg(machine)
        .arg("-m")
        .arg("2G")
        .arg("-drive")
        .arg(format!("format=raw,file={img_path}"))
        .arg("-snapshot")
        .arg("-smp")
        .arg(smp.to_string());
    apply_accel(&mut cmd);
    if virtio_kbd {
        cmd.arg("-device").arg("virtio-keyboard-pci");
    }
    cmd.arg("-display")
        .arg("none")
        .arg("-no-reboot")
        // COM1 -> log file, polled by the test (no blocking pipe reads).
        .arg("-serial")
        .arg(format!("file:{}", serial_path.display()))
        // Exit device: guest writes to port 0xF4 end QEMU with that code.
        .arg("-device")
        .arg("isa-debug-exit,iobase=0xf4,iosize=0x04")
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    if kernel_log {
        runner::enable_kernel_log(&mut cmd);
    }
    if machine == "q35" && user_net {
        attach_user_net_port(&mut cmd, hostfwd);
    }
    cmd
}

/// Virtio-net on a host tap. Not QEMU user networking: the guest's
/// neighbor is the host address on that tap, not `10.0.2.2`.
pub fn attach_tap_net(cmd: &mut Command, ifname: &str) {
    cmd.arg("-netdev")
        .arg(format!(
            "tap,id=net0,ifname={ifname},script=no,downscript=no,vnet_hdr=off"
        ))
        .arg("-device")
        .arg("virtio-net-pci,netdev=net0,disable-legacy=on,mac=52:54:00:12:34:56");
}

/// Virtio-net 1.x on QEMU user networking. Guest `10.0.2.15`, gateway
/// `10.0.2.2`. The MAC is fixed so the wire test can check it.
pub fn attach_user_net(cmd: &mut Command) {
    attach_user_net_port(cmd, None);
}

fn attach_user_net_port(cmd: &mut Command, hostfwd: Option<(u16, u16)>) {
    let spec = match hostfwd {
        Some((host, guest)) => {
            format!("user,id=net0,hostfwd=tcp:127.0.0.1:{host}-:{guest}")
        }
        None => "user,id=net0".to_string(),
    };
    cmd.arg("-netdev")
        .arg(spec)
        .arg("-device")
        .arg("virtio-net-pci,netdev=net0,disable-legacy=on,mac=52:54:00:12:34:56");
}

/// qemu-xhci, one USB keyboard, and one USB tablet. Not attached to the
/// rest of the suite: those boots must keep the same PCI set they already
/// assert. The tablet is a different HID protocol so the keyboard row
/// must leave it unclaimed.
pub fn attach_xhci(cmd: &mut Command) {
    cmd.arg("-device")
        .arg("qemu-xhci,id=xhci")
        .arg("-device")
        .arg("usb-kbd,bus=xhci.0")
        .arg("-device")
        .arg("usb-tablet,bus=xhci.0");
}

/// QEMU `-drive` `cache=` mode for the galfs data disk.
///
/// Guest galfs always flushes after writing the inactive dual slot.
/// These modes exercise that barrier against the host cache.
#[derive(Clone, Copy, Debug)]
pub enum GalfsDiskCache {
    /// Default for most tests — host page cache writes through.
    Writethrough,
    /// Host may buffer writes; durability depends on guest flush.
    Writeback,
    /// Bypass host page cache (`O_DIRECT`-ish); still needs guest flush
    /// for any drive-side write cache QEMU models.
    None,
}

impl GalfsDiskCache {
    fn as_qemu(self) -> &'static str {
        match self {
            Self::Writethrough => "writethrough",
            Self::Writeback => "writeback",
            Self::None => "none",
        }
    }
}

/// How the galfs image is attached to QEMU.
#[derive(Clone, Copy, Debug)]
pub enum GalfsBackend {
    /// Primary IDE slave (`if=ide,index=1`) — ATA PIO `PrimarySlave`.
    IdeSlave,
    /// Virtio-blk PCI, virtio 1.x (modern + legacy both enabled).
    VirtioPci,
    /// Virtio-blk PCI forced onto the legacy I/O BAR (`disable-modern=on`).
    VirtioLegacy,
}

/// Like [`qemu_command`], but the boot drive uses a per-drive snapshot and
/// `galfs_path` is attached without a snapshot so writes persist for a
/// second boot of the same image.
fn qemu_command_with_galfs(
    img_path: &str,
    galfs_path: &Path,
    serial_path: &Path,
    cache: GalfsDiskCache,
    backend: GalfsBackend,
) -> Command {
    let mut cmd = Command::new("qemu-system-x86_64");
    // PIO IDE exists on `-M pc` only. q35 is the default everywhere else.
    let machine = match backend {
        GalfsBackend::IdeSlave => "pc",
        GalfsBackend::VirtioPci | GalfsBackend::VirtioLegacy => "q35",
    };
    cmd.arg("-M").arg(machine);
    cmd.arg("-m").arg("2G");
    cmd.arg("-drive").arg(format!(
        "format=raw,file={img_path},if=ide,index=0,snapshot=on"
    ));
    match backend {
        GalfsBackend::IdeSlave => {
            cmd.arg("-drive").arg(format!(
                "format=raw,file={},if=ide,index=1,cache={}",
                galfs_path.display(),
                cache.as_qemu()
            ));
        }
        GalfsBackend::VirtioPci | GalfsBackend::VirtioLegacy => {
            cmd.arg("-drive").arg(format!(
                "format=raw,file={},if=none,id=galfs,cache={}",
                galfs_path.display(),
                cache.as_qemu()
            ));
            let device = match backend {
                GalfsBackend::VirtioLegacy => {
                    "virtio-blk-pci,drive=galfs,disable-legacy=off,disable-modern=on,queue-size=128"
                }
                _ => "virtio-blk-pci,drive=galfs,disable-legacy=off,queue-size=128",
            };
            cmd.arg("-device").arg(device);
            cmd.arg("-device").arg("virtio-keyboard-pci");
            attach_user_net(&mut cmd);
        }
    }
    cmd.arg("-smp").arg("2");
    apply_accel(&mut cmd);
    cmd.arg("-display")
        .arg("none")
        .arg("-no-reboot")
        .arg("-serial")
        .arg(format!("file:{}", serial_path.display()))
        .arg("-device")
        .arg("isa-debug-exit,iobase=0xf4,iosize=0x04")
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    runner::enable_kernel_log(&mut cmd);
    cmd
}

/// Boots `image` with a fresh empty galfs data disk, then again with the
/// same data disk so the guest can prove the table survived. Returns
/// `(first_exit, first_serial, img_after_write, second_exit, second_serial)`.
///
/// Uses [`GalfsDiskCache::Writethrough`] (see [`boot_with_galfs_cache`] for
/// the flush matrix).
pub fn boot_with_galfs(image: &Image) -> (Option<i32>, String, Vec<u8>, Option<i32>, String) {
    boot_with_galfs_cache(image, GalfsDiskCache::Writethrough)
}

/// Like [`boot_with_galfs`], but sets the IDE slave `cache=` mode so flush
/// discipline can be tested under `writeback` and `none`.
pub fn boot_with_galfs_cache(
    image: &Image,
    cache: GalfsDiskCache,
) -> (Option<i32>, String, Vec<u8>, Option<i32>, String) {
    boot_with_galfs_inner(
        image,
        CorruptMode::None,
        cache,
        GalfsBackend::IdeSlave,
        GALFS_IMG_BYTES,
    )
}

/// Like [`boot_with_galfs`], but forces the legacy virtio I/O BAR.
pub fn boot_with_galfs_virtio_legacy(
    image: &Image,
) -> (Option<i32>, String, Vec<u8>, Option<i32>, String) {
    boot_with_galfs_inner(
        image,
        CorruptMode::None,
        GalfsDiskCache::Writethrough,
        GalfsBackend::VirtioLegacy,
        GALFS_IMG_BYTES,
    )
}

/// Like [`boot_with_galfs`], but attaches the data disk as virtio-blk-pci
/// (virtio 1.x) instead of the IDE slave.
pub fn boot_with_galfs_virtio(
    image: &Image,
) -> (Option<i32>, String, Vec<u8>, Option<i32>, String) {
    boot_with_galfs_inner(
        image,
        CorruptMode::None,
        GalfsDiskCache::Writethrough,
        GalfsBackend::VirtioPci,
        GALFS_IMG_BYTES,
    )
}

/// Like [`boot_with_galfs`], but the guest places GALF at LBA 2048
/// (`DISK_PART_LBA`). Image covers that offset plus an 8 MiB volume.
pub fn boot_with_galfs_part(image: &Image) -> (Option<i32>, String, Vec<u8>, Option<i32>, String) {
    boot_with_galfs_inner(
        image,
        CorruptMode::None,
        GalfsDiskCache::Writethrough,
        GalfsBackend::IdeSlave,
        GALFS_IMG_BYTES_PARTED,
    )
}

/// Byte offset of GALF slot 0 when using [`boot_with_galfs_part`].
pub const GALFS_PART_BYTE_OFF: usize = 2048 * 512;

/// Like [`boot_with_galfs`], but after the write boot the host destroys the
/// newest GALF slot's AEAD tag so the verify boot must recover from the older
/// dual-slot copy.
pub fn boot_with_galfs_recover(
    image: &Image,
) -> (Option<i32>, String, Vec<u8>, Option<i32>, String) {
    boot_with_galfs_inner(
        image,
        CorruptMode::Newest,
        GalfsDiskCache::Writethrough,
        GalfsBackend::IdeSlave,
        GALFS_IMG_BYTES,
    )
}

/// Like [`boot_with_galfs_recover`], but simulates a torn write: the newest
/// slot keeps `GALF` magic while its payload is zeroed from mid-sector.
pub fn boot_with_galfs_torn(image: &Image) -> (Option<i32>, String, Vec<u8>, Option<i32>, String) {
    boot_with_galfs_inner(
        image,
        CorruptMode::TornNewest,
        GalfsDiskCache::Writethrough,
        GalfsBackend::IdeSlave,
        GALFS_IMG_BYTES,
    )
}

/// Write boot with `writer`, then corrupt **both** slots and boot `reader`.
pub fn boot_with_galfs_both_corrupt(
    writer: &Image,
    reader: &Image,
) -> (Option<i32>, String, Vec<u8>, Option<i32>, String, Vec<u8>) {
    let galfs_path = scratch_path(
        &format!("galfs-both-{}", writer.name.replace('-', "_")),
        "img",
    );
    std::fs::write(&galfs_path, vec![0u8; GALFS_IMG_BYTES]).expect("create galfs.img");
    let cache = GalfsDiskCache::Writethrough;
    let backend = GalfsBackend::IdeSlave;
    let (code1, serial1) =
        boot_once_with_galfs(&writer.bios, &galfs_path, &writer.name, cache, backend);
    let img_after_write = std::fs::read(&galfs_path).expect("read galfs.img after write");
    corrupt_all_galfs_slots(&galfs_path);
    let (code2, serial2) =
        boot_once_with_galfs(&reader.bios, &galfs_path, &reader.name, cache, backend);
    let img_after = std::fs::read(&galfs_path).expect("read galfs.img after corrupt boot");
    let _ = std::fs::remove_file(&galfs_path);
    (code1, serial1, img_after_write, code2, serial2, img_after)
}

enum CorruptMode {
    None,
    Newest,
    TornNewest,
}

/// 8 MiB — metadata slots plus a 4 KiB data pool.
const GALFS_IMG_BYTES: usize = 8 * 1024 * 1024;
/// LBA 2048 plus an 8 MiB volume.
const GALFS_IMG_BYTES_PARTED: usize = 2048 * 512 + 8 * 1024 * 1024;

fn boot_with_galfs_inner(
    image: &Image,
    corrupt: CorruptMode,
    cache: GalfsDiskCache,
    backend: GalfsBackend,
    img_bytes: usize,
) -> (Option<i32>, String, Vec<u8>, Option<i32>, String) {
    let galfs_path = scratch_path(&format!("galfs-{}", image.name.replace('-', "_")), "img");
    std::fs::write(&galfs_path, vec![0u8; img_bytes]).expect("create galfs.img");

    let (code1, serial1) =
        boot_once_with_galfs(&image.bios, &galfs_path, &image.name, cache, backend);
    if let Ok(file) = std::fs::File::options().write(true).open(&galfs_path) {
        let _ = file.sync_all();
    }
    let img_after_write = std::fs::read(&galfs_path).expect("read galfs.img after write");
    match corrupt {
        CorruptMode::None => {}
        CorruptMode::Newest => corrupt_newest_galfs_slot(&galfs_path),
        CorruptMode::TornNewest => tear_newest_galfs_slot(&galfs_path),
    }
    let (code2, serial2) =
        boot_once_with_galfs(&image.bios, &galfs_path, &image.name, cache, backend);
    let _ = std::fs::remove_file(&galfs_path);
    (code1, serial1, img_after_write, code2, serial2)
}

/// Dual-slot layout must match `galfs::DISK_SECTORS` (128 × 512).
const GALFS_SLOT_SECTORS: usize = 128;
const GALFS_SECTOR: usize = 512;
/// Matches kernel / `galexy_galf::DISK_HEADER`.
const GALFS_DISK_HEADER: usize = 128;

/// Keep `GALF` magic so the guest can tell a used volume from empty zeros;
/// flip the AEAD data tag so decode/open fails (header offset 112).
const GALFS_DATA_TAG_OFF: usize = 112;

fn newest_galfs_slot_off(data: &[u8]) -> usize {
    let mut best_gen = 0u64;
    let mut best_off: Option<usize> = None;
    for slot in 0..2 {
        let off = slot * GALFS_SLOT_SECTORS * GALFS_SECTOR;
        if data.len() < off + GALFS_DATA_TAG_OFF + 1 || &data[off..off + 4] != b"GALF" {
            continue;
        }
        let gen = u64::from_le_bytes(data[off + 16..off + 24].try_into().unwrap());
        if best_off.is_none() || gen >= best_gen {
            best_gen = gen;
            best_off = Some(off);
        }
    }
    best_off.expect("expected at least one GALF slot after write boot")
}

fn corrupt_newest_galfs_slot(path: &Path) {
    let mut data = std::fs::read(path).expect("read galfs.img");
    let off = newest_galfs_slot_off(&data);
    data[off + GALFS_DATA_TAG_OFF] ^= 0xFF;
    std::fs::write(path, &data).expect("write corrupted galfs.img");
    if let Ok(file) = std::fs::File::options().write(true).open(path) {
        let _ = file.sync_all();
    }
}

/// Simulate a crash mid-write: keep `GALF` magic + half a payload sector,
/// zero the rest of the newest slot (older sibling stays intact).
fn tear_newest_galfs_slot(path: &Path) {
    let mut data = std::fs::read(path).expect("read galfs.img");
    let off = newest_galfs_slot_off(&data);
    let slot_end = off + GALFS_SLOT_SECTORS * GALFS_SECTOR;
    // Cut mid-sector in the first payload sector (header stays, CRC/AEAD fail).
    let cut = off + GALFS_DISK_HEADER + (GALFS_SECTOR / 2);
    assert!(cut < slot_end, "torn cut must land inside the slot");
    let wipe_end = slot_end.min(data.len());
    data[cut..wipe_end].fill(0);
    std::fs::write(path, &data).expect("write torn galfs.img");
    if let Ok(file) = std::fs::File::options().write(true).open(path) {
        let _ = file.sync_all();
    }
}

fn corrupt_all_galfs_slots(path: &Path) {
    let mut data = std::fs::read(path).expect("read galfs.img");
    let mut any = false;
    for slot in 0..2 {
        let off = slot * GALFS_SLOT_SECTORS * GALFS_SECTOR;
        if data.len() < off + GALFS_DATA_TAG_OFF + 1 || &data[off..off + 4] != b"GALF" {
            continue;
        }
        data[off + GALFS_DATA_TAG_OFF] ^= 0xFF;
        any = true;
    }
    assert!(any, "expected GALF magic in at least one slot");
    std::fs::write(path, &data).expect("write both-corrupt galfs.img");
    if let Ok(file) = std::fs::File::options().write(true).open(path) {
        let _ = file.sync_all();
    }
}

fn boot_once_with_galfs(
    img_path: &str,
    galfs_path: &Path,
    name: &str,
    cache: GalfsDiskCache,
    backend: GalfsBackend,
) -> (Option<i32>, String) {
    let serial_path = serial_log_path(name);
    let mut child = qemu_command_with_galfs(img_path, galfs_path, &serial_path, cache, backend)
        .spawn()
        .expect("failed to launch qemu-system-x86_64 (galfs disk)");

    let deadline = Instant::now() + TEST_TIMEOUT;
    let code = loop {
        match child.try_wait().expect("try_wait failed") {
            Some(status) => break status.code(),
            None if Instant::now() > deadline => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            None => std::thread::sleep(Duration::from_millis(100)),
        }
    };
    let mut qemu_err = String::new();
    if let Some(mut stderr) = child.stderr.take() {
        let _ = stderr.read_to_string(&mut qemu_err);
    }
    let serial = std::fs::read_to_string(serial_path).unwrap_or_default();
    let serial = if serial.is_empty() && code.is_none() {
        format!("(qemu stderr: {qemu_err})")
    } else {
        serial
    };
    (code, serial)
}

/// Commit a durable slot, kill QEMU during the next mutate, boot again.
///
/// The guest prints `[test-crash] mutating` and then calls `sync`. This
/// waits until that line is visible, pauses briefly so the commit is in
/// progress (key wrap, before the new slot is published), and kills QEMU.
/// The second boot must observe a consistent slot.
pub fn boot_with_galfs_crash(image: &Image) -> (String, Option<i32>, String) {
    let galfs_path = scratch_path(
        &format!("galfs-crash-{}", image.name.replace('-', "_")),
        "img",
    );
    std::fs::write(&galfs_path, vec![0u8; GALFS_IMG_BYTES]).expect("create galfs.img");
    let serial_path = serial_log_path(&format!("{}-kill", image.name));
    let mut child = qemu_command_with_galfs(
        &image.bios,
        &galfs_path,
        &serial_path,
        GalfsDiskCache::Writethrough,
        GalfsBackend::IdeSlave,
    )
    .spawn()
    .expect("failed to launch qemu-system-x86_64 (crash injection)");

    let deadline = Instant::now() + TEST_TIMEOUT;
    loop {
        match child.try_wait().expect("try_wait failed") {
            Some(_) => break,
            None if Instant::now() > deadline => {
                let _ = child.kill();
                let _ = child.wait();
                break;
            }
            None => {
                let serial = std::fs::read_to_string(&serial_path).unwrap_or_default();
                if serial.contains("[test-crash] mutating") {
                    // Inside the in-flight commit: PBKDF runs before the
                    // inactive slot is written, so a short pause is still
                    // mid-mutate and the previous slot stays authoritative.
                    std::thread::sleep(Duration::from_millis(250));
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
    let serial1 = std::fs::read_to_string(serial_path).unwrap_or_default();
    let (code2, serial2) = boot_once_with_galfs(
        &image.bios,
        &galfs_path,
        &image.name,
        GalfsDiskCache::Writethrough,
        GalfsBackend::IdeSlave,
    );
    let _ = std::fs::remove_file(&galfs_path);
    (serial1, code2, serial2)
}

/// One boot with a fresh zeroed GALF image on the IDE slave.
pub fn boot_galfs_once(image: &Image) -> (Option<i32>, String) {
    let galfs_path = scratch_path(
        &format!("galfs-once-{}", image.name.replace('-', "_")),
        "img",
    );
    std::fs::write(&galfs_path, vec![0u8; GALFS_IMG_BYTES]).expect("create galfs.img");
    let result = boot_once_with_galfs(
        &image.bios,
        &galfs_path,
        &image.name,
        GalfsDiskCache::Writethrough,
        GalfsBackend::IdeSlave,
    );
    let _ = std::fs::remove_file(&galfs_path);
    result
}

/// One boot of `image` with a fresh 1 MiB virtio-blk disk on the given
/// transport (`-M q35`, `cache=writethrough`). Returns `(exit, serial)`.
pub fn boot_galfs_once_virtio(image: &Image, legacy: bool) -> (Option<i32>, String) {
    let galfs_path = scratch_path(
        &format!("galfs-virtio-{}", image.name.replace('-', "_")),
        "img",
    );
    std::fs::write(&galfs_path, vec![0u8; GALFS_IMG_BYTES]).expect("create galfs.img");
    let backend = if legacy {
        GalfsBackend::VirtioLegacy
    } else {
        GalfsBackend::VirtioPci
    };
    let result = boot_once_with_galfs(
        &image.bios,
        &galfs_path,
        &image.name,
        GalfsDiskCache::Writethrough,
        backend,
    );
    let _ = std::fs::remove_file(&galfs_path);
    result
}

/// Boots `image` headless until it exits or the timeout elapses.
///
/// Returns the QEMU exit code (see [`QEMU_EXIT_SUCCESS`] / [`QEMU_EXIT_FAILED`];
/// `None` means timeout/kill) and everything the guest wrote to COM1.
pub fn boot(image: &Image) -> (Option<i32>, String) {
    boot_for(image, TEST_TIMEOUT)
}

/// Like [`boot`], with `-smp N`. The rest of the suite stays at 2.
pub fn boot_smp(image: &Image, smp: u8) -> (Option<i32>, String) {
    let serial_path = serial_log_path(&format!("{}-smp{}", image.name, smp));
    let cmd = qemu_command_opts(
        &image.bios,
        &serial_path,
        "q35",
        true,
        true,
        smp,
        None,
        true,
    );
    run_qemu(cmd, &serial_path, TEST_TIMEOUT)
}

/// Like [`boot`], with an explicit deadline. Milestone 72's compiler
/// boot is longer than the 60 second suite default.
pub fn boot_for(image: &Image, timeout: Duration) -> (Option<i32>, String) {
    let serial_path = serial_log_path(&image.name);
    let cmd = qemu_command(&image.bios, &serial_path);
    run_qemu(cmd, &serial_path, timeout)
}

/// Like [`boot`], with qemu-xhci and a USB keyboard attached.
pub fn boot_xhci(image: &Image) -> (Option<i32>, String) {
    let serial_path = serial_log_path(&image.name);
    let mut cmd = qemu_command(&image.bios, &serial_path);
    attach_xhci(&mut cmd);
    run_qemu(cmd, &serial_path, TEST_TIMEOUT)
}

fn run_qemu(mut cmd: Command, serial_path: &Path, timeout: Duration) -> (Option<i32>, String) {
    let mut child = cmd
        .spawn()
        .expect("failed to launch qemu-system-x86_64 (install qemu-desktop)");

    let deadline = Instant::now() + timeout;
    let code = loop {
        match child.try_wait().expect("try_wait failed") {
            Some(status) => break status.code(),
            None if Instant::now() > deadline => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            None => std::thread::sleep(Duration::from_millis(100)),
        }
    };
    // QEMU's own errors (for diagnosing startup failures in assertions).
    let mut qemu_err = String::new();
    if let Some(mut stderr) = child.stderr.take() {
        let _ = stderr.read_to_string(&mut qemu_err);
    }

    let serial = std::fs::read_to_string(serial_path).unwrap_or_default();
    let serial = if serial.is_empty() && code.is_none() {
        format!("(qemu stderr: {qemu_err})")
    } else {
        serial
    };
    (code, serial)
}

/// Boots `image` with a TPM 2.0 CRB device backed by `swtpm`.
///
/// The socket and state directory are removed before return. `swtpm`
/// must be on `PATH`.
pub fn boot_with_tpm(image: &Image) -> (Option<i32>, String) {
    let dir = scratch_path("swtpm", "dir");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("swtpm state dir");
    let sock = dir.join("swtpm.sock");
    let mut swtpm = Command::new("swtpm")
        .arg("socket")
        .arg("--tpm2")
        .arg("--tpmstate")
        .arg(format!("dir={}", dir.display()))
        .arg("--ctrl")
        .arg(format!("type=unixio,path={}", sock.display()))
        .arg("--flags")
        .arg("startup-clear")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("swtpm socket");
    let ready = Instant::now() + Duration::from_secs(5);
    while !sock.exists() {
        if Instant::now() > ready {
            let _ = swtpm.kill();
            panic!("swtpm socket did not appear at {}", sock.display());
        }
        std::thread::sleep(Duration::from_millis(20));
    }

    let serial_path = serial_log_path(&format!("{}-tpm", image.name));
    let mut cmd = qemu_command(&image.bios, &serial_path);
    cmd.arg("-chardev")
        .arg(format!("socket,id=chrtpm,path={}", sock.display()))
        .arg("-tpmdev")
        .arg("emulator,id=tpm0,chardev=chrtpm")
        .arg("-device")
        .arg("tpm-crb,tpmdev=tpm0");
    let mut child = cmd.spawn().expect("qemu with tpm-crb");
    let deadline = Instant::now() + TEST_TIMEOUT;
    let code = loop {
        match child.try_wait().expect("try_wait failed") {
            Some(status) => break status.code(),
            None if Instant::now() > deadline => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            None => std::thread::sleep(Duration::from_millis(100)),
        }
    };
    let _ = swtpm.kill();
    let _ = swtpm.wait();
    let _ = std::fs::remove_dir_all(&dir);
    let serial = std::fs::read_to_string(serial_path).unwrap_or_default();
    (code, serial)
}

/// Boots the main image with COM1 on a Unix socket and types a login.
///
/// No data disk, so the seat comes up RAM-only and asks `Login as:`
/// directly. Returns everything the guest wrote. The caller kills nothing;
/// this function stops QEMU before returning.
pub fn uart_login_serial(image: &Image) -> String {
    use std::io::Write;
    use std::os::unix::net::UnixStream;

    let sock_path = scratch_path("uart", "sock");

    let mut cmd = Command::new("qemu-system-x86_64");
    cmd.arg("-M")
        .arg("q35")
        .arg("-drive")
        .arg(format!(
            "format=raw,file={},if=ide,index=0,snapshot=on",
            image.bios
        ))
        .arg("-smp")
        .arg("2");
    apply_accel(&mut cmd);
    cmd.arg("-device").arg("virtio-keyboard-pci");
    cmd.arg("-display")
        .arg("none")
        .arg("-monitor")
        .arg("none")
        .arg("-no-reboot")
        .arg("-serial")
        .arg(format!("unix:{},server=on,wait=off", sock_path.display()))
        .arg("-device")
        .arg("isa-debug-exit,iobase=0xf4,iosize=0x04");
    runner::enable_kernel_log(&mut cmd);
    let mut child = cmd
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("failed to launch qemu-system-x86_64 (uart login)");

    let deadline = Instant::now() + TEST_TIMEOUT;
    let stream = loop {
        if let Some(status) = child.try_wait().expect("try_wait failed") {
            let _ = std::fs::remove_file(&sock_path);
            panic!("qemu exited before the serial socket connected: {status:?}");
        }
        if let Ok(stream) = UnixStream::connect(&sock_path) {
            break stream;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(&sock_path);
            panic!("serial socket never appeared at {}", sock_path.display());
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    stream
        .set_read_timeout(Some(Duration::from_millis(200)))
        .expect("set_read_timeout");

    let mut buf = Vec::new();
    let mut scratch = [0u8; 1024];
    let mut stream = stream;

    // DEL drops the extra `x`, so the name is `owner`. CR is Enter.
    let steps: &[(&str, Option<&[u8]>)] = &[
        ("Login as:", Some(b"ownex\x7fr\r")),
        ("Password:", Some(b"testpass\r")),
        ("owner@galexy>", None),
    ];
    for (needle, then) in steps {
        if !uart_read_until(
            &mut stream,
            &mut buf,
            &mut scratch,
            &mut child,
            needle,
            deadline,
        ) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(&sock_path);
            panic!(
                "{needle} never appeared on COM1; serial:\n{}",
                String::from_utf8_lossy(&buf)
            );
        }
        if let Some(bytes) = then {
            stream.write_all(bytes).expect("write COM1");
        }
    }

    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_file(&sock_path);
    String::from_utf8_lossy(&buf).into_owned()
}

/// Reads the guest's COM1 until `needle` shows up, the deadline passes, or
/// QEMU exits. Timed-out reads are retried; any other I/O error stops.
fn uart_read_until(
    stream: &mut std::os::unix::net::UnixStream,
    buf: &mut Vec<u8>,
    scratch: &mut [u8],
    child: &mut std::process::Child,
    needle: &str,
    deadline: Instant,
) -> bool {
    use std::io::Read;
    while Instant::now() < deadline {
        if child.try_wait().expect("try_wait failed").is_some() {
            return false;
        }
        match stream.read(scratch) {
            Ok(0) => return false,
            Ok(n) => buf.extend_from_slice(&scratch[..n]),
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut => {}
            Err(_) => return false,
        }
        if std::str::from_utf8(buf).unwrap_or("").contains(needle) {
            return true;
        }
    }
    false
}

/// Boots `image` under UEFI (OVMF) and kills the guest after `timeout`,
/// or sooner if the guest exits. Returns the serial output.
pub fn boot_uefi(image: &Image, timeout: Duration) -> String {
    boot_uefi_until(image, timeout, |_| false)
}

/// Like [`boot_uefi`], but returns as soon as `ready` is true.
///
/// The interactive kernel never exits. Waiting out `timeout` after the
/// markers are already in the log does not test anything else.
pub fn boot_uefi_until(image: &Image, timeout: Duration, ready: impl Fn(&str) -> bool) -> String {
    const OVMF_FD_DEFAULT: &str = "/usr/share/ovmf/x64/OVMF.4m.fd";
    let ovmf_fd = std::env::var("OVMF_FD").unwrap_or_else(|_| OVMF_FD_DEFAULT.into());

    let serial_path = serial_log_path(&image.name);
    let mut cmd = qemu_command(&image.uefi, &serial_path);
    cmd.arg("-bios").arg(ovmf_fd);
    let child = cmd.spawn().expect("failed to launch qemu-system-x86_64");
    run_until(child, &serial_path, timeout, &ready)
}

/// UEFI boot on firmware that publishes `EFI_RNG_PROTOCOL`.
///
/// The distro OVMF used by [`boot_uefi`] (Ubuntu 2024.02) does not build
/// that driver, so a `-bios` boot logs `firmware rng protocol absent`
/// and the kernel falls through to `RDSEED`. This helper uses the
/// edk2-stable202605 prebuilt, which does publish the protocol.
/// `OVMF_CODE` and `OVMF_VARS` override the download.
pub fn boot_uefi_rng(image: &Image, timeout: Duration) -> String {
    let (code, vars_src) = rng_ovmf();
    let vars = scratch_path("ovmf-vars", "fd");
    std::fs::copy(&vars_src, &vars).expect("copy OVMF vars");
    let serial_path = serial_log_path(&image.name);
    let mut cmd = qemu_command(&image.uefi, &serial_path);
    cmd.arg("-drive").arg(format!(
        "if=pflash,format=raw,readonly=on,file={}",
        code.display()
    ));
    cmd.arg("-drive")
        .arg(format!("if=pflash,format=raw,file={}", vars.display()));
    let child = cmd.spawn().expect("failed to launch qemu-system-x86_64");
    let serial = run_until(child, &serial_path, timeout, &|_| false);
    let _ = std::fs::remove_file(&vars);
    serial
}

/// edk2-stable202605 x64 code and vars. Split images, not a combined `-bios` ROM.
const OVMF_RNG_URL: &str = "https://github.com/rust-osdev/ovmf-prebuilt/releases/download/edk2-stable202605-r1/edk2-stable202605-r1-bin.tar.xz";
const OVMF_CODE_LEN: u64 = 3_653_632;
const OVMF_VARS_LEN: u64 = 540_672;

fn rng_ovmf() -> (PathBuf, PathBuf) {
    if let (Ok(code), Ok(vars)) = (std::env::var("OVMF_CODE"), std::env::var("OVMF_VARS")) {
        return (PathBuf::from(code), PathBuf::from(vars));
    }
    let dir = std::env::var("CARGO_TARGET_DIR").map_or_else(
        |_| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/ovmf-rng"),
        |dir| PathBuf::from(dir).join("ovmf-rng"),
    );
    let code = dir.join("code.fd");
    let vars = dir.join("vars.fd");
    if file_len(&code) == Some(OVMF_CODE_LEN) && file_len(&vars) == Some(OVMF_VARS_LEN) {
        return (code, vars);
    }
    std::fs::create_dir_all(&dir).expect("ovmf cache dir");
    let tar = dir.join("ovmf.tar.xz");
    let status = Command::new("curl")
        .arg("-fsSL")
        .arg("-o")
        .arg(&tar)
        .arg(OVMF_RNG_URL)
        .status()
        .expect("curl ovmf-prebuilt");
    assert!(status.success(), "curl ovmf-prebuilt exited {status}");
    let status = Command::new("tar")
        .arg("-xJf")
        .arg(&tar)
        .arg("-C")
        .arg(&dir)
        .arg("--strip-components=2")
        .arg("edk2-stable202605-r1-bin/x64/code.fd")
        .arg("edk2-stable202605-r1-bin/x64/vars.fd")
        .status()
        .expect("tar ovmf-prebuilt");
    assert!(status.success(), "tar ovmf-prebuilt exited {status}");
    let _ = std::fs::remove_file(&tar);
    assert_eq!(file_len(&code), Some(OVMF_CODE_LEN), "OVMF code.fd size");
    assert_eq!(file_len(&vars), Some(OVMF_VARS_LEN), "OVMF vars.fd size");
    (code, vars)
}

fn file_len(path: &Path) -> Option<u64> {
    std::fs::metadata(path).ok().map(|meta| meta.len())
}

/// Boots `image` and kills the guest after `timeout`, or sooner when
/// `ready` is true. The interactive kernel never exits on its own.
pub fn boot_liveness_until(
    image: &Image,
    timeout: Duration,
    ready: impl Fn(&str) -> bool,
) -> String {
    let serial_path = serial_log_path(&image.name);
    let child = qemu_command(&image.bios, &serial_path)
        .spawn()
        .expect("failed to launch qemu-system-x86_64");
    run_until(child, &serial_path, timeout, &ready)
}

/// Headless boot with the kernel log left off, the `cargo run` default.
///
/// The suite's other boots publish fw_cfg `opt/galexy.debug`. This one
/// does not, so COM1 is the console mirror only.
pub fn boot_quiet_until(image: &Image, timeout: Duration, ready: impl Fn(&str) -> bool) -> String {
    let serial_path = serial_log_path(&format!("{}-quiet", image.name));
    let child = qemu_command_opts(&image.bios, &serial_path, "q35", true, false, 2, None, true)
        .spawn()
        .expect("failed to launch qemu-system-x86_64");
    run_until(child, &serial_path, timeout, &ready)
}

/// Polls `child` until it exits, `ready` accepts the serial log, or
/// `timeout` elapses, then kills whatever is left.
fn run_until(
    mut child: std::process::Child,
    serial_path: &Path,
    timeout: Duration,
    ready: &dyn Fn(&str) -> bool,
) -> String {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if child.try_wait().expect("try_wait failed").is_some() {
            break;
        }
        if ready(&std::fs::read_to_string(serial_path).unwrap_or_default()) {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    let _ = child.wait();
    std::fs::read_to_string(serial_path).unwrap_or_default()
}

/* ------------- QMP-driven typing (true end-to-end input) ------------- */

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;

/// Headless boot that answers the status-bar queries.
///
/// The guest asks `CSI 18 t` and `CSI 6 n`. This replies with a 24×80
/// terminal whose cursor is on the last row, column 8 — the case where
/// painting the strip on that row would cover the input line. The
/// returned bytes are everything the guest transmitted.
pub fn boot_status_terminal(image: &Image) -> String {
    let sock_path = scratch_path("status", "sock");
    let _ = std::fs::remove_file(&sock_path);

    let mut cmd = Command::new("qemu-system-x86_64");
    cmd.arg("-M")
        .arg("q35")
        .arg("-m")
        .arg("2G")
        .arg("-drive")
        .arg(format!(
            "format=raw,file={},if=ide,index=0,snapshot=on",
            image.bios
        ))
        .arg("-smp")
        .arg("2");
    apply_accel(&mut cmd);
    cmd.arg("-device")
        .arg("virtio-keyboard-pci")
        .arg("-display")
        .arg("none")
        .arg("-monitor")
        .arg("none")
        .arg("-no-reboot")
        .arg("-serial")
        .arg(format!("unix:{},server=on,wait=off", sock_path.display()))
        .arg("-device")
        .arg("isa-debug-exit,iobase=0xf4,iosize=0x04");
    let mut child = cmd
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("failed to launch qemu-system-x86_64 (status terminal)");

    let deadline = Instant::now() + Duration::from_secs(90);
    let stream = loop {
        if child.try_wait().expect("try_wait failed").is_some() {
            let _ = std::fs::remove_file(&sock_path);
            panic!("qemu exited before the status serial socket connected");
        }
        if let Ok(stream) = UnixStream::connect(&sock_path) {
            break stream;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(&sock_path);
            panic!("status serial socket never appeared");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    stream
        .set_read_timeout(Some(Duration::from_millis(50)))
        .expect("status serial read timeout");
    let mut stream = stream;
    let mut raw = Vec::new();
    let mut size_replies = 0usize;
    let mut cursor_replies = 0usize;
    let mut buf = [0u8; 1024];
    while Instant::now() < deadline {
        if child.try_wait().expect("try_wait failed").is_some() {
            break;
        }
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => raw.extend_from_slice(&buf[..n]),
            Err(err)
                if err.kind() == std::io::ErrorKind::WouldBlock
                    || err.kind() == std::io::ErrorKind::TimedOut => {}
            Err(_) => break,
        }
        let size_asks = windows_count(&raw, b"\x1b[18t");
        let cursor_asks = windows_count(&raw, b"\x1b[6n");
        while size_replies < size_asks {
            let _ = stream.write_all(b"\x1b[8;24;80t");
            size_replies += 1;
        }
        while cursor_replies < cursor_asks {
            // Last row, column 8: the input line occupies the status row.
            let _ = stream.write_all(b"\x1b[24;8R");
            cursor_replies += 1;
        }
        let text = String::from_utf8_lossy(&raw);
        if text.contains("\x1b[1;23r")
            && text.contains("\x1b[23;8H")
            && text.contains("F1 | up ")
            && text.contains("\x1b8")
            && status_strip_live_tasks(&text)
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_file(&sock_path);
    String::from_utf8_lossy(&raw).into_owned()
}

/// True when a status-strip paint counted at least one live program.
///
/// The field is `tasks N` (a space, then digits). The `tasks` command
/// prints `tasks:` and does not match.
pub fn status_strip_live_tasks(text: &str) -> bool {
    let mut rest = text;
    while let Some(at) = rest.find("tasks ") {
        let after = &rest[at + "tasks ".len()..];
        let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.parse::<u32>().ok().is_some_and(|n| n > 0) {
            return true;
        }
        rest = &rest[at + "tasks ".len()..];
    }
    false
}

fn windows_count(haystack: &[u8], needle: &[u8]) -> usize {
    if needle.is_empty() || haystack.len() < needle.len() {
        return 0;
    }
    haystack
        .windows(needle.len())
        .filter(|window| *window == needle)
        .count()
}

/// Types `qcodes` into the guest through QEMU's QMP `send-key`, asserting
/// each key was accepted (QMP replies `{"return":{}}` per command).
///
/// Reads replies through the SAME buffered reader the handshake used — a
/// second reader over the same socket would race bytes with the first and
/// silently desynchronize the command/reply stream.
///
/// ASYNC EVENTS: QMP interleaves `{"event": ...}` lines (e.g. RTC_CHANGE
/// under OVMF) between replies — the reply read loops until an actual
/// reply line (`return`/`error`), skipping events (which must NOT be
/// silently dropped from the stream's perspective: they are just consumed,
/// exactly as the greeting/handshake reader does).
pub fn qmp_send_keys(reader: &mut BufReader<UnixStream>, qcodes: &[&str]) {
    for code in qcodes {
        // `shift+dot` is one chord (`>`). A code with no `+` is a single key.
        let keys = code
            .split('+')
            .map(|part| format!("{{\"type\":\"qcode\",\"data\":\"{part}\"}}"))
            .collect::<Vec<_>>()
            .join(",");
        let cmd = format!("{{\"execute\":\"send-key\",\"arguments\":{{\"keys\":[{keys}]}}}}\n");
        reader
            .get_mut()
            .write_all(cmd.as_bytes())
            .expect("QMP: send-key write failed");
        // Read lines until an actual reply; skip async event lines.
        loop {
            let mut reply = String::new();
            reader
                .read_line(&mut reply)
                .expect("QMP: send-key reply read failed");
            if reply.contains("\"event\"") {
                continue; // async event, not the reply for our command
            }
            assert!(
                reply.contains("\"return\"") || reply.contains("\"error\""),
                "QMP send-key '{code}' got no reply (stream desync?): {reply}"
            );
            assert!(
                !reply.contains("\"error\""),
                "QMP send-key '{code}' rejected: {reply}"
            );
            break;
        }
    }
}

/// Reads QMP responses until `needle` appears (with a deadline). QMP emits
/// one JSON line per command; the greeting includes `"QMP"`.
fn qmp_read_until(reader: &mut BufReader<UnixStream>, needle: &[u8], deadline: Instant) -> bool {
    let mut seen = String::new();
    loop {
        if Instant::now() > deadline {
            return false;
        }
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) => return false, // EOF: QEMU died
            Ok(_) => seen.push_str(&line),
            Err(ref e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                std::thread::sleep(Duration::from_millis(20));
                continue;
            }
            Err(_) => return false,
        }
        if seen.as_bytes().windows(needle.len()).any(|w| w == needle) {
            return true;
        }
    }
}

/// Drops the headless status strip and the host-size query.
///
/// The strip is one cursor-save / cursor-restore burst (`ESC 7` … `ESC 8`)
/// with no newline, so it lands in the middle of whatever line the console
/// was writing — including `Password:`. The size and cursor queries are
/// CSI, as is the sequence that parks the input line above the strip.
pub fn strip_host_chrome(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == 0x1b {
            if let Some(n) = chrome_span(&bytes[i..]) {
                i += n;
                continue;
            }
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

fn chrome_span(bytes: &[u8]) -> Option<usize> {
    if bytes.len() >= 2 && bytes[0] == 0x1b && bytes[1] == b'7' {
        let window = bytes.len().min(512);
        let mut j = 2;
        while j + 1 < window {
            if bytes[j] == 0x1b && bytes[j + 1] == b'8' {
                return Some(j + 2);
            }
            j += 1;
        }
    }
    // Index: the status row scrolls the input line up once.
    if bytes.len() >= 2 && bytes[0] == 0x1b && bytes[1] == b'D' {
        return Some(2);
    }
    // CSI, including the size query, the cursor query, and the park.
    if bytes.len() >= 2 && bytes[0] == 0x1b && bytes[1] == b'[' {
        let mut j = 2;
        let limit = bytes.len().min(j + 32);
        while j < limit {
            let b = bytes[j];
            if (0x40..=0x7e).contains(&b) {
                return Some(j + 1);
            }
            if !(0x20..=0x3f).contains(&b) {
                return None;
            }
            j += 1;
        }
    }
    None
}

/// Shell transcript with kernel timestamp lines and NUL padding removed.
///
/// Kernel `serial_println!` prefixes lines with `Ns: …` (uptime seconds).
/// Those can splice into the middle of an echoed key, and the serial file
/// can contain a run of NULs. Either one pulls a single-character cursor
/// past the prompt. Indexes into this string stay stable as the log grows:
/// only shell and boot text remain, in order.
fn typing_visible(raw: &str) -> String {
    let raw = strip_host_chrome(raw);
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == 0 {
            i += 1;
            continue;
        }
        // Strip the `Ns: ` uptime prefix but keep the payload so markers
        // like `[tty] 2` still sync. Dropping the whole line broke F-key
        // console-switch e2e after write-back made Cap-wait finish quickly.
        if is_uptime_log_prefix(bytes, i) {
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if bytes[i..].starts_with(b"s: ") {
                i += 3;
            }
            continue;
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

/// True when `bytes[i..]` starts a line with `Ns: ` (kernel serial uptime
/// prefix). A digit run in the middle of a line is user text: `zed-669s:`
/// is `zed-66` glued to the next log, not an uptime of 69 seconds.
fn is_uptime_log_prefix(bytes: &[u8], i: usize) -> bool {
    if i > 0 {
        let prev = bytes[i - 1];
        if prev != b'\n' && prev != b'\r' && prev != 0x0c {
            return false;
        }
    }
    let mut j = i;
    if j >= bytes.len() || !bytes[j].is_ascii_digit() {
        return false;
    }
    while j < bytes.len() && bytes[j].is_ascii_digit() {
        j += 1;
    }
    bytes[j..].starts_with(b"s: ")
}

/// Boots the interactive kernel with a QMP monitor; once the machine is
/// up, waits for `ready_marker` in serial (proves the shell's key consumer
/// is live), then types the `sync_pairs` — each `(qcode, echo)` pair is a
/// send-key followed by a wait for the guest's ECHO of that key on COM1
/// (the shell mirrors typed keys to serial). Syncing per key is REQUIRED:
/// pacing injection in wall time while the guest drains at TCG speed
/// overflows QEMU's 16-deep PS/2 queue and silently drops tail keystrokes
/// under host load. The last pair's `echo` may be a completion marker
/// (e.g. the program's output) instead of a typed char. Finally waits for
/// `final_marker` (kernel-side async work — tombstone/reap — lags the
/// last program output by a scheduling quantum or two under slow TCG).
/// Kills the guest at `timeout`. Returns the full serial output.
pub fn boot_and_type(
    image: &Image,
    sync_pairs: &[(&str, &str)],
    ready_marker: &str,
    final_marker: &str,
    key_delay: Duration,
    timeout: Duration,
) -> String {
    boot_and_type_on(
        image.bios.clone(),
        false,
        true,
        sync_pairs,
        ready_marker,
        final_marker,
        key_delay,
        timeout,
    )
}

/// Like [`boot_and_type`], and QEMU forwards host TCP `port` to the guest.
///
/// The suite's other boots do not publish that forward. This one is how
/// a host client reaches the listener `serve` attached.
pub fn boot_and_type_fwd(
    image: &Image,
    sync_pairs: &[(&str, &str)],
    ready_marker: &str,
    final_marker: &str,
    key_delay: Duration,
    timeout: Duration,
    port: u16,
) -> String {
    let serial_path = serial_log_path("typing-fwd");
    let cmd = qemu_command_opts(
        &image.bios,
        &serial_path,
        "q35",
        true,
        true,
        2,
        Some((port, port)),
        true,
    );
    boot_and_type_cmd(
        cmd,
        &serial_path,
        sync_pairs,
        ready_marker,
        final_marker,
        key_delay,
        timeout,
    )
}

/// Like [`boot_and_type`], with the CMOS clock held at `rtc`.
///
/// `1990-01-01` is outside the years the chip may seed, so `Date` stays
/// unset until something sets it.
pub fn boot_and_type_rtc(
    image: &Image,
    sync_pairs: &[(&str, &str)],
    ready_marker: &str,
    final_marker: &str,
    key_delay: Duration,
    timeout: Duration,
    rtc: &str,
) -> String {
    let serial_path = serial_log_path("typing-rtc");
    let mut cmd = qemu_command_opts(&image.bios, &serial_path, "q35", true, true, 2, None, true);
    cmd.arg("-rtc").arg(rtc);
    boot_and_type_cmd(
        cmd,
        &serial_path,
        sync_pairs,
        ready_marker,
        final_marker,
        key_delay,
        timeout,
    )
}

/// Like [`boot_and_type_fwd`], with the host port and the guest port
/// different. The serial log is named `typing-ssh`.
pub fn boot_and_type_ssh(
    image: &Image,
    sync_pairs: &[(&str, &str)],
    ready_marker: &str,
    final_marker: &str,
    key_delay: Duration,
    timeout: Duration,
    host_port: u16,
    guest_port: u16,
) -> String {
    let serial_path = serial_log_path("typing-ssh");
    let cmd = qemu_command_opts(
        &image.bios,
        &serial_path,
        "q35",
        true,
        true,
        2,
        Some((host_port, guest_port)),
        true,
    );
    boot_and_type_cmd(
        cmd,
        &serial_path,
        sync_pairs,
        ready_marker,
        final_marker,
        key_delay,
        timeout,
    )
}

/// Like [`boot_and_type`], on a host tap instead of QEMU user networking.
pub fn boot_and_type_tap(
    image: &Image,
    sync_pairs: &[(&str, &str)],
    ready_marker: &str,
    final_marker: &str,
    key_delay: Duration,
    timeout: Duration,
    ifname: &str,
) -> String {
    let serial_path = serial_log_path("typing-tap");
    let mut cmd = qemu_command_opts(&image.bios, &serial_path, "q35", true, true, 2, None, false);
    attach_tap_net(&mut cmd, ifname);
    boot_and_type_cmd(
        cmd,
        &serial_path,
        sync_pairs,
        ready_marker,
        final_marker,
        key_delay,
        timeout,
    )
}

/// Like [`boot_and_type`], but with no virtio-keyboard so QMP keys hit the i8042.
pub fn boot_and_type_ps2(
    image: &Image,
    sync_pairs: &[(&str, &str)],
    ready_marker: &str,
    final_marker: &str,
    key_delay: Duration,
    timeout: Duration,
) -> String {
    boot_and_type_on(
        image.bios.clone(),
        false,
        false,
        sync_pairs,
        ready_marker,
        final_marker,
        key_delay,
        timeout,
    )
}

/// UEFI variant of [`boot_and_type`]: boots the image's UEFI disk under
/// OVMF with a QMP monitor (same typing discipline, same marker syncs).
pub fn boot_and_type_uefi(
    image: &Image,
    sync_pairs: &[(&str, &str)],
    ready_marker: &str,
    final_marker: &str,
    key_delay: Duration,
    timeout: Duration,
) -> String {
    boot_and_type_on(
        image.uefi.clone(),
        true,
        true,
        sync_pairs,
        ready_marker,
        final_marker,
        key_delay,
        timeout,
    )
}

/// Kills the guest if a typing test panics before its normal teardown.
struct KillOnDrop(std::process::Child);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl std::ops::Deref for KillOnDrop {
    type Target = std::process::Child;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for KillOnDrop {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// Shared body: boots `img_path` (BIOS unless `uefi`, which adds `-bios
/// OVMF`), QMP monitor attached, types with per-key echo syncs.
#[allow(clippy::too_many_arguments)]
fn boot_and_type_on(
    img_path: String,
    uefi: bool,
    virtio_kbd: bool,
    sync_pairs: &[(&str, &str)],
    ready_marker: &str,
    final_marker: &str,
    key_delay: Duration,
    timeout: Duration,
) -> String {
    let serial_path = serial_log_path("typing");
    let mut cmd = qemu_command_opts(
        &img_path,
        &serial_path,
        "q35",
        virtio_kbd,
        true,
        2,
        None,
        true,
    );
    if uefi {
        const OVMF_FD_DEFAULT: &str = "/usr/share/ovmf/x64/OVMF.4m.fd";
        let ovmf_fd = std::env::var("OVMF_FD").unwrap_or_else(|_| OVMF_FD_DEFAULT.into());
        cmd.arg("-bios").arg(ovmf_fd);
    }
    boot_and_type_cmd(
        cmd,
        &serial_path,
        sync_pairs,
        ready_marker,
        final_marker,
        key_delay,
        timeout,
    )
}

/// Like [`boot_and_type`], with qemu-xhci, a USB keyboard, and a tablet.
/// The virtio keyboard stays off so `sendkey` reaches only the USB keyboard.
#[allow(clippy::too_many_arguments)]
pub fn boot_and_type_usb(
    image: &Image,
    sync_pairs: &[(&str, &str)],
    ready_marker: &str,
    final_marker: &str,
    key_delay: Duration,
    timeout: Duration,
) -> String {
    let serial_path = serial_log_path("typing-usb");
    // No virtio keyboard and no i8042, so the monitor's keys arrive only
    // through usb-kbd. The guest still falls through `keyboard::init`
    // when virtio-input is absent; the controller reads return 0xff.
    let mut cmd = qemu_command_opts(
        &image.bios,
        &serial_path,
        "q35,i8042=off",
        false,
        true,
        2,
        None,
        true,
    );
    attach_xhci(&mut cmd);
    boot_and_type_cmd(
        cmd,
        &serial_path,
        sync_pairs,
        ready_marker,
        final_marker,
        key_delay,
        timeout,
    )
}

/// Like [`boot_and_type`], but with `galfs_path` attached as the virtio-blk
/// data disk WITHOUT a snapshot: the guest's commits persist, so a second
/// call with the same path boots the volume the first one wrote. This is
/// the production `cargo run` shape (`-M q35`, virtio-blk, virtio-keyboard,
/// 2 CPUs) driven by typed keys — the interactive path a test kernel never
/// takes (galexy.os#86).
#[allow(clippy::too_many_arguments)]
pub fn boot_and_type_galfs(
    image: &Image,
    galfs_path: &Path,
    sync_pairs: &[(&str, &str)],
    ready_marker: &str,
    final_marker: &str,
    key_delay: Duration,
    timeout: Duration,
) -> String {
    let serial_path = serial_log_path("typing-galfs");
    let cmd = qemu_command_with_galfs(
        &image.bios,
        galfs_path,
        &serial_path,
        GalfsDiskCache::Writethrough,
        GalfsBackend::VirtioPci,
    );
    boot_and_type_cmd(
        cmd,
        &serial_path,
        sync_pairs,
        ready_marker,
        final_marker,
        key_delay,
        timeout,
    )
}

/// Fresh zeroed galfs image for a typing test (same size the runner's
/// `cargo run` creates).
pub fn fresh_galfs_image(tag: &str) -> std::path::PathBuf {
    let path = scratch_path(&format!("galfs-{tag}"), "img");
    std::fs::write(&path, vec![0u8; GALFS_IMG_BYTES]).expect("create galfs image");
    path
}

/// The typing engine behind [`boot_and_type`] and friends: `cmd` is a
/// fully built QEMU command whose COM1 goes to `serial_path`.
fn boot_and_type_cmd(
    mut cmd: Command,
    serial_path: &Path,
    sync_pairs: &[(&str, &str)],
    ready_marker: &str,
    final_marker: &str,
    key_delay: Duration,
    timeout: Duration,
) -> String {
    let sock = scratch_path("qmp", "sock");

    cmd.arg("-qmp")
        .arg(format!("unix:{},server,nowait", sock.display()));
    let mut child = KillOnDrop(
        cmd.spawn()
            .expect("failed to launch qemu-system-x86_64 (QMP typing test)"),
    );

    let deadline = Instant::now() + timeout;
    // QMP server comes up as QEMU starts the machine; retry-connect until
    // the deadline.
    let stream = loop {
        if Instant::now() > deadline {
            panic!("QMP socket never appeared: {}", sock.display());
        }
        match UnixStream::connect(&sock) {
            Ok(s) => break s,
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    };
    stream
        .set_read_timeout(Some(Duration::from_millis(250)))
        .expect("QMP: read timeout");
    let mut reader = BufReader::new(stream);

    // Handshake: hello contains "QMP"; capabilities ack contains "return".
    assert!(
        qmp_read_until(&mut reader, b"\"QMP\"", deadline),
        "QMP greeting missing"
    );
    reader
        .get_mut()
        .write_all(b"{\"execute\":\"qmp_capabilities\"}\n")
        .expect("QMP: capabilities write failed");
    assert!(
        qmp_read_until(&mut reader, b"\"return\"", deadline),
        "QMP capabilities not acknowledged"
    );

    // Wait for the kernel to finish init (serial marker) — typing before
    // the consumer loop exists loses keystrokes.
    loop {
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!(
                "ready marker '{ready_marker}' never appeared; serial:\n{}",
                std::fs::read_to_string(serial_path).unwrap_or_default()
            );
        }
        if std::fs::read_to_string(serial_path)
            .map(|s| s.contains(ready_marker))
            .unwrap_or(false)
        {
            break;
        }
        if child.try_wait().expect("try_wait failed").is_some() {
            panic!("guest exited before the ready marker '{ready_marker}'");
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    // Type, syncing each key on the guest's echo of it (serial, with
    // heartbeats and NUL padding stripped). The cursor advances
    // monotonically. Single-char echoes can still false-match the boot
    // log; that only makes one sync complete a beat early. A longer
    // marker may overlap the cursor when earlier keys already consumed
    // its prefix.
    let mut seen = 0usize;
    'keys: for (qcode, echo) in sync_pairs {
        qmp_send_keys(&mut reader, &[qcode]);
        std::thread::sleep(key_delay);
        loop {
            if Instant::now() > deadline {
                let serial =
                    typing_visible(&std::fs::read_to_string(serial_path).unwrap_or_default());
                let lo = seen.saturating_sub(400).min(serial.len());
                let hi = (seen + 200).min(serial.len());
                panic!(
                    "echo '{echo}' never appeared after key '{qcode}' (seen {seen}/{}):\n{}",
                    serial.len(),
                    &serial[lo..hi]
                );
            }
            // Read the log before treating exit as failure. Shutdown
            // powers the machine off on the last key, and the echo is
            // already in the file when QEMU's process is gone.
            let raw = std::fs::read_to_string(serial_path).unwrap_or_default();
            let exited = child.try_wait().expect("try_wait failed").is_some();
            let data = typing_visible(&raw);
            // A multi-byte marker may start before `seen` (the per-key
            // cursor already ate its first characters) and finish after.
            // Accept the earliest match that ends past the cursor.
            let start = seen.saturating_sub(echo.len().saturating_sub(1));
            let start = start.min(data.len());
            if let Some(at) = data[start..].find(echo) {
                seen = start + at + echo.len();
                if exited {
                    break 'keys;
                }
                break;
            }
            if exited {
                panic!("guest exited mid-typing (key '{qcode}'); serial:\n{raw}");
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    // Wait for the kernel-side completion marker (async: the exit handoff
    // + reaper run on the rotation's schedule, not synchronously with the
    // program's output).
    if !final_marker.is_empty() {
        loop {
            if Instant::now() > deadline {
                panic!(
                    "final marker '{final_marker}' never appeared; serial tail:\n{}",
                    std::fs::read_to_string(serial_path).unwrap_or_default()
                );
            }
            let serial = std::fs::read_to_string(serial_path).unwrap_or_default();
            if serial.contains(final_marker) {
                break;
            }
            if child.try_wait().expect("try_wait failed").is_some() {
                panic!("guest exited before the final marker '{final_marker}'; serial:\n{serial}");
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_file(&sock);
    std::fs::read_to_string(serial_path).unwrap_or_default()
}

#[test]
fn strip_host_chrome_keeps_the_password_line() {
    let raw = "Password: *\u{1b}[6n\u{1b}[24;8H\u{1b}D\u{1b}7\u{1b}[24;1H\u{1b}[7mF1 | up 1.0s | heap 12/1024K\u{1b}[0m\u{1b}8*\nLogin as:\u{1b}[18t";
    assert_eq!(strip_host_chrome(raw), "Password: **\nLogin as:");
}
