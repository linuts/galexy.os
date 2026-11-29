//! Boot-level integration tests: each boots a galexy.os kernel image in
//! headless QEMU and asserts on the exit code and COM1 output.

mod common;

use common::{
    boot, boot_and_type, boot_and_type_fwd, boot_and_type_ps2, boot_and_type_rtc,
    boot_and_type_ssh, boot_and_type_tap, boot_and_type_uefi, boot_and_type_usb, boot_for,
    boot_galfs_once, boot_galfs_once_virtio, boot_liveness_until, boot_quiet_until,
    boot_status_terminal, boot_uefi, boot_uefi_rng, boot_uefi_until, boot_with_galfs,
    boot_with_galfs_both_corrupt, boot_with_galfs_cache, boot_with_galfs_crash,
    boot_with_galfs_part, boot_with_galfs_recover, boot_with_galfs_torn, boot_with_galfs_virtio,
    boot_with_galfs_virtio_legacy, boot_with_tpm, boot_xhci, image, strip_host_chrome,
    uart_login_serial, use_kvm, GalfsDiskCache, GALFS_PART_BYTE_OFF, QEMU_EXIT_SUCCESS,
};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[test]
fn test_kernel_runs_and_passes() {
    let (code, serial) = boot(&image("test-basic"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-basic should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-basic] passed"),
        "test-basic success marker missing; serial:\n{serial}"
    );
}

#[test]
fn should_panic_kernel_exits_successfully() {
    let (code, serial) = boot(&image("test-should-panic"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "expected panic should map to Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[PANIC]"),
        "panic report missing from serial:\n{serial}"
    );
}

#[test]
fn memory_test_passes() {
    let (code, serial) = boot(&image("test-memory"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-memory should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-memory] passed"),
        "test-memory success marker missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("[mm] frame allocator ready"),
        "frame allocator init marker missing; serial:\n{serial}"
    );
}

#[test]
fn paging_test_passes() {
    let (code, serial) = boot(&image("test-paging"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-paging should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-paging] page fault fired as expected"),
        "unmapped-access fault marker missing; serial:\n{serial}"
    );
}

#[test]
fn heap_test_passes() {
    let (code, serial) = boot(&image("test-heap"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-heap should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-heap] passed"),
        "test-heap success marker missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("[heap] ready"),
        "heap init marker missing; serial:\n{serial}"
    );
}

#[test]
fn shutdown_test_powers_off() {
    let (code, serial) = boot(&image("test-shutdown"));
    assert!(
        serial.contains("[test-shutdown] powering off"),
        "shutdown never started; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[PANIC]"),
        "shutdown returned; serial:\n{serial}"
    );
    assert!(
        code.is_some(),
        "QEMU did not exit after shutdown; serial:\n{serial}"
    );
}

#[test]
fn reboot_test_resets() {
    let (code, serial) = boot(&image("test-reboot"));
    assert!(
        serial.contains("[test-reboot] resetting"),
        "reboot never started; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[PANIC]"),
        "reboot returned; serial:\n{serial}"
    );
    assert!(
        code.is_some(),
        "QEMU did not exit after reboot; serial:\n{serial}"
    );
}

#[test]
fn acpi_test_passes() {
    // MADT discovery is architecture truth for both boot paths: run it on
    // the BIOS image AND the UEFI image (OVMF's tables must parse too).
    let (code, serial) = boot(&image("test-acpi"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-acpi should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-acpi] passed"),
        "test-acpi success marker missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("[acpi] madt ready"),
        "MADT discovery marker missing; serial:\n{serial}"
    );

    // The UEFI image boots OVMF; its tables must validate the same way.
    let mut last = String::new();
    for _ in 0..3 {
        last = boot_uefi(&image("test-acpi"), Duration::from_secs(30));
        if last.contains("[test-acpi] passed") {
            break;
        }
    }
    assert!(
        last.contains("[test-acpi] passed"),
        "test-acpi under UEFI never passed after 3 attempts; serial:\n{last}"
    );
}

#[test]
fn apic_test_passes() {
    let (code, serial) = boot(&image("test-apic"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-apic should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-apic] passed"),
        "test-apic success marker missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("[apic] lapic up"),
        "LAPIC enable marker missing; serial:\n{serial}"
    );
    // `-cpu max,+x2apic` requests the MSR path. TCG keeps the bit only when
    // the accelerator implements x2APIC (QEMU 9+). Older TCG strips it and
    // the guest must stay on xAPIC. `bin/test-apic` asserts that match.
    if serial.contains("[apic] x2apic enabled") {
        assert!(
            serial.contains("detected mode: X2Apic"),
            "x2APIC was enabled but the guest stayed off the MSR path; serial:\n{serial}"
        );
    } else {
        assert!(
            serial.contains("[apic] x2apic not enumerated"),
            "missing x2APIC decision; serial:\n{serial}"
        );
        assert!(
            serial.contains("detected mode: XApic"),
            "no x2APIC bit must stay on MMIO; serial:\n{serial}"
        );
    }
    // TSC-deadline is selected when CPUID.1 ECX bit 24 is set. Current QEMU
    // TCG does not enumerate that bit, so the suite observes one-shot mode.
    // `bin/test-apic` checks the LVT against the same bit.
    if serial.contains("timer tsc-deadline") {
        assert!(
            serial.contains("timer ticking"),
            "TSC-deadline timer did not fire; serial:\n{serial}"
        );
    } else {
        assert!(
            serial.contains("timer oneshot"),
            "one-shot timer was not selected; serial:\n{serial}"
        );
    }
    assert!(
        serial.contains("[pci] ecam"),
        "q35 boot must use PCIe ECAM; serial:\n{serial}"
    );
    assert!(
        serial.contains("[kbd] virtio-input"),
        "virtio-keyboard was not claimed; serial:\n{serial}"
    );
    if serial.contains("8259=no") {
        assert!(
            serial.contains("remap skipped"),
            "FADT reported no 8259 but the PIC was remapped; serial:\n{serial}"
        );
    } else {
        assert!(
            serial.contains("remapped + fully masked"),
            "8259 present or assumed must be remapped and masked; serial:\n{serial}"
        );
    }
}

#[test]
fn heap_grow_test_passes() {
    let (code, serial) = boot(&image("test-heapgrow"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-heapgrow should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-heapgrow] passed"),
        "test-heapgrow success marker missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("[heap] grown:"),
        "heap growth marker missing; serial:\n{serial}"
    );
}

#[test]
fn screen_test_passes() {
    let (code, serial) = boot(&image("test-screen"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-screen should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-screen] passed"),
        "test-screen success marker missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("\u{1b}[31mZ"),
        "console did not mirror the CSI bytes to serial:\n{serial}"
    );
    // Ctrl+Up scrolls the cell grid. COM1 is a write mirror, so the
    // older row has to be redrawn or a headless shell never moves.
    assert!(
        serial.contains("\u{1b}[?1049h"),
        "headless scroll did not open a view on COM1:\n{serial}"
    );
    assert!(
        serial.contains("\u{1b}[1;1H B"),
        "headless Ctrl+Up did not show the scrolled row on COM1:\n{serial}"
    );
    assert!(
        serial.contains("\u{1b}[?1049l"),
        "headless scroll did not return COM1 to the live transcript:\n{serial}"
    );
}

#[test]
fn audit_console_test_passes() {
    let (code, serial) = boot(&image("test-audit"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-audit should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-audit] passed"),
        "test-audit success marker missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("[kbd] queue full"),
        "keyboard overflow must warn on serial; serial:\n{serial}"
    );
}

#[test]
fn sched_test_passes() {
    let (code, serial) = boot(&image("test-sched"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-sched should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-sched] passed"),
        "test-sched success marker missing; serial:\n{serial}"
    );
}

#[test]
fn preempt_test_passes() {
    let (code, serial) = boot(&image("test-preempt"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-preempt should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-preempt] passed"),
        "test-preempt success marker missing; serial:\n{serial}"
    );
}

#[test]
fn cloneroot_test_passes() {
    let (code, serial) = boot(&image("test-cloneroot"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-cloneroot should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-cloneroot] passed"),
        "test-cloneroot success marker missing; serial:\n{serial}"
    );
}

#[test]
fn freshl4_test_passes() {
    let (code, serial) = boot(&image("test-freshl4"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-freshl4 should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-freshl4] passed"),
        "test-freshl4 success marker missing; serial:\n{serial}"
    );
}

#[test]
fn reuse_test_passes() {
    let (code, serial) = boot(&image("test-reuse"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-reuse should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-reuse] keeper live, exited 80"),
        "test-reuse live-name marker missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-reuse] passed"),
        "test-reuse success marker missing; serial:\n{serial}"
    );
}

#[test]
fn threadexit_test_passes() {
    let (code, serial) = boot(&image("test-threadexit"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-threadexit should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-threadexit] passed"),
        "test-threadexit success marker missing; serial:\n{serial}"
    );
    // Per-CPU reaping (SMP M18): the three exits can be reaped in chunks
    // per owner CPU (any split of 3, e.g. "reaped 3" or "reaped 1" twice).
    let total: usize = serial
        .lines()
        .filter_map(|l| {
            let idx = l.find("reaped ")?;
            let rest = &l[idx + "reaped ".len()..];
            let word = rest.split(' ').next()?;
            word.parse::<usize>().ok()
        })
        .sum();
    assert!(
        total == 3,
        "reaper freed {} stack(s) across CPUs; serial:\n{serial}",
        total
    );
}

#[test]
fn rings_test_passes() {
    let (code, serial) = boot(&image("test-rings"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-rings should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-rings] passed"),
        "test-rings success marker missing; serial:\n{serial}"
    );
}

#[test]
fn userpreempt_test_passes() {
    let (code, serial) = boot(&image("test-userpreempt"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-userpreempt should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-userpreempt] passed"),
        "test-userpreempt success marker missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("ready (own tree cr3="),
        "user task spawn marker missing; serial:\n{serial}"
    );
}

#[test]
fn syscall_test_passes() {
    let (code, serial) = boot(&image("test-syscall"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-syscall should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-syscall] passed"),
        "test-syscall success marker missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("SYSCALL/SYSRET live"),
        "syscall MSR init marker missing; serial:\n{serial}"
    );
}

#[test]
fn user_lifecycle_test_passes() {
    let (code, serial) = boot(&image("test-user"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-user should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-user] passed"),
        "test-user success marker missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("task 'uhello' exited (syscall)"),
        "user task exit marker missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("ready (own tree cr3="),
        "user task spawn marker missing; serial:\n{serial}"
    );
}

#[test]
fn treechurn_test_passes() {
    let (code, serial) = boot(&image("test-treechurn"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-treechurn should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-treechurn] passed"),
        "test-treechurn success marker missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("freed task 'churn' tree"),
        "tree-walk marker missing; serial:\n{serial}"
    );
}

#[test]
fn userfault_test_passes() {
    let (code, serial) = boot(&image("test-userfault"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-userfault should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-userfault] passed"),
        "test-userfault success marker missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("task 'boomer' exited (page fault)"),
        "fault-kill marker missing; serial:\n{serial}"
    );
}

#[test]
fn wx_test_passes() {
    let (code, serial) = boot(&image("test-wx"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-wx should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-wx] passed"),
        "test-wx success marker missing; serial:\n{serial}"
    );
}

#[test]
fn smep_test_passes() {
    let (code, serial) = boot(&image("test-smep"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-smep should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("smep=1"),
        "SMEP was not enabled; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-smep] fault"),
        "SMEP fault marker missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-smep] passed"),
        "test-smep success marker missing; serial:\n{serial}"
    );
}

#[test]
fn smap_test_passes() {
    let (code, serial) = boot(&image("test-smap"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-smap should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("smap=1"),
        "SMAP was not enabled; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-smap] fault"),
        "SMAP fault marker missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-smap] passed"),
        "test-smap success marker missing; serial:\n{serial}"
    );
}

#[test]
fn umip_test_passes() {
    let (code, serial) = boot(&image("test-umip"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-umip should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("umip=1"),
        "UMIP was not enabled; serial:\n{serial}"
    );
    assert!(
        serial.contains("ring-3 task fault"),
        "ring-3 fault marker missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-umip] passed"),
        "test-umip success marker missing; serial:\n{serial}"
    );
}

#[test]
fn rand_source_boots() {
    let (code, serial) = boot(&image("test-rand"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-rand should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-rand] passed"),
        "test-rand success marker missing; serial:\n{serial}"
    );
    let source = serial
        .lines()
        .find_map(|line| line.split("[test-rand] source=").nth(1))
        .unwrap_or_else(|| panic!("rand source missing; serial:\n{serial}"));
    assert!(
        matches!(source, "rdseed" | "rdrand" | "software" | "bios"),
        "unexpected rand source {source}; serial:\n{serial}"
    );
}

#[test]
fn rand_prefers_tpm() {
    let (code, serial) = boot_with_tpm(&image("test-rand"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-rand with TPM should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-rand] source=tpm"),
        "TPM was not the rand source; serial:\n{serial}"
    );
}

#[test]
fn rand_uefi_uses_firmware() {
    // Distro OVMF from 2024.02 has no `EFI_RNG_PROTOCOL`. This boot uses
    // firmware that publishes it.
    let serial = boot_uefi_rng(&image("test-rand"), Duration::from_secs(90));
    assert!(
        serial.contains("[test-rand] source=bios"),
        "UEFI firmware rng was not the rand source; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-rand] passed"),
        "test-rand UEFI success marker missing; serial:\n{serial}"
    );
}

#[test]
fn kaslr_kernel_base_differs_across_boots() {
    let (code_a, serial_a) = boot(&image("test-kaslr"));
    let (code_b, serial_b) = boot(&image("test-kaslr"));
    assert_eq!(
        code_a,
        Some(QEMU_EXIT_SUCCESS),
        "test-kaslr boot A should succeed; serial:\n{serial_a}"
    );
    assert_eq!(
        code_b,
        Some(QEMU_EXIT_SUCCESS),
        "test-kaslr boot B should succeed; serial:\n{serial_b}"
    );
    let base = |serial: &str| -> u64 {
        let line = serial
            .lines()
            .find(|line| line.contains("[kaslr] kernel_image_offset="))
            .unwrap_or_else(|| panic!("kaslr line missing; serial:\n{serial}"));
        let hex = line.split('=').nth(1).unwrap().trim();
        u64::from_str_radix(hex.trim_start_matches("0x"), 16).expect("kaslr offset")
    };
    let a = base(&serial_a);
    let b = base(&serial_b);
    assert_ne!(
        a, b,
        "KASLR kernel base matched across boots ({a:#x}); A:\n{serial_a}\nB:\n{serial_b}"
    );
}

/// Hostile ELF suite: forged headers and segments are refused with a
/// `SysError` by the spawn gate, never a kernel panic; real programs pass.
#[test]
fn badelf_test_passes() {
    let (code, serial) = boot(&image("test-badelf"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-badelf should exit with Success; serial:\n{serial}"
    );
    for case in [
        "filesz > memsz",
        "memsz past the user window",
        "overlapping PT_LOAD",
        "truncated header/table",
        "W|X segment",
        "ET_DYN (PIE)",
    ] {
        assert!(
            serial.contains(&format!("[test-badelf] {case}: refused with")),
            "test-badelf case '{case}' missing; serial:\n{serial}"
        );
    }
    assert!(
        serial.contains("[test-badelf] passed"),
        "test-badelf success marker missing; serial:\n{serial}"
    );
}

/// Negative suite: a logged-out seat cannot spawn or create (kernel rule,
/// not shell UX); a bare program without inherited cards reads the ramdisk
/// but cannot create, open, or remove anything in galfs.
#[test]
fn negative_test_passes() {
    let (code, serial) = boot(&image("test-negative"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-negative should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-negative] pre-login spawn denied"),
        "pre-login marker missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-negative] bare spawn cannot touch galfs"),
        "bare-spawn marker missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-negative] passed"),
        "test-negative success marker missing; serial:\n{serial}"
    );
}

/// Soak: rounds of pipe + galfs + spawn(hello, wait) + sleep with idle
/// gaps; frames, pipe slots, thread slots, and galfs blocks return to
/// baseline exactly after every round.
#[test]
fn soak_test_passes() {
    let (code, serial) = boot(&image("test-soak"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-soak should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("no leak in frames / pipes / threads / blocks"),
        "soak summary missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-soak] passed"),
        "test-soak success marker missing; serial:\n{serial}"
    );
}

/// Steal fairness under load: both CPUs do work, and once the AP's
/// rotation drains it steals a BSP-pinned worker (`steal_count` moves).
#[test]
fn fairness_test_passes() {
    let (code, serial) = boot(&image("test-fairness"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-fairness should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-fairness] cpu0="),
        "fairness counters missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-fairness] passed"),
        "test-fairness success marker missing; serial:\n{serial}"
    );
}

/// Pathological input: a tight ring-3 console write loop never exceeds
/// the 512 B/tick budget, never errors, and the timer keeps ticking.
#[test]
fn pathological_test_passes() {
    let (code, serial) = boot(&image("test-pathological"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-pathological should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-pathological] passed"),
        "test-pathological success marker missing; serial:\n{serial}"
    );
}

#[test]
fn rm_test_passes() {
    let (code, serial) = boot(&image("test-rm"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-rm should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-rm] passed"),
        "test-rm success marker missing; serial:\n{serial}"
    );
}

#[test]
fn galfs_test_passes() {
    let (code, serial) = boot(&image("test-galfs"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-galfs should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-galfs] passed"),
        "test-galfs success marker missing; serial:\n{serial}"
    );
}

#[test]
fn blocks_test_passes() {
    let (code, serial) = boot(&image("test-blocks"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-blocks should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-blocks] passed"),
        "test-blocks success marker missing; serial:\n{serial}"
    );
}

#[test]
fn ops_test_passes() {
    let (code, serial) = boot(&image("test-ops"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-ops should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-ops] passed"),
        "test-ops success marker missing; serial:\n{serial}"
    );
}

#[test]
fn quota_test_passes() {
    let (code, serial) = boot(&image("test-quota"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-quota should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-quota] passed"),
        "test-quota success marker missing; serial:\n{serial}"
    );
}

#[test]
fn shares_test_passes() {
    let (code, serial) = boot(&image("test-shares"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-shares should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-shares] passed"),
        "test-shares success marker missing; serial:\n{serial}"
    );
}

#[test]
fn indirect_test_passes() {
    let (code, serial) = boot(&image("test-indirect"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-indirect should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-indirect] passed"),
        "test-indirect success marker missing; serial:\n{serial}"
    );
}

#[test]
fn cards_test_passes() {
    let (code, serial) = boot(&image("test-cards"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-cards should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-cards] passed"),
        "test-cards success marker missing; serial:\n{serial}"
    );
}

#[test]
fn paths_test_passes() {
    let (code, serial) = boot(&image("test-paths"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-paths should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-paths] passed"),
        "test-paths success marker missing; serial:\n{serial}"
    );
}

#[test]
fn galfs_disk_persists_across_reboot() {
    let result = boot_with_galfs(&image("test-galfs-disk"));
    assert!(
        result.1.contains("[pci] config via 0xCF8"),
        "IDE slave matrix must stay on -M pc (no MCFG); serial:\n{}",
        result.1
    );
    assert_galfs_disk_persists(result, "writethrough");
}

/// Guest FLUSH CACHE must make the inactive-slot commit durable when the
/// host page cache may buffer (`cache=writeback`).
#[test]
fn galfs_disk_persists_writeback_cache() {
    assert_galfs_disk_persists(
        boot_with_galfs_cache(&image("test-galfs-disk"), GalfsDiskCache::Writeback),
        "writeback",
    );
}

/// Same persistence bar with `cache=none` (bypass host page cache).
#[test]
fn galfs_disk_persists_none_cache() {
    assert_galfs_disk_persists(
        boot_with_galfs_cache(&image("test-galfs-disk"), GalfsDiskCache::None),
        "none",
    );
}

/// Persistence via virtio-blk-pci (virtio 1.x, MSI-X) on `-M q35`.
#[test]
fn galfs_disk_persists_virtio_blk() {
    let (code1, serial1, img, code2, serial2) = boot_with_galfs_virtio(&image("test-galfs-disk"));
    assert!(
        serial1.contains("[pci] ecam"),
        "virtio disk boot must use ECAM; serial:\n{serial1}"
    );
    assert!(
        serial1.contains("[virtio-blk] virtio 1.x ready"),
        "guest must bind virtio 1.x; serial:\n{serial1}"
    );
    assert!(
        serial1.contains("msi-x"),
        "virtio-blk must take MSI-X; serial:\n{serial1}"
    );
    assert!(
        serial1.contains("[galfs] sync data_reqs=1 "),
        "a dirty sync must be one virtio data request; serial:\n{serial1}"
    );
    assert!(
        serial1.contains("[galfs] desk files 41 "),
        "the login volume must record the desk-compile count; serial:\n{serial1}"
    );
    assert_galfs_disk_persists((code1, serial1, img, code2, serial2), "virtio-pci");
}

/// Legacy I/O BAR remains a named fallback when modern virtio is disabled.
#[test]
fn galfs_disk_persists_virtio_legacy() {
    let (code1, serial1, img, code2, serial2) =
        boot_with_galfs_virtio_legacy(&image("test-galfs-disk"));
    assert!(
        serial1.contains("legacy IO BAR"),
        "legacy virtio path must name itself; serial:\n{serial1}"
    );
    assert!(
        !serial1.contains("virtio 1.x ready"),
        "disable-modern must not take the 1.x path; serial:\n{serial1}"
    );
    assert_galfs_disk_persists((code1, serial1, img, code2, serial2), "virtio-legacy");
}

/// virtio-blk DMA follows the buffer's physical pages, not `translate(buf)`
/// plus a length: a sector straddling two non-adjacent frames lands in
/// both and never in the frame that happens to be physically next. Both
/// transports share the descriptor builder; both are booted.
#[test]
fn dmasplit_test_passes() {
    for legacy in [false, true] {
        let (code, serial) = boot_galfs_once_virtio(&image("test-dmasplit"), legacy);
        let label = if legacy { "legacy" } else { "virtio 1.x" };
        assert!(
            !serial.contains("[PANIC]") && !serial.contains("PAGE FAULT in ring 0"),
            "test-dmasplit ({label}) panicked or faulted; serial:\n{serial}"
        );
        assert!(
            serial.contains("[test-dmasplit] straddling read stayed in the buffer")
                && serial.contains("[test-dmasplit] multi-page read stayed in the buffer")
                && serial.contains("[test-dmasplit] straddling write came from the buffer")
                && serial.contains("[test-dmasplit] 48-sector round trip"),
            "test-dmasplit ({label}) did not reach every stage; serial:\n{serial}"
        );
        assert!(
            serial.contains("[test-dmasplit] passed"),
            "test-dmasplit ({label}) must pass; serial:\n{serial}"
        );
        assert_eq!(
            code,
            Some(QEMU_EXIT_SUCCESS),
            "test-dmasplit ({label}) exit code; serial:\n{serial}"
        );
    }
}

/// GALF dual slots start at LBA 2048 — absolute LBA 0 stays empty.
#[test]
fn galfs_disk_persists_partition_offset() {
    let (code1, serial1, img, code2, serial2) = boot_with_galfs_part(&image("test-galfs-part"));
    assert_eq!(
        code1,
        Some(QEMU_EXIT_SUCCESS),
        "test-galfs-part write boot should exit with Success; serial:\n{serial1}"
    );
    assert!(
        serial1.contains("[test-galfs-part] wrote"),
        "write marker missing; serial:\n{serial1}"
    );
    assert!(
        serial1.contains("LBA base 2048"),
        "format must log partition LBA base; serial:\n{serial1}"
    );
    assert!(img.len() > GALFS_PART_BYTE_OFF, "parted image too short");
    assert!(
        img[..GALFS_PART_BYTE_OFF].iter().all(|&b| b == 0),
        "bytes before partition offset must stay zero"
    );
    assert!(
        !img[GALFS_PART_BYTE_OFF..]
            .windows(b"persist-ok-part-offset".len())
            .any(|w| w == b"persist-ok-part-offset"),
        "sealed partition image must not contain plaintext"
    );
    assert_eq!(
        code2,
        Some(QEMU_EXIT_SUCCESS),
        "test-galfs-part verify boot should exit with Success; serial:\n{serial2}"
    );
    assert!(
        serial2.contains("[test-galfs-part] passed"),
        "verify marker missing; serial:\n{serial2}"
    );
    let galf = &img[GALFS_PART_BYTE_OFF..];
    let mut slot_buf = vec![0u8; galexy_galf::DISK_SECTORS * galexy_galf::SECTOR];
    let mut best = Box::new(galexy_galf::Table::empty());
    let mut cand = Box::new(galexy_galf::Table::empty());
    let report = galexy_galf::check_image(
        galf,
        galexy_galf::DEFAULT_VOLUME_PASSPHRASE,
        &mut slot_buf,
        &mut best,
        &mut cand,
    );
    assert!(
        report.ok,
        "host fsck must pass image at partition offset; issues: {:?}",
        &report.issues[..report.issue_count]
    );
}

fn assert_galfs_disk_persists(
    result: (Option<i32>, String, Vec<u8>, Option<i32>, String),
    cache_label: &str,
) {
    let (code1, serial1, img, code2, serial2) = result;
    assert_eq!(
        code1,
        Some(QEMU_EXIT_SUCCESS),
        "test-galfs-disk write boot (cache={cache_label}) should exit with Success; serial:\n{serial1}"
    );
    assert!(
        serial1.contains("[test-galfs-disk] wrote"),
        "write marker missing (cache={cache_label}); serial:\n{serial1}"
    );
    assert!(
        !img.windows(b"persist-ok-block-store".len())
            .any(|w| w == b"persist-ok-block-store"),
        "sealed galfs.img must not contain plaintext file bytes (cache={cache_label})"
    );
    assert_eq!(
        code2,
        Some(QEMU_EXIT_SUCCESS),
        "test-galfs-disk verify boot (cache={cache_label}) should exit with Success; serial:\n{serial2}"
    );
    assert!(
        serial2.contains("[test-galfs-disk] passed"),
        "verify marker missing (cache={cache_label}); serial:\n{serial2}"
    );
    let mut slot_buf = vec![0u8; galexy_galf::DISK_SECTORS * galexy_galf::SECTOR];
    let mut best = Box::new(galexy_galf::Table::empty());
    let mut cand = Box::new(galexy_galf::Table::empty());
    let report = galexy_galf::check_image(
        &img,
        galexy_galf::DEFAULT_VOLUME_PASSPHRASE,
        &mut slot_buf,
        &mut best,
        &mut cand,
    );
    assert!(
        report.ok,
        "host galfs-fsck must pass (cache={cache_label}); issues: {:?}",
        &report.issues[..report.issue_count]
    );
}

#[test]
fn share_disk_persists_across_reboot() {
    let (code1, serial1, img, code2, serial2) = boot_with_galfs(&image("test-share-disk"));
    assert_eq!(
        code1,
        Some(QEMU_EXIT_SUCCESS),
        "test-share-disk write boot should exit with Success; serial:\n{serial1}"
    );
    assert!(
        serial1.contains("[test-share-disk] wrote"),
        "write marker missing; serial:\n{serial1}"
    );
    assert!(
        !img.windows(b"share-disk-marker".len())
            .any(|w| w == b"share-disk-marker"),
        "sealed galfs.img must not contain plaintext share file bytes"
    );
    assert_eq!(
        code2,
        Some(QEMU_EXIT_SUCCESS),
        "test-share-disk verify boot should exit with Success; serial:\n{serial2}"
    );
    assert!(
        serial2.contains("[test-share-disk] passed"),
        "verify marker missing; serial:\n{serial2}"
    );
    let mut slot_buf = vec![0u8; galexy_galf::DISK_SECTORS * galexy_galf::SECTOR];
    let mut best = Box::new(galexy_galf::Table::empty());
    let mut cand = Box::new(galexy_galf::Table::empty());
    let report = galexy_galf::check_image(
        &img,
        galexy_galf::DEFAULT_VOLUME_PASSPHRASE,
        &mut slot_buf,
        &mut best,
        &mut cand,
    );
    assert!(
        report.ok,
        "host galfs-fsck must pass a healthy share image; issues: {:?}",
        &report.issues[..report.issue_count]
    );
    // Sealed payload should carry at least one durable share after boot 1.
    assert!(
        best.shares.iter().any(|s| s.used),
        "host decode must see a used share slot"
    );
}

#[test]
fn galfs_disk_recovers_from_corrupt_slot() {
    let (code1, serial1, _img, code2, serial2) = boot_with_galfs_recover(&image("test-galfs-disk"));
    assert_eq!(
        code1,
        Some(QEMU_EXIT_SUCCESS),
        "write boot should succeed; serial:\n{serial1}"
    );
    assert!(
        serial1.contains("[test-galfs-disk] wrote"),
        "write marker missing; serial:\n{serial1}"
    );
    assert_eq!(
        code2,
        Some(QEMU_EXIT_SUCCESS),
        "recover boot should succeed from older slot; serial:\n{serial2}"
    );
    assert!(
        serial2.contains("[test-galfs-disk] passed"),
        "recover marker missing; serial:\n{serial2}"
    );
    assert!(
        serial2.contains("recovered from bad sibling"),
        "recover boot should log recovery; serial:\n{serial2}"
    );
}

#[test]
fn galfs_idempotent_after_recover() {
    let (code1, serial1, _img, code2, serial2) =
        boot_with_galfs_recover(&image("test-galfs-idempotent"));
    assert_eq!(
        code1,
        Some(QEMU_EXIT_SUCCESS),
        "write boot should succeed; serial:\n{serial1}"
    );
    assert!(
        serial1.contains("[test-galfs-idempotent] wrote"),
        "write marker missing; serial:\n{serial1}"
    );
    assert_eq!(
        code2,
        Some(QEMU_EXIT_SUCCESS),
        "idempotent recover boot should succeed; serial:\n{serial2}"
    );
    assert!(
        serial2.contains("[test-galfs-idempotent] passed"),
        "pass marker missing; serial:\n{serial2}"
    );
    assert!(
        serial2.contains("recovered from bad sibling"),
        "recover boot should log recovery; serial:\n{serial2}"
    );
}

#[test]
fn galfs_disk_recovers_from_torn_write() {
    let (code1, serial1, img, code2, serial2) = boot_with_galfs_torn(&image("test-galfs-disk"));
    assert_eq!(
        code1,
        Some(QEMU_EXIT_SUCCESS),
        "write boot should succeed; serial:\n{serial1}"
    );
    assert!(
        serial1.contains("[test-galfs-disk] wrote"),
        "write marker missing; serial:\n{serial1}"
    );
    // Host: torn newest slot fails; older sibling must still check clean.
    let mut slot_buf = vec![0u8; galexy_galf::DISK_SECTORS * galexy_galf::SECTOR];
    let mut best = Box::new(galexy_galf::Table::empty());
    let mut cand = Box::new(galexy_galf::Table::empty());
    // Tear a copy of the post-write image the same way the harness does.
    let mut torn = img.clone();
    {
        let mut best_gen = 0u64;
        let mut best_off = None;
        for slot in 0..2usize {
            let off = slot * galexy_galf::DISK_SECTORS * galexy_galf::SECTOR;
            if torn.len() < off + 113 || &torn[off..off + 4] != b"GALF" {
                continue;
            }
            let gen = u64::from_le_bytes(torn[off + 16..off + 24].try_into().unwrap());
            if best_off.is_none() || gen >= best_gen {
                best_gen = gen;
                best_off = Some(off);
            }
        }
        let off = best_off.expect("GALF slot");
        let cut = off + galexy_galf::DISK_HEADER + galexy_galf::SECTOR / 2;
        let end = (off + galexy_galf::DISK_SECTORS * galexy_galf::SECTOR).min(torn.len());
        torn[cut..end].fill(0);
    }
    let report = galexy_galf::check_image(
        &torn,
        galexy_galf::DEFAULT_VOLUME_PASSPHRASE,
        &mut slot_buf,
        &mut best,
        &mut cand,
    );
    assert!(
        report.ok,
        "host fsck must accept the older sibling after a torn newest; issues: {:?}",
        &report.issues[..report.issue_count]
    );
    assert_eq!(
        code2,
        Some(QEMU_EXIT_SUCCESS),
        "torn-write recover boot should succeed; serial:\n{serial2}"
    );
    assert!(
        serial2.contains("[test-galfs-disk] passed"),
        "recover marker missing; serial:\n{serial2}"
    );
    assert!(
        serial2.contains("recovered from bad sibling"),
        "torn-write boot should log recovery; serial:\n{serial2}"
    );
}

#[test]
fn galfs_disk_refuses_format_when_both_slots_corrupt() {
    let (code1, serial1, img, code2, serial2, img_after) =
        boot_with_galfs_both_corrupt(&image("test-galfs-disk"), &image("test-galfs-corrupt"));
    assert_eq!(
        code1,
        Some(QEMU_EXIT_SUCCESS),
        "write boot should succeed; serial:\n{serial1}"
    );
    assert_eq!(
        code2,
        Some(QEMU_EXIT_SUCCESS),
        "corrupt boot should succeed; serial:\n{serial2}"
    );
    assert!(
        serial2.contains("[test-galfs-corrupt] passed"),
        "corrupt marker missing; serial:\n{serial2}"
    );
    assert!(
        serial2.contains("refusing silent format"),
        "must refuse format; serial:\n{serial2}"
    );
    assert!(
        !serial2.contains("formatted sealed disk"),
        "must not format over a corrupt volume; serial:\n{serial2}"
    );
    // Host broke only the AEAD tag; refuse-format must leave gens + magic alone.
    for slot in 0..2 {
        let off = slot * galexy_galf::DISK_SECTORS * galexy_galf::SECTOR;
        assert!(
            img_after.len() >= off + 113 && img.len() >= off + 113,
            "galfs.img too short for slot {slot}"
        );
        assert_eq!(
            &img_after[off..off + 4],
            b"GALF",
            "slot {slot} must keep GALF magic"
        );
        assert_eq!(
            &img_after[off + 16..off + 24],
            &img[off + 16..off + 24],
            "slot {slot} generation must be unchanged (format would rewrite)"
        );
        assert_ne!(
            img_after[off + 112],
            img[off + 112],
            "slot {slot} tag should still be host-corrupted"
        );
    }
    let mut slot_buf = vec![0u8; galexy_galf::DISK_SECTORS * galexy_galf::SECTOR];
    let mut best = Box::new(galexy_galf::Table::empty());
    let mut cand = Box::new(galexy_galf::Table::empty());
    let report = galexy_galf::check_image(
        &img_after,
        galexy_galf::DEFAULT_VOLUME_PASSPHRASE,
        &mut slot_buf,
        &mut best,
        &mut cand,
    );
    assert!(!report.ok);
    assert_eq!(
        report.issues[0],
        galexy_galf::Issue::BothSlotsCorrupt,
        "host fsck should see both-corrupt; issues: {:?}",
        &report.issues[..report.issue_count]
    );
}

#[test]
fn fsck_test_passes() {
    let (code, serial) = boot(&image("test-fsck"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-fsck should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-fsck] passed"),
        "test-fsck success marker missing; serial:\n{serial}"
    );
}

#[test]
fn userheap_test_passes() {
    let (code, serial) = boot(&image("test-userheap"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-userheap should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-userheap] passed"),
        "test-userheap success marker missing; serial:\n{serial}"
    );
}

#[test]
fn channel_test_passes() {
    let (code, serial) = boot(&image("test-channel"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-channel should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-channel] passed"),
        "test-channel success marker missing; serial:\n{serial}"
    );
}

#[test]
fn pipe_test_passes() {
    let (code, serial) = boot(&image("test-pipe"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-pipe should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-pipe] passed"),
        "test-pipe success marker missing; serial:\n{serial}"
    );
}

#[test]
fn proccap_test_passes() {
    let (code, serial) = boot(&image("test-proccap"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-proccap should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-proccap] passed"),
        "test-proccap success marker missing; serial:\n{serial}"
    );
}

#[test]
fn selfcap_test_passes() {
    let (code, serial) = boot(&image("test-selfcap"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-selfcap should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-selfcap] passed"),
        "test-selfcap success marker missing; serial:\n{serial}"
    );
}

#[test]
fn orphan_test_passes() {
    let (code, serial) = boot(&image("test-orphan"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-orphan should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-orphan] passed"),
        "test-orphan success marker missing; serial:\n{serial}"
    );
}

#[test]
fn init_test_passes() {
    let (code, serial) = boot(&image("test-init"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-init should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-init] passed"),
        "test-init success marker missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("[init] backoff name=probe ms=250"),
        "init did not back off the probe storm; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-init] logged-out init rpc denied"),
        "logged-out init rpc was not denied; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-init] logged-out net rpc denied"),
        "logged-out net rpc was not denied; serial:\n{serial}"
    );
}

const SVC_STATUS_KEYS: &[(&str, &str)] = &[
    ("s", "s"),
    ("v", "v"),
    ("c", "c"),
    ("spc", " "),
    ("s", "s"),
    ("t", "t"),
    ("a", "a"),
    ("t", "t"),
    ("u", "u"),
    ("s", "s"),
    ("spc", " "),
    ("s", "s"),
    ("h", "h"),
    ("e", "e"),
    ("l", "l"),
    ("l", "l"),
    ("ret", "shell running"),
];

#[test]
fn shell_svc_status_typing_e2e() {
    let keys = with_login(SVC_STATUS_KEYS);
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "shell running",
        Duration::from_millis(30),
        Duration::from_secs(180),
    );
    assert!(
        serial.contains("shell running"),
        "svc status shell did not report the seat; serial:\n{serial}"
    );
}

const SHUTDOWN_KEYS: &[(&str, &str)] = &[
    ("s", "s"),
    ("h", "h"),
    ("u", "u"),
    ("t", "t"),
    ("d", "d"),
    ("o", "o"),
    ("w", "w"),
    ("n", "n"),
    ("ret", "asking init"),
];

/// Fresh virtio-blk volume, the `cargo run` shape. A sealed rewrite, `sync`,
/// `svc date`, and `shutdown` all used to stop the uptime counter: the
/// disk wait turned interrupts on while this CPU still held `THREADS` or
/// a galfs lock the other CPU takes under `THREADS`.
#[test]
fn disk_wait_keeps_the_seat_scheduled() {
    let disk = common::fresh_galfs_image("disk-wait");
    let mut owned: Vec<(String, String)> = Vec::new();
    for pairs in [CREATE_VOLUME_KEYS, LOGIN_ADMIN_TESTPASS_KEYS] {
        for (code, echo) in pairs {
            owned.push(((*code).to_string(), (*echo).to_string()));
        }
    }
    owned.extend(type_line("cd Desktop", "owner@galexy:/Desktop> "));
    owned.extend(type_line("echo hello > note", "owner@galexy:/Desktop> "));
    owned.extend(type_line("sync", "owner@galexy:/Desktop> "));
    owned.extend(type_line("echo world > note", "owner@galexy:/Desktop> "));
    owned.extend(type_line("cat note", "world"));
    owned.extend(type_line("cd /", "owner@galexy> "));
    owned.extend(type_line("svc date", " utc"));
    owned.extend(type_line("svc status shell", "shell running"));
    owned.extend(type_line("shutdown", "[init] power"));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial = common::boot_and_type_galfs(
        &image("galexy-os"),
        &disk,
        &keys,
        "Disk: ",
        "[init] power",
        Duration::from_millis(30),
        Duration::from_secs(240),
    );
    let _ = std::fs::remove_file(&disk);
    assert!(
        !serial.contains("[PANIC]"),
        "guest panicked; serial:\n{serial}"
    );
    assert!(
        !serial.contains("device wait while THREADS or a galfs lock is held"),
        "disk wait still held a lock the timer needs; serial:\n{serial}"
    );
    assert!(
        !serial.contains("galfs volume lock taken while THREADS is held"),
        "VOL was taken under THREADS; serial:\n{serial}"
    );
    assert!(
        !serial.contains("sync: failed"),
        "sync did not commit; serial:\n{serial}"
    );
    assert!(
        serial.contains("world"),
        "sealed rewrite was not readable; serial:\n{serial}"
    );
    assert!(
        serial.contains(" utc"),
        "svc date did not return; serial:\n{serial}"
    );
    assert!(
        serial.contains("shell running"),
        "seat was not scheduled after svc date; serial:\n{serial}"
    );
    assert!(
        serial.contains("[init] shutdown"),
        "shutdown never reached init; serial:\n{serial}"
    );
    assert!(
        serial.contains("[init] power"),
        "init did not power off; serial:\n{serial}"
    );
    let samples = uptime_tenths(&serial);
    assert!(
        samples.len() >= 2 && samples.iter().copied().max() > samples.iter().copied().min(),
        "uptime counter did not advance ({samples:?}); serial:\n{serial}"
    );
}

/// Second boot of a volume that already has a file. The passphrase path,
/// then `svc date`, `net dns 1.1.1.1`, and `shutdown`. A later lookup is
/// a `/policy` rule, not this command.
#[test]
fn sealed_volume_date_pin_shutdown() {
    let disk = common::fresh_galfs_image("sealed-pin");
    let mut owned: Vec<(String, String)> = Vec::new();
    for pairs in [CREATE_VOLUME_KEYS, LOGIN_ADMIN_TESTPASS_KEYS] {
        for (code, echo) in pairs {
            owned.push(((*code).to_string(), (*echo).to_string()));
        }
    }
    owned.extend(type_line("cd Desktop", "owner@galexy:/Desktop> "));
    owned.extend(type_line("echo hello > note", "owner@galexy:/Desktop> "));
    owned.extend(type_line("sync", "owner@galexy:/Desktop> "));
    owned.extend(type_line("shutdown", "[init] power"));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial1 = common::boot_and_type_galfs(
        &image("galexy-os"),
        &disk,
        &keys,
        "Disk: ",
        "[init] power",
        Duration::from_millis(30),
        Duration::from_secs(180),
    );
    assert!(
        !serial1.contains("[PANIC]"),
        "boot 1 panicked; serial:\n{serial1}"
    );
    assert!(
        serial1.contains("[init] power"),
        "boot 1 did not power off; serial:\n{serial1}"
    );

    let mut owned: Vec<(String, String)> = Vec::new();
    for (code, echo) in UNLOCK_GALFS_KEYS {
        owned.push(((*code).to_string(), (*echo).to_string()));
    }
    for (code, echo) in LOGIN_ADMIN_TESTPASS_KEYS {
        owned.push(((*code).to_string(), (*echo).to_string()));
    }
    owned.extend(type_line("cd Desktop", "owner@galexy:/Desktop> "));
    owned.extend(type_line("cat note", "hello"));
    owned.extend(type_line("svc date", " utc"));
    owned.extend(type_line("net up", "10.0.2.15/24 via 10.0.2.2"));
    owned.extend(type_line("net dns 1.1.1.1", "ok "));
    owned.extend(type_line("shutdown", "[init] power"));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial = common::boot_and_type_galfs(
        &image("galexy-os"),
        &disk,
        &keys,
        "Volume passphrase: ",
        "[init] power",
        Duration::from_millis(30),
        Duration::from_secs(180),
    );
    let _ = std::fs::remove_file(&disk);
    assert!(
        !serial.contains("[PANIC]") && !serial.contains("double fault"),
        "boot 2 panicked; serial:\n{serial}"
    );
    assert!(
        !serial.contains("device wait while THREADS or a galfs lock is held"),
        "disk wait still held a lock the timer needs; serial:\n{serial}"
    );
    assert!(
        serial.contains("hello"),
        "the file from boot 1 was not there; serial:\n{serial}"
    );
    assert!(
        serial.contains(" utc") && !serial.contains("unset"),
        "svc date did not return a civil time; serial:\n{serial}"
    );
    assert!(
        serial.lines().any(dns_ok_line),
        "net dns did not print ok and a domain; serial:\n{serial}"
    );
    assert!(
        !serial.lines().any(|line| line.trim() == "access denied"),
        "net dns printed a bare access denied; serial:\n{serial}"
    );
    assert!(
        serial.contains("[init] shutdown") && serial.contains("[init] power"),
        "shutdown did not power off; serial:\n{serial}"
    );
    let samples = uptime_tenths(&serial);
    assert!(
        samples.len() >= 2 && samples.iter().copied().max() > samples.iter().copied().min(),
        "uptime counter did not advance ({samples:?}); serial:\n{serial}"
    );
}

fn dns_ok_line(line: &str) -> bool {
    let Some(name) = line.trim().strip_prefix("ok ") else {
        return false;
    };
    name.contains('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}

/// Tenths of a second from status-bar lines `up <sec>.<tenth>s`.
fn uptime_tenths(serial: &str) -> Vec<u32> {
    let bytes = serial.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i + 6 < bytes.len() {
        if bytes[i..].starts_with(b"up ") {
            let rest = &bytes[i + 3..];
            let mut n = 0usize;
            let mut secs: u32 = 0;
            let mut saw = false;
            while n < rest.len() && rest[n].is_ascii_digit() {
                saw = true;
                secs = secs
                    .saturating_mul(10)
                    .saturating_add(u32::from(rest[n] - b'0'));
                n += 1;
            }
            if saw && n + 1 < rest.len() && rest[n] == b'.' && rest[n + 1].is_ascii_digit() {
                let tenth = u32::from(rest[n + 1] - b'0');
                out.push(secs.saturating_mul(10).saturating_add(tenth));
                i += 3 + n + 2;
                continue;
            }
        }
        i += 1;
    }
    // The status row reaches COM1 only after the host answers a size
    // query. The log prefix `8s:` is the same counter, and it is always
    // on the serial line.
    i = 0;
    while i < bytes.len() {
        if i == 0 || bytes[i - 1] == b'\n' {
            let mut n = 0usize;
            let mut secs = 0u32;
            let mut saw = false;
            while i + n < bytes.len() && bytes[i + n].is_ascii_digit() {
                saw = true;
                secs = secs
                    .saturating_mul(10)
                    .saturating_add(u32::from(bytes[i + n] - b'0'));
                n += 1;
            }
            if saw && i + n + 2 <= bytes.len() && &bytes[i + n..i + n + 2] == b"s:" {
                out.push(secs.saturating_mul(10));
                i += n + 2;
                continue;
            }
        }
        i += 1;
    }
    out
}

#[test]
fn shell_shutdown_reaches_init() {
    let keys = with_login(SHUTDOWN_KEYS);
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "[init] power",
        Duration::from_millis(30),
        Duration::from_secs(180),
    );
    assert!(
        serial.contains("[init] shutdown"),
        "shutdown never reached init; serial:\n{serial}"
    );
    assert!(
        serial.contains("[init] power"),
        "init did not reach Power after killing seats; serial:\n{serial}"
    );
}

#[test]
fn jobcap_test_passes() {
    let (code, serial) = boot(&image("test-jobcap"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-jobcap should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-jobcap] passed"),
        "test-jobcap success marker missing; serial:\n{serial}"
    );
}

#[test]
fn procgive_test_passes() {
    let (code, serial) = boot(&image("test-procgive"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-procgive should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-procgive] passed"),
        "test-procgive success marker missing; serial:\n{serial}"
    );
}

#[test]
fn procbudget_test_passes() {
    let (code, serial) = boot(&image("test-procbudget"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-procbudget should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-procbudget] passed"),
        "test-procbudget success marker missing; serial:\n{serial}"
    );
}

#[test]
fn capforge_test_passes() {
    let (code, serial) = boot(&image("test-capforge"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-capforge should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-capforge] passed"),
        "test-capforge success marker missing; serial:\n{serial}"
    );
}

#[test]
fn seek_test_passes() {
    let (code, serial) = boot(&image("test-seek"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-seek should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-seek] passed"),
        "test-seek success marker missing; serial:\n{serial}"
    );
}

#[test]
fn users_test_passes() {
    let (code, serial) = boot(&image("test-users"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-users should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-users] passed"),
        "test-users success marker missing; serial:\n{serial}"
    );
}

#[test]
fn mustchange_test_passes() {
    let (code, serial) = boot(&image("test-mustchange"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-mustchange should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[auth] session login user=owner"),
        "session generation line missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-mustchange] passed"),
        "test-mustchange success marker missing; serial:\n{serial}"
    );
}

#[test]
fn crash_injection_picks_consistent_slot() {
    let (killed, code, serial) = boot_with_galfs_crash(&image("test-crash"));
    assert!(
        killed.contains("[test-crash] mutating"),
        "guest must announce the in-flight mutate; serial:\n{killed}"
    );
    assert!(
        !killed.contains("[test-crash] committed-drop"),
        "QEMU must die before the in-flight commit returns; serial:\n{killed}"
    );
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "next boot should exit with Success; serial:\n{serial}"
    );
    assert!(
        !serial.contains("disk corrupt"),
        "crash must not look like a corrupt volume; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-crash] passed"),
        "consistent slot marker missing; serial:\n{serial}"
    );
}

#[test]
fn ata_absent_returns_unsupported() {
    let (code, serial) = boot(&image("test-ata"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-ata should exit with Success; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[PANIC]"),
        "missing ATA slave must not panic; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-ata] passed"),
        "test-ata success marker missing; serial:\n{serial}"
    );
}

#[test]
fn unlock_test_passes() {
    let (code, serial) = boot_galfs_once(&image("test-unlock"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-unlock should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[galfs] unlock failed; RAM-only"),
        "wrong passphrase must stay RAM-only; serial:\n{serial}"
    );
    assert!(
        serial.contains("[galfs] volume key wiped"),
        "key wipe missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("[galfs] unlocked slot"),
        "correct passphrase must remount; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-unlock] passed"),
        "test-unlock success marker missing; serial:\n{serial}"
    );
}

/// Same remount as [`unlock_test_passes`], on virtio-blk.
///
/// The sealed image has inode blocks. Re-reading them used to wait on
/// the device while `VOLUME_KEY` was still held, and virtio's halt
/// panicked. IDE polling never reached that halt.
#[test]
fn unlock_virtio_test_passes() {
    let (code, serial) = boot_galfs_once_virtio(&image("test-unlock"), false);
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-unlock on virtio should exit with Success; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[PANIC]"),
        "inode re-read must not panic; serial:\n{serial}"
    );
    assert!(
        serial.contains("[galfs] unlocked slot"),
        "correct passphrase must remount; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-unlock] passed"),
        "test-unlock success marker missing; serial:\n{serial}"
    );
}

#[test]
fn idle_test_passes() {
    let (code, serial) = boot(&image("test-idle"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-idle should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[auth] idle lock user=owner tty=1"),
        "idle lock line missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("[auth] session lock user=owner tty=1"),
        "explicit lock line missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("[auth] session unlock user=owner tty=1"),
        "unlock line missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-idle] service ran"),
        "service-keeps-running marker missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-idle] locked"),
        "lock marker missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-idle] passed"),
        "test-idle success marker missing; serial:\n{serial}"
    );
}

#[test]
fn lockout_test_passes() {
    let (code, serial) = boot(&image("test-lockout"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-lockout should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[auth] lockout user=eve"),
        "actor lockout line missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("[auth] lockout tty=1"),
        "tty lockout line missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("[auth] login refused user=eve tty=1 locked"),
        "refused line missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("fails=5"),
        "failure count missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-lockout] passed"),
        "test-lockout success marker missing; serial:\n{serial}"
    );
}

#[test]
fn scratch_test_passes() {
    let (code, serial) = boot(&image("test-scratch"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-scratch should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-scratch] passed"),
        "test-scratch success marker missing; serial:\n{serial}"
    );
}

#[test]
fn open_test_passes() {
    let (code, serial) = boot(&image("test-open"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-open should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-open] passed"),
        "test-open success marker missing; serial:\n{serial}"
    );
}

#[test]
fn ramdisk_test_passes() {
    let (code, serial) = boot(&image("test-ramdisk"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-ramdisk should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-ramdisk] passed"),
        "test-ramdisk success marker missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("tar entry: 'testing/banner.txt'"),
        "ramdisk entry marker missing; serial:\n{serial}"
    );
    // Measurement: the kernel's boot-time SHA-256 of the archive equals the
    // digest build.rs printed when it packed the tar (Milestone 51 repro
    // note). A mismatch means the image does not carry the ramdisk you
    // built.
    let built = env!("GALEXY_RAMDISK_SHA256");
    assert!(
        serial.contains(&format!("[test-ramdisk] sha256 {built} (")),
        "ramdisk digest mismatch: build.rs measured {built}; serial:\n{serial}"
    );
}

#[test]
fn realprogram_test_passes() {
    let (code, serial) = boot(&image("test-realprogram"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-realprogram should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-realprogram] passed"),
        "test-realprogram success marker missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("[loader] program 'hello' ready"),
        "loader spawn marker missing; serial:\n{serial}"
    );
    // The write syscall must actually SUCCEED: hello's text reaches COM1
    // through the console mirror (guards the active-tree buffer walk —
    // a kernel-tree walk reports BadBuffer for every user buffer).
    assert!(
        serial.contains(HELLO_TEXT),
        "hello's console output missing from serial (write syscall failed?); serial:\n{serial}"
    );
}

/// Milestone 56: `sleep` parks until a monotonic deadline (`nap` util).
#[test]
fn sleep_test_passes() {
    let (code, serial) = boot(&image("test-sleep"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-sleep should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-sleep] passed"),
        "test-sleep success marker missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("napping"),
        "nap never printed start; serial:\n{serial}"
    );
    assert!(
        serial.contains("awake"),
        "nap never woke from sleep; serial:\n{serial}"
    );
}

/// Milestone 70: `ThreadSpawn` / `ThreadExit` from ring 3. Four joined
/// workers, slot reuse, the `BadValue` paths, and a sibling left spinning
/// when the leader exits; the kernel reaps every thread and frame.
#[test]
fn thread_test_passes() {
    let (code, serial) = boot(&image("test-thread"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-thread should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-thread] passed"),
        "test-thread success marker missing; serial:\n{serial}"
    );
    for line in [
        "thread-test: joined 4 counter=4000",
        "thread-test: errors ok",
        "thread-test: passed",
    ] {
        assert!(
            serial.contains(line),
            "thread-test line {line:?} missing; serial:\n{serial}"
        );
    }
    for k in 0..4 {
        let line = format!("thread-test: worker {k} done");
        assert!(
            serial.contains(&line),
            "{line:?} missing; serial:\n{serial}"
        );
    }
    assert!(
        !serial.contains("thread-test: FAIL"),
        "thread-test reported a failure; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[pf] ring-3 task fault"),
        "thread-test faulted; serial:\n{serial}"
    );
}

/// Milestone 70: `Futex` wait/wake. A 200-turn ping-pong, the edge cases,
/// and a wake-all of three parked threads.
#[test]
fn futex_test_passes() {
    let (code, serial) = boot(&image("test-futex"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-futex should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-futex] passed"),
        "test-futex success marker missing; serial:\n{serial}"
    );
    for line in [
        "futex-test: rounds=200",
        "futex-test: edges ok",
        "futex-test: woke 3",
        "futex-test: passed",
    ] {
        assert!(
            serial.contains(line),
            "futex-test line {line:?} missing; serial:\n{serial}"
        );
    }
    assert!(
        !serial.contains("futex-test: FAIL"),
        "futex-test reported a failure; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[pf] ring-3 task fault"),
        "futex-test faulted; serial:\n{serial}"
    );
}

/// Milestone 70: a real `std` program (threads, sync, TLS, fs, process,
/// time, env, HashMap, the unpatched `toml` crate) on the Galexy PAL.
#[test]
fn std_test_passes() {
    let (code, serial) = boot(&image("test-std"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-std should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-std] passed"),
        "test-std success marker missing; serial:\n{serial}"
    );
    for line in [
        "stdtest: start",
        "stdtest: partial line",
        "stdtest: stderr ok",
        "stdtest: passed (",
        // `Command::new("hello").status()` inherits the console.
        HELLO_TEXT,
    ] {
        assert!(
            serial.contains(line),
            "stdtest line {line:?} missing; serial:\n{serial}"
        );
    }
    assert!(
        !serial.contains("stdtest: FAIL"),
        "stdtest reported a failure; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[pf] ring-3 task fault"),
        "stdtest faulted; serial:\n{serial}"
    );
    assert!(
        !serial.contains("panicked at"),
        "stdtest panicked; serial:\n{serial}"
    );
}

/// Phase 11 boots (Milestone 71) map hundreds of megabytes. TCG does
/// that too slowly for the parallel suite, so they run only under KVM.
fn phase11_kvm_only(name: &str) -> bool {
    if use_kvm() {
        true
    } else {
        eprintln!("{name}: skipped (Phase 11, KVM required)");
        false
    }
}

/// Milestone 71: 300 MiB `Map` and a 20 MiB galfs file, hash-checked.
#[test]
fn big_test_passes() {
    if !phase11_kvm_only("big_test_passes") {
        return;
    }
    let (code, serial) = boot(&image("test-big"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-big should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-big] passed"),
        "test-big success marker missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("bigtest: passed"),
        "bigtest hash line missing; serial:\n{serial}"
    );
    assert!(
        !serial.contains("bigtest: FAIL"),
        "bigtest failed; serial:\n{serial}"
    );
}

/// Milestone 72: on-OS Cranelift `rustc --emit=obj` matches the host
/// cg_clif object. Skipped when `target/galexy-rustc/rustc` was absent
/// at build time (CI does not rebuild rustc inside the qemu job).
#[test]
fn rustc_obj_matches_host() {
    if env!("GALEXY_HAVE_RUSTC") != "1" {
        eprintln!("rustc_obj_matches_host: skipped (no target/galexy-rustc/rustc)");
        return;
    }
    // KVM is faster for a 200 MiB compiler. TCG still proves the object
    // diff; this host's KVM cannot create a vCPU, so the test does not
    // skip when the accelerator is TCG.
    let host = host_hello_lines();
    let (code, serial) = boot_for(&image("test-rustc"), Duration::from_secs(45 * 60));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-rustc should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-rustc] passed"),
        "test-rustc success marker missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("target_os=\"galexy\""),
        "cfg missing target_os; serial:\n{serial}"
    );
    assert!(
        serial.contains("panic=\"abort\""),
        "cfg missing panic=abort; serial:\n{serial}"
    );
    assert!(
        serial.contains("mismatched types"),
        "type error diagnostic missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("rustc-err: exit "),
        "type error exit line missing; serial:\n{serial}"
    );
    // Kernel serial lines are prefixed with the uptime (`12s: `).
    let guest: std::collections::BTreeSet<String> = serial
        .lines()
        .filter_map(|line| {
            line.find("rustc-obj: ")
                .map(|idx| line[idx..].trim().to_string())
        })
        .collect();
    let expected: std::collections::BTreeSet<String> = host.into_iter().collect();
    assert_eq!(
        guest, expected,
        "on-OS object summary differs from the host cg_clif build"
    );
}

/// Milestone 93: ring 3 `python hello.py` prints the hello line and
/// exits 0. `import socket` exits non-zero and the kernel stays up.
/// Skipped when `target/galexy-python/python` was absent at build
/// (CI does not fetch RustPython).
#[test]
fn python_hello_runs() {
    if env!("GALEXY_HAVE_PYTHON") != "1" {
        eprintln!("python_hello_runs: skipped (no target/galexy-python/python)");
        return;
    }
    let (code, serial) = boot_for(&image("test-python"), Duration::from_secs(30 * 60));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-python should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-python] passed"),
        "test-python success marker missing; serial:\n{serial}"
    );
    for line in [
        "hello from python on galexy",
        "py-hello: exit Some(0)",
        "py-import: exit ",
    ] {
        assert!(serial.contains(line), "missing {line:?}; serial:\n{serial}");
    }
    assert!(
        !serial.contains("py-import: exit Some(0)"),
        "import socket succeeded; serial:\n{serial}"
    );
    assert!(
        serial.contains("ImportError") || serial.contains("not allowed"),
        "refused import did not surface; serial:\n{serial}"
    );
    assert!(
        !serial.contains("should-not-run"),
        "bad.py ran past the refused import; serial:\n{serial}"
    );
    for line in [
        "time-unset",
        "files-ok",
        "out: alpha",
        "py-files: exit Some(0)",
        "py-time: exit Some(0)",
    ] {
        assert!(serial.contains(line), "missing {line:?}; serial:\n{serial}");
    }
    assert!(
        !serial.contains("py-deny: exit Some(0)"),
        "open without a token succeeded; serial:\n{serial}"
    );
    assert!(
        !serial.contains("token-unexpected") && !serial.contains("time-unexpected"),
        "a refused path or an unset date continued; serial:\n{serial}"
    );
    let wall = serial_u64(&serial, "wall ");
    let when = 1_791_817_440u64;
    assert!(
        wall >= when && wall < when + 300,
        "time.time {wall} is not the civil date {when}; serial:\n{serial}"
    );
    let before = serial_u64(&serial, "clock-before ");
    let after = serial_u64(&serial, "clock-after ");
    let mono = serial_u64(&serial, "mono-ms ");
    assert!(
        mono + 1000 >= before && mono <= after.saturating_add(2000),
        "time.monotonic {mono} left Clock {before}..{after}; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[pf]"),
        "ring-3 fault (a guard-page fault still exits 0); serial:\n{serial}"
    );
    assert!(
        !serial.contains("[PANIC]") && !serial.contains("double fault"),
        "kernel panicked; serial:\n{serial}"
    );
}

/// Milestone 95, with the REPL the login command grew: `python` with
/// no file prints `>>>`, runs one statement, and `exit()` returns to
/// the shell. Skipped when the ELF was absent at image build.
#[test]
fn python_repl_typing_e2e() {
    if env!("GALEXY_HAVE_PYTHON") != "1" {
        eprintln!("python_repl_typing_e2e: skipped (no target/galexy-python/python)");
        return;
    }
    let serial = boot_typed(
        "galexy-os-python",
        &[
            ("python", ">>>"),
            ("print(\"py-repl\")", "py-repl"),
            ("exit()", "owner@galexy>"),
        ],
        "py-repl",
        Duration::from_secs(360),
    );
    let banner = serial.find(">>>").expect("python drew no REPL");
    let marker = serial.rfind("py-repl").expect("REPL did not print");
    let prompt = serial.rfind("owner@galexy>").expect("prompt missing");
    assert!(
        banner < marker && marker < prompt,
        "prompt did not return after the REPL; serial:\n{serial}"
    );
    assert!(
        !serial.contains("command not found"),
        "shell rejected python; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[pf]"),
        "python faulted; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[PANIC]") && !serial.contains("double fault"),
        "kernel panicked; serial:\n{serial}"
    );
}

/// Milestone 96: the image `cargo run` boots carries `python`. A typed
/// login writes `hello.py`, runs it, then copies one galfs file to
/// another. `tasks` afterwards does not list `python`. When `rustc`
/// was built, the same boot imports the sysroot. Skipped when the
/// interpreter ELF was absent.
#[test]
fn python_hello_typing_e2e() {
    if env!("GALEXY_HAVE_PYTHON") != "1" || env!("GALEXY_HAVE_DESK") != "1" {
        eprintln!("python_hello_typing_e2e: skipped (no desk image with python)");
        return;
    }
    let serial = boot_typed(
        "galexy-os-desk",
        &[
            (
                "echo print(\"hello from python on galexy\") > hello.py",
                "owner@galexy>",
            ),
            ("python hello.py", "hello from python on galexy"),
            ("echo alpha > note.txt", "owner@galexy>"),
            (
                "echo open(\"out.txt\",\"w\").write(open(\"note.txt\").read()) > copy.py",
                "owner@galexy>",
            ),
            ("python copy.py", "owner@galexy>"),
            ("cat out.txt", "alpha"),
            ("tasks", "tasks: "),
        ],
        "tasks: ",
        Duration::from_secs(900),
    );
    let typed = serial
        .find("hello from python on galexy")
        .expect("hello.py was not echoed");
    assert!(
        serial[typed + 1..].contains("hello from python on galexy"),
        "python hello.py did not print; serial:\n{serial}"
    );
    let copied = serial.rfind("alpha").expect("cat did not print the copy");
    let tasks_at = serial.rfind("tasks: ").expect("tasks did not answer");
    assert!(copied < tasks_at, "cat ran after tasks; serial:\n{serial}");
    assert!(
        !serial[tasks_at..].contains("name=python"),
        "python was still a task; serial:\n{serial}"
    );
    if env!("GALEXY_HAVE_RUSTC") == "1" {
        let sysroot = serial
            .find("rustc-sysroot:")
            .expect("rustc sysroot was not imported");
        let ready = serial
            .find("[boot] main loop ready")
            .expect("boot ready line missing");
        assert!(sysroot < ready, "sysroot import ran after the prompt");
    }
    assert!(
        !serial.contains("command not found"),
        "shell rejected a command; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[pf]"),
        "a program faulted; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[PANIC]") && !serial.contains("double fault"),
        "kernel panicked; serial:\n{serial}"
    );
}

/// Login, then each `(line, marker)` is typed and Enter waits for `marker`.
fn boot_typed(
    image_name: &str,
    lines: &[(&str, &str)],
    final_marker: &str,
    timeout: Duration,
) -> String {
    let mut owned: Vec<(String, String)> = with_login(&[])
        .into_iter()
        .map(|(code, echo)| (code.to_string(), echo.to_string()))
        .collect();
    for (line, marker) in lines {
        owned.extend(type_line(line, marker));
    }
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    boot_and_type(
        &image(image_name),
        &keys,
        "[boot] main loop ready",
        final_marker,
        Duration::from_millis(30),
        timeout,
    )
}

fn type_line(line: &str, marker: &str) -> Vec<(String, String)> {
    let mut keys = Vec::new();
    for c in line.chars() {
        keys.push(keystroke(c));
    }
    keys.push(("ret".to_string(), marker.to_string()));
    keys
}

fn keystroke(c: char) -> (String, String) {
    let code = match c {
        'a'..='z' | '0'..='9' => c.to_string(),
        'A'..='Z' => format!("shift+{}", c.to_ascii_lowercase()),
        ' ' => "spc".to_string(),
        '(' => "shift+9".to_string(),
        ')' => "shift+0".to_string(),
        '"' => "shift+apostrophe".to_string(),
        '>' => "shift+dot".to_string(),
        '!' => "shift+1".to_string(),
        '{' => "shift+bracket_left".to_string(),
        '}' => "shift+bracket_right".to_string(),
        ';' => "semicolon".to_string(),
        ':' => "shift+semicolon".to_string(),
        '.' => "dot".to_string(),
        ',' => "comma".to_string(),
        '-' => "minus".to_string(),
        '=' => "equal".to_string(),
        '/' => "slash".to_string(),
        '[' => "bracket_left".to_string(),
        ']' => "bracket_right".to_string(),
        '@' => "shift+2".to_string(),
        '*' => "shift+8".to_string(),
        _ => panic!("no qcode for {c:?}"),
    };
    (code, c.to_string())
}

/// Milestone 73: host `rust-lld` and `gxld` images of a cg_clif hello both
/// boot, then ring 3 `rustc hello.rs -o hello` links with on-OS `gxld`
/// and runs. A second program uses `std::fs` and `std::thread`.
#[test]
fn rustc_hello_runs() {
    if env!("GALEXY_HAVE_RUSTC") != "1" {
        eprintln!("rustc_hello_runs: skipped (no target/galexy-rustc/rustc)");
        return;
    }
    let (code, serial) = boot_for(&image("test-rustc-hello"), Duration::from_secs(45 * 60));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-rustc-hello should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-rustc-hello] passed"),
        "test-rustc-hello success marker missing; serial:\n{serial}"
    );
    for line in [
        "ref-lld: exit 0",
        "ref-gxld: exit 0",
        "rustc-hello: exit 0",
        "on-hello: exit 0",
        "rustc-files: exit 0",
        "on-files: exit 0",
        "scratch: from a thread",
        "hello from rustc on galexy",
        "files-ok",
    ] {
        assert!(serial.contains(line), "missing {line:?}; serial:\n{serial}");
    }
}

fn serial_u64(serial: &str, key: &str) -> u64 {
    serial
        .lines()
        .find_map(|line| {
            let idx = line.find(key)?;
            line[idx + key.len()..]
                .split_whitespace()
                .next()?
                .parse()
                .ok()
        })
        .unwrap_or_else(|| panic!("missing {key} in serial:\n{serial}"))
}

/// Host Cranelift object for the same `hello.rs` the guest compiles.
fn host_hello_lines() -> Vec<String> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let sysroot = root.join("target/galexy-rustc/sysroot/lib/rustlib");
    let mut rlib_dir = None;
    for triple in
        std::fs::read_dir(&sysroot).unwrap_or_else(|e| panic!("read {}: {e}", sysroot.display()))
    {
        let triple = triple.unwrap();
        let name = triple.file_name();
        let Some(name) = name.to_str() else { continue };
        if name.starts_with("x86_64-unknown-galexy") {
            rlib_dir = Some(triple.path().join("lib"));
            break;
        }
    }
    let rlib_dir = rlib_dir.expect("galexy sysroot rlibs");
    let spec = root.join("targets/x86_64-unknown-galexy.json");
    let dir = std::env::temp_dir().join(format!("galexy-rustc-host-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let hello = dir.join("hello.rs");
    std::fs::write(&hello, "#![no_std]\npub fn hello() -> u32 {\n    72\n}\n").unwrap();
    let obj = dir.join("hello.o");
    let rustc =
        "/usr/local/rustup/toolchains/nightly-2026-10-08-x86_64-unknown-linux-gnu/bin/rustc";
    let output = std::process::Command::new(rustc)
        .arg("-Zunstable-options")
        .arg("-Zcodegen-backend=cranelift")
        .arg("--target")
        .arg(&spec)
        .arg("-L")
        .arg(&rlib_dir)
        .arg("--edition")
        .arg("2021")
        .arg("--crate-type")
        .arg("lib")
        .arg("--crate-name")
        .arg("hello")
        .arg("--emit=obj")
        .arg("-o")
        .arg(&obj)
        .arg(&hello)
        .output()
        .expect("spawn host rustc");
    assert!(
        output.status.success(),
        "host cg_clif failed: {}\n{}",
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout)
    );
    object_lines(&std::fs::read(&obj).unwrap())
}

fn object_lines(bytes: &[u8]) -> Vec<String> {
    assert!(bytes.starts_with(b"\x7fELF"), "host object is not an ELF");
    assert_eq!(bytes[4], 2, "host object is not ELF64");
    let shoff = u64_le(bytes, 40) as usize;
    let shentsize = u16_le(bytes, 58) as usize;
    let shnum = u16_le(bytes, 60) as usize;
    let shstrndx = u16_le(bytes, 62) as usize;
    let shstr_off = u64_le(bytes, shoff + shstrndx * shentsize + 24) as usize;
    let mut lines = Vec::new();
    let mut sym_off = 0usize;
    let mut sym_size = 0usize;
    let mut sym_link = 0usize;
    let mut sym_entsize = 24usize;
    for i in 0..shnum {
        let off = shoff + i * shentsize;
        let name = cstr_at(bytes, shstr_off + u32_le(bytes, off) as usize);
        let sh_type = u32_le(bytes, off + 4);
        let size = u64_le(bytes, off + 32);
        if i != 0 && !skip_obj_section(&name) {
            lines.push(format!("rustc-obj: sec {name} {size}"));
        }
        if sh_type == 2 {
            sym_off = u64_le(bytes, off + 24) as usize;
            sym_size = size as usize;
            sym_link = u32_le(bytes, off + 40) as usize;
            let entsize = u64_le(bytes, off + 56) as usize;
            if entsize != 0 {
                sym_entsize = entsize;
            }
        }
    }
    if sym_size > 0 {
        let str_off = u64_le(bytes, shoff + sym_link * shentsize + 24) as usize;
        let mut at = 0;
        while at + 24 <= sym_size {
            let st_name = u32_le(bytes, sym_off + at) as usize;
            let st_info = bytes[sym_off + at + 4];
            let st_size = u64_le(bytes, sym_off + at + 16);
            let kind = st_info & 0xf;
            let name = cstr_at(bytes, str_off + st_name);
            if !name.is_empty() && !name.contains('/') && (kind == 1 || kind == 2) {
                lines.push(format!("rustc-obj: sym {name} {st_size}"));
            }
            at += sym_entsize;
        }
    }
    lines.sort();
    lines
}

fn skip_obj_section(name: &str) -> bool {
    name.is_empty()
        || name.starts_with(".debug")
        || name.starts_with(".comment")
        || name.starts_with(".note")
        || name.starts_with(".llvm")
}

fn u16_le(bytes: &[u8], off: usize) -> u16 {
    u16::from_le_bytes(bytes[off..off + 2].try_into().unwrap())
}

fn u32_le(bytes: &[u8], off: usize) -> u32 {
    u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap())
}

fn u64_le(bytes: &[u8], off: usize) -> u64 {
    u64::from_le_bytes(bytes[off..off + 8].try_into().unwrap())
}

fn cstr_at(bytes: &[u8], off: usize) -> String {
    let end = bytes[off..].iter().position(|b| *b == 0).unwrap_or(0);
    String::from_utf8_lossy(&bytes[off..off + end]).into_owned()
}

/// Milestone 71: ring-3 gxld links two objects delivered as Caps.
#[test]
fn gxld_ring3_test_passes() {
    let (code, serial) = boot(&image("test-gxld"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-gxld should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-gxld] passed"),
        "test-gxld success marker missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("gxldos: linked"),
        "gxldos did not link; serial:\n{serial}"
    );
}

#[test]
fn runshell_test_passes() {
    let (code, serial) = boot(&image("test-runshell"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-runshell should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-runshell] passed"),
        "test-runshell success marker missing; serial:\n{serial}"
    );
    // hello's output reached COM1 through the console mirror (exactly the
    // text the real program writes).
    assert!(
        serial.contains("Hello from a real Rust user program!"),
        "user program console output missing from serial:\n{serial}"
    );
    assert!(
        serial.contains("exited (syscall)"),
        "user task exit marker missing; serial:\n{serial}"
    );
}

/// The exact text the real hello program prints through the console
/// syscall (mirrored to COM1 by the kernel).
const HELLO_TEXT: &str = "Hello from a real Rust user program!";

/// Login screen: harness account `owner`, password `testpass`.
const LOGIN_ADMIN_KEYS: &[(&str, &str)] = &[
    ("o", "o"),
    ("w", "w"),
    ("n", "n"),
    ("e", "e"),
    ("r", "r"),
    ("ret", "Password: "),
    ("t", "*"),
    ("e", "*"),
    ("s", "*"),
    ("t", "*"),
    ("p", "*"),
    ("a", "*"),
    ("s", "*"),
    ("s", "*"),
    ("ret", "owner@galexy> "),
];

/// After boot login with the format default, change it so other commands work.
/// `passwd` always prompts: masked Password: then Confirm:.
const CLEAR_DEFAULT_PASSWD: &[(&str, &str)] = &[
    ("p", "p"),
    ("a", "a"),
    ("s", "s"),
    ("s", "s"),
    ("w", "w"),
    ("d", "d"),
    ("ret", "Password: "),
    ("t", "*"),
    ("e", "*"),
    ("s", "*"),
    ("t", "*"),
    ("p", "*"),
    ("a", "*"),
    ("s", "*"),
    ("s", "*"),
    ("ret", "Confirm: "),
    ("t", "*"),
    ("e", "*"),
    ("s", "*"),
    ("t", "*"),
    ("p", "*"),
    ("a", "*"),
    ("s", "*"),
    ("s", "*"),
    ("ret", "owner@galexy> "),
];

/// Same login as [`LOGIN_ADMIN_KEYS`]. The harness password is already
/// `testpass`, so there is no separate post-`passwd` account.
const LOGIN_ADMIN_TESTPASS_KEYS: &[(&str, &str)] = LOGIN_ADMIN_KEYS;

fn with_login<'a>(keys: &'a [(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    LOGIN_ADMIN_KEYS
        .iter()
        .chain(keys.iter())
        .copied()
        .collect()
}

/// After each `Password:` / `Confirm:` / `Admin password:`, console echo
/// must be `*` only. Kernel log lines (`Ns: …`) may interleave on COM1
/// and are ignored. The sentence after a volume confirm is the next prompt,
/// not leaked passphrase text.
fn assert_passwords_masked(serial: &str) {
    let serial = common::strip_host_chrome(serial);
    let serial = serial.as_str();
    for marker in [
        "Password: ",
        "Confirm: ",
        "Admin password: ",
        "New passphrase: ",
        "Volume passphrase: ",
        "Current volume passphrase: ",
        "New volume passphrase: ",
    ] {
        let mut from = 0;
        while let Some(rel) = serial[from..].find(marker) {
            let start = from + rel + marker.len();
            let rest = &serial[start..];
            let mut saw_star = false;
            for line in rest.split('\n') {
                let line = line.trim_end();
                if line.is_empty() {
                    break;
                }
                if line.starts_with('[') || looks_like_uptime_log(line) {
                    continue;
                }
                // A service line (`ssh: denied`) can land while the
                // password is still being typed. Stars are the echo.
                if !line.contains('*') && line.contains(':') {
                    continue;
                }
                if line.contains("galexy>")
                    || line.starts_with("Login")
                    || line.starts_with("Password:")
                    || line.starts_with("Confirm:")
                    || line.starts_with("Admin password:")
                    || line.starts_with("Account name:")
                    || line.starts_with("The name admin is not an account")
                    || line.starts_with("A name is required")
                    || line.starts_with("Choose the admin password")
                    || line.starts_with("Choose a different password")
                    || line.starts_with("A password is required")
                    || line.starts_with("A passphrase is required")
                    || line.starts_with("New volume.")
                    || line.starts_with("Volume unlock failed")
                    || line.starts_with("passwd:")
                    || line.starts_with("password too long")
                    || line.starts_with("passwords do not match")
                    || line.starts_with("New passphrase:")
                    || line.starts_with("New volume passphrase:")
                    || line.starts_with("Current volume passphrase:")
                    || line.starts_with("Volume passphrase:")
                    || line.starts_with("volpass:")
                    || line.starts_with("passphrases do not match")
                {
                    break;
                }
                for c in line.chars() {
                    if c == '*' {
                        saw_star = true;
                    } else if c == '[' || c.is_ascii_digit() {
                        // Same-line kernel log after stars: `*3s: [sched] …`.
                        break;
                    } else {
                        panic!(
                            "password cleartext leaked to serial after {marker}({line:?}); serial:\n{serial}"
                        );
                    }
                }
            }
            assert!(
                saw_star,
                "{marker}prompt had no masked echo; serial:\n{serial}"
            );
            from = start;
        }
    }
}

fn looks_like_uptime_log(line: &str) -> bool {
    let b = line.as_bytes();
    let mut i = 0;
    if i >= b.len() || !b[i].is_ascii_digit() {
        return false;
    }
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    b[i..].starts_with(b"s: ")
}

/// After boot login, CLI `login owner` with masked `testpass`.
const LOGIN_CLI_PROMPT_KEYS: &[(&str, &str)] = &[
    ("l", "l"),
    ("o", "o"),
    ("g", "g"),
    ("i", "i"),
    ("n", "n"),
    ("spc", " "),
    ("o", "o"),
    ("w", "w"),
    ("n", "n"),
    ("e", "e"),
    ("r", "r"),
    ("ret", "Password: "),
    ("t", "*"),
    ("e", "*"),
    ("s", "*"),
    ("t", "*"),
    ("p", "*"),
    ("a", "*"),
    ("s", "*"),
    ("s", "*"),
    ("ret", "owner@galexy> "),
];

/// Qcode + expected-echo pairs for typing `testing/hello` + Enter.
/// Each key syncs on the shell's echo of it (console = screen +
/// serial); the Enter key syncs on the program output (the write
/// syscall's console mirror) — proof the whole dispatch ran.
const RUN_HELLO_KEYS: &[(&str, &str)] = &[
    ("t", "t"),
    ("e", "e"),
    ("s", "s"),
    ("t", "t"),
    ("i", "i"),
    ("n", "n"),
    ("g", "g"),
    ("slash", "/"),
    ("h", "h"),
    ("e", "e"),
    ("l", "l"),
    ("l", "l"),
    ("o", "o"),
    ("ret", HELLO_TEXT),
];

/// `echo hi`, then `echo $?` — Cap-wait status should be 0.
const STATUS_AFTER_LOGIN: &[(&str, &str)] = &[
    ("e", "e"),
    ("c", "c"),
    ("h", "h"),
    ("o", "o"),
    ("spc", " "),
    ("h", "h"),
    ("i", "i"),
    ("ret", "hi\n"),
    ("e", "e"),
    ("c", "c"),
    ("h", "h"),
    ("o", "o"),
    ("spc", " "),
    ("shift+4", "$"),
    ("shift+slash", "?"),
    ("ret", "0\n"),
];

/// `hello`, then `linger`, then `crash`. The prompt returns while `linger`
/// is still running. `crash` kills the shell; login again, then `x` is
/// echoed by the new shell, and `beat` is still arriving.
const SUPERVISOR_AFTER_LOGIN: &[(&str, &str)] = &[
    ("t", "t"),
    ("e", "e"),
    ("s", "s"),
    ("t", "t"),
    ("i", "i"),
    ("n", "n"),
    ("g", "g"),
    ("slash", "/"),
    ("h", "h"),
    ("e", "e"),
    ("l", "l"),
    ("l", "l"),
    ("o", "o"),
    ("ret", HELLO_TEXT),
    ("t", "t"),
    ("e", "e"),
    ("s", "s"),
    ("t", "t"),
    ("i", "i"),
    ("n", "n"),
    ("g", "g"),
    ("slash", "/"),
    ("l", "l"),
    ("i", "i"),
    ("n", "n"),
    ("g", "g"),
    ("e", "e"),
    ("r", "r"),
    ("ret", "up\n"),
    ("c", "c"),
    ("r", "r"),
    ("a", "a"),
    ("s", "s"),
    ("h", "h"),
    ("ret", "killing the task"),
];

/// F2 selects the second shell. Login there, `echo hi`, then F1 and a key
/// on the first shell (still logged out until login — only echoes `z`).
const TTY_AFTER_F2: &[(&str, &str)] = &[("f2", "[tty] 2")];

const TTY_AFTER_LOGIN: &[(&str, &str)] = &[
    ("e", "e"),
    ("c", "c"),
    ("h", "h"),
    ("o", "o"),
    ("spc", " "),
    ("h", "h"),
    ("i", "i"),
    ("ret", "hi"),
    ("f1", "[tty] 1"),
    ("z", "z"),
];

/// `stats`, then `threads`, then `tasks`. Each Enter syncs on a line only
/// the query `read` produces (the banner's "frames free" is screen-only).
const QUERY_AFTER_LOGIN: &[(&str, &str)] = &[
    ("s", "s"),
    ("t", "t"),
    ("a", "a"),
    ("t", "t"),
    ("s", "s"),
    ("ret", "frames free:"),
    ("t", "t"),
    ("h", "h"),
    ("r", "r"),
    ("e", "e"),
    ("a", "a"),
    ("d", "d"),
    ("s", "s"),
    ("ret", "main loop:"),
    ("t", "t"),
    ("a", "a"),
    ("s", "s"),
    ("k", "k"),
    ("s", "s"),
    ("ret", "tasks: "),
    ("l", "l"),
    ("s", "s"),
    ("ret", "wc"),
];

/// `cat`, redirection, `mkdir` / `cd` / `ls`. Enter syncs on text that
/// appears only after the command runs. Utilities Cap-wait, so a
/// redirected `echo`, `mkdir`, and a successful `rm` finish before the
/// prompt returns. Sync on the prompt (or command output) — not on
/// `[sched] …` lines, which `typing_visible` strips as uptime logs.
const UTIL_KEYS: &[(&str, &str)] = &[
    ("c", "c"),
    ("a", "a"),
    ("t", "t"),
    ("spc", " "),
    ("t", "t"),
    ("e", "e"),
    ("s", "s"),
    ("t", "t"),
    ("i", "i"),
    ("n", "n"),
    ("g", "g"),
    ("slash", "/"),
    ("b", "b"),
    ("a", "a"),
    ("n", "n"),
    ("n", "n"),
    ("e", "e"),
    ("r", "r"),
    ("dot", "."),
    ("t", "t"),
    ("x", "x"),
    ("t", "t"),
    ("ret", "plumbing works"),
    ("e", "e"),
    ("c", "c"),
    ("h", "h"),
    ("o", "o"),
    ("spc", " "),
    ("s", "s"),
    ("c", "c"),
    ("r", "r"),
    ("a", "a"),
    ("t", "t"),
    ("c", "c"),
    ("h", "h"),
    ("minus", "-"),
    ("h", "h"),
    ("i", "i"),
    ("spc", " "),
    ("shift+dot", ">"),
    ("spc", " "),
    ("n", "n"),
    ("o", "o"),
    ("t", "t"),
    ("e", "e"),
    ("ret", "owner@galexy> "),
    ("c", "c"),
    ("a", "a"),
    ("t", "t"),
    ("spc", " "),
    ("n", "n"),
    ("o", "o"),
    ("t", "t"),
    ("e", "e"),
    ("ret", "scratch-hi\n"),
    ("e", "e"),
    ("c", "c"),
    ("h", "h"),
    ("o", "o"),
    ("spc", " "),
    ("m", "m"),
    ("o", "o"),
    ("r", "r"),
    ("e", "e"),
    ("spc", " "),
    ("shift+dot", ">"),
    ("shift+dot", ">"),
    ("spc", " "),
    ("n", "n"),
    ("o", "o"),
    ("t", "t"),
    ("e", "e"),
    ("ret", "owner@galexy> "),
    ("c", "c"),
    ("a", "a"),
    ("t", "t"),
    ("spc", " "),
    ("n", "n"),
    ("o", "o"),
    ("t", "t"),
    ("e", "e"),
    ("ret", "more\n"),
    ("m", "m"),
    ("k", "k"),
    ("d", "d"),
    ("i", "i"),
    ("r", "r"),
    ("spc", " "),
    ("b", "b"),
    ("o", "o"),
    ("x", "x"),
    ("ret", "owner@galexy> "),
    ("c", "c"),
    ("d", "d"),
    ("spc", " "),
    ("b", "b"),
    ("o", "o"),
    ("x", "x"),
    ("ret", "owner@galexy:/box> "),
    ("e", "e"),
    ("c", "c"),
    ("h", "h"),
    ("o", "o"),
    ("spc", " "),
    ("i", "i"),
    ("n", "n"),
    ("b", "b"),
    ("o", "o"),
    ("x", "x"),
    ("spc", " "),
    ("shift+dot", ">"),
    ("spc", " "),
    ("l", "l"),
    ("e", "e"),
    ("a", "a"),
    ("f", "f"),
    ("ret", "owner@galexy:/box> "),
    ("l", "l"),
    ("s", "s"),
    ("ret", "leaf\n"),
    ("c", "c"),
    ("a", "a"),
    ("t", "t"),
    ("spc", " "),
    ("l", "l"),
    ("e", "e"),
    ("a", "a"),
    ("f", "f"),
    ("ret", "inbox\n"),
    ("c", "c"),
    ("d", "d"),
    ("spc", " "),
    ("dot", "."),
    ("dot", "."),
    ("ret", "owner@galexy> "),
    ("l", "l"),
    ("s", "s"),
    ("ret", "box/"),
    ("c", "c"),
    ("a", "a"),
    ("t", "t"),
    ("spc", " "),
    ("t", "t"),
    ("e", "e"),
    ("s", "s"),
    ("t", "t"),
    ("i", "i"),
    ("n", "n"),
    ("g", "g"),
    ("slash", "/"),
    ("h", "h"),
    ("e", "e"),
    ("l", "l"),
    ("l", "l"),
    ("o", "o"),
    ("ret", "cat: not text"),
    ("e", "e"),
    ("c", "c"),
    ("h", "h"),
    ("o", "o"),
    ("spc", " "),
    ("n", "n"),
    ("o", "o"),
    ("spc", " "),
    ("shift+dot", ">"),
    ("spc", " "),
    ("b", "b"),
    ("e", "e"),
    ("l", "l"),
    ("l", "l"),
    ("ret", "echo: cannot replace"),
    ("r", "r"),
    ("m", "m"),
    ("spc", " "),
    ("n", "n"),
    ("o", "o"),
    ("t", "t"),
    ("e", "e"),
    ("ret", "owner@galexy> "),
    ("c", "c"),
    ("a", "a"),
    ("t", "t"),
    ("spc", " "),
    ("n", "n"),
    ("o", "o"),
    ("t", "t"),
    ("e", "e"),
    ("ret", "cat: no such file"),
    ("r", "r"),
    ("m", "m"),
    ("spc", " "),
    ("b", "b"),
    ("o", "o"),
    ("x", "x"),
    ("ret", "rm: directory not empty"),
    ("c", "c"),
    ("d", "d"),
    ("spc", " "),
    ("b", "b"),
    ("o", "o"),
    ("x", "x"),
    ("ret", "owner@galexy:/box> "),
    ("r", "r"),
    ("m", "m"),
    ("spc", " "),
    ("l", "l"),
    ("e", "e"),
    ("a", "a"),
    ("f", "f"),
    ("ret", "owner@galexy:/box> "),
    ("c", "c"),
    ("d", "d"),
    ("spc", " "),
    ("dot", "."),
    ("dot", "."),
    ("ret", "owner@galexy> "),
    ("r", "r"),
    ("m", "m"),
    ("spc", " "),
    ("b", "b"),
    ("o", "o"),
    ("x", "x"),
    ("ret", "owner@galexy> "),
];

/// Typing `shell` must not start a nested console (reserved name).
const SHELL_RESERVE_KEYS: &[(&str, &str)] = &[
    ("s", "s"),
    ("h", "h"),
    ("e", "e"),
    ("l", "l"),
    ("l", "l"),
    ("ret", "shell: reserved"),
];

/// The format pair is not written, so `touch` runs. `useradd admin` is refused.
#[test]
fn shell_must_change_typing_e2e() {
    let mut keys = LOGIN_ADMIN_KEYS.to_vec();
    keys.extend([
        ("t", "t"),
        ("o", "o"),
        ("u", "u"),
        ("c", "c"),
        ("h", "h"),
        ("spc", " "),
        ("x", "x"),
        ("ret", "owner@galexy> "),
        ("u", "u"),
        ("s", "s"),
        ("e", "e"),
        ("r", "r"),
        ("a", "a"),
        ("d", "d"),
        ("d", "d"),
        ("spc", " "),
        ("a", "a"),
        ("d", "d"),
        ("m", "m"),
        ("i", "i"),
        ("n", "n"),
        ("ret", "Password: "),
        ("n", "*"),
        ("o", "*"),
        ("p", "*"),
        ("e", "*"),
        ("ret", "useradd: unsupported"),
    ]);
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "useradd: unsupported",
        Duration::from_millis(30),
        Duration::from_secs(120),
    );
    assert!(
        !serial.contains("passwd: change the default password"),
        "the format pair was still written; serial:\n{serial}"
    );
    assert!(
        serial.contains("useradd: unsupported"),
        "the name admin was accepted; serial:\n{serial}"
    );
    assert_passwords_masked(&serial);
}

/// Pathological input at the password prompt: a paste longer than the
/// 64-byte password buffer is refused with `password too long`, nothing
/// but `*` reaches the console, the seat returns to `Login as:`, and a
/// normal login still works afterwards.
#[test]
fn shell_password_paste_typing_e2e() {
    let mut keys: Vec<(&str, &str)> = vec![
        ("o", "o"),
        ("w", "w"),
        ("n", "n"),
        ("e", "e"),
        ("r", "r"),
        ("ret", "Password: "),
    ];
    // 64 keys fill the buffer (each echoes a star); the 65th overflows.
    keys.extend(core::iter::repeat_n(("x", "*"), 64));
    keys.push(("x", "password too long"));
    keys.push(("o", "o"));
    keys.extend(LOGIN_ADMIN_KEYS.iter().skip(1).copied());
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "owner@galexy> ",
        Duration::from_millis(30),
        Duration::from_secs(150),
    );
    assert!(
        serial.contains("password too long"),
        "overlong paste was not refused; serial:\n{serial}"
    );
    assert_passwords_masked(&serial);
}

/// Headless `cargo run` is COM1. The strip has to show on the last row
/// while the cursor stays on the input line above it. The fake terminal
/// reports the cursor already on that last row.
#[test]
fn headless_status_bar_on_com1() {
    let serial = boot_status_terminal(&image("galexy-os"));
    let park = serial
        .find("\u{1b}[23;8H")
        .unwrap_or_else(|| panic!("cursor was not parked above the status row; serial:\n{serial}"));
    let paint = serial
        .find("F1 | up ")
        .unwrap_or_else(|| panic!("headless status strip missing; serial:\n{serial}"));
    assert!(
        park < paint,
        "status paint ran before the cursor left the last row; serial:\n{serial}"
    );
    assert!(
        serial[paint..].contains("\u{1b}8"),
        "status paint did not restore the cursor; serial:\n{serial}"
    );
    assert!(
        serial.contains("\u{1b}[1;23r"),
        "scroll region did not reserve the status row; serial:\n{serial}"
    );
    assert!(
        serial.contains("heap "),
        "headless status strip missing the heap field; serial:\n{serial}"
    );
    assert!(
        common::status_strip_live_tasks(&serial),
        "status bar tasks stayed at 0; serial:\n{serial}"
    );
    assert!(
        !serial.contains("\u{1b}[999;"),
        "status strip guessed row 999 and covered the prompt; serial:\n{serial}"
    );
    let visible = common::strip_host_chrome(&serial);
    assert!(
        !visible.contains("F1 | up "),
        "status strip leaked into the console transcript:\n{visible}"
    );
}

/// `cargo run` leaves kernel log lines off COM1. The login prompt is the
/// console mirror, so it still arrives headless. `--debug` is the suite's
/// fw_cfg item, covered by every other boot that waits on `[boot]`.
#[test]
fn kernel_log_hidden_on_headless_console() {
    let serial = boot_quiet_until(&image("galexy-os"), Duration::from_secs(90), |text| {
        text.contains("Login as:")
    });
    assert!(
        serial.contains("Login as:"),
        "headless console never reached login; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[boot] main loop ready"),
        "kernel log leaked onto the headless console; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[ioapic]"),
        "kernel log leaked onto the headless console; serial:\n{serial}"
    );
}

/// Headless COM1 is a console, not just a log: bytes written to the UART
/// log in (DEL is backspace, CR is Enter) and the password stays masked.
#[test]
fn uart_console_login_e2e() {
    let serial = uart_login_serial(&image("galexy-os"));
    assert!(
        serial.contains("[ioapic] serial: isa irq 4"),
        "COM1 was not routed; serial:\n{serial}"
    );
    assert!(
        serial.contains("owner@galexy>"),
        "UART login never reached the harness prompt; serial:\n{serial}"
    );
    assert_passwords_masked(&serial);
}

/// Boot login screen + CLI `login admin` both mask the password on COM1.
#[test]
fn shell_secret_prompt_typing_e2e() {
    let keys = with_login(LOGIN_CLI_PROMPT_KEYS);
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "owner@galexy> ",
        Duration::from_millis(30),
        Duration::from_secs(120),
    );
    assert_passwords_masked(&serial);
    let prompts = serial.matches("Password: ").count();
    assert!(
        prompts >= 2,
        "expected boot + CLI password prompts; serial:\n{serial}"
    );
}

/// The ring-3 shell's query caps: typed `stats` / `threads` / `tasks` /
/// `ls` come back as console text (screen + serial), including a live
/// thread and the `testing/` directory.
#[test]
fn shell_query_typing_e2e() {
    let keys = with_login(QUERY_AFTER_LOGIN);
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "",
        Duration::from_millis(30),
        Duration::from_secs(90),
    );
    assert_passwords_masked(&serial);
    assert!(
        serial.contains("uptime:"),
        "typed `stats` never produced the uptime line; serial:\n{serial}"
    );
    assert!(
        serial.contains("frames free:"),
        "typed `stats` never produced the frame line; serial:\n{serial}"
    );
    assert!(
        serial.contains("galfs:") && serial.contains("blocks"),
        "typed `stats` never produced the galfs line; serial:\n{serial}"
    );
    assert!(
        serial.contains("thread-a:"),
        "typed `threads` never listed thread-a; serial:\n{serial}"
    );
    let tasks_at = serial
        .rfind("tasks: ")
        .unwrap_or_else(|| panic!("typed `tasks` never produced the task line; serial:\n{serial}"));
    let listing = &serial[tasks_at..];
    let live: String = listing["tasks: ".len()..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    assert!(
        live.parse::<u32>().ok().is_some_and(|n| n > 0),
        "tasks listing reported no live programs; serial:\n{serial}"
    );
    assert!(
        listing.contains("id=")
            && listing.contains("name=shell")
            && listing.contains("name=init")
            && listing.contains("tty=")
            && listing.contains("cpu=")
            && listing.contains("parent=init")
            && listing.contains(" key cpu="),
        "typed `tasks` never listed tty, wait, cpu, and parent; serial:\n{serial}"
    );
    let dash = serial
        .find("command center")
        .unwrap_or_else(|| panic!("login dashboard missing; serial:\n{serial}"));
    let glance = &serial[dash..tasks_at];
    let label = glance
        .find("Tasks")
        .unwrap_or_else(|| panic!("login dashboard did not show tasks; serial:\n{serial}"));
    let line_end = glance[label..]
        .find('\n')
        .map(|n| label + n)
        .unwrap_or(glance.len());
    assert!(
        glance[label..line_end].chars().any(|c| c.is_ascii_digit()),
        "login dashboard tasks line had no count; serial:\n{serial}"
    );
    assert!(
        serial.contains("Galexy.OS v1.0.0"),
        "login banner is not 1.0.0; serial:\n{serial}"
    );
    assert!(
        serial.contains("bell\n"),
        "typed `ls` never listed bell; serial:\n{serial}"
    );
    assert!(
        serial.contains("testing/\n"),
        "typed `ls` never listed testing/; serial:\n{serial}"
    );
}

/// Typing `shell` is refused: F1–F12 own those task names.
#[test]
fn shell_nested_spawn_refused_e2e() {
    let keys = with_login(SHELL_RESERVE_KEYS);
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "shell: reserved",
        Duration::from_millis(30),
        Duration::from_secs(60),
    );
    assert!(
        serial.contains("shell: reserved"),
        "typed `shell` was not refused; serial:\n{serial}"
    );
    assert!(
        !serial.contains("keyboard denied"),
        "typed `shell` started a keyboard-less shell; serial:\n{serial}"
    );
}

/// Default-build audit (Milestone 52): the main image's shell has no
/// `crash` command — that seam lives only in the `galexy-os-crashseam`
/// ramdisk. Typing it is `command not found` and the seat stays up.
#[test]
fn default_image_has_no_crash_seam_e2e() {
    let keys = with_login(&[
        ("c", "c"),
        ("r", "r"),
        ("a", "a"),
        ("s", "s"),
        ("h", "h"),
        ("ret", "crash: command not found"),
    ]);
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "owner@galexy> ",
        Duration::from_millis(30),
        Duration::from_secs(60),
    );
    assert!(
        serial.contains("crash: command not found"),
        "default shell accepted `crash`; serial:\n{serial}"
    );
    assert!(
        !serial.contains("task 'shell' exited (page fault)"),
        "default shell faulted on `crash`; serial:\n{serial}"
    );
}

/// `mkdir` / `cd`, a failed `cd` that keeps the prompt, `echo *`, and
/// `echo quiz | cat`.
const PIPE_GLOB_KEYS: &[(&str, &str)] = &[
    ("m", "m"),
    ("k", "k"),
    ("d", "d"),
    ("i", "i"),
    ("r", "r"),
    ("spc", " "),
    ("b", "b"),
    ("o", "o"),
    ("x", "x"),
    ("ret", "owner@galexy> "),
    ("c", "c"),
    ("d", "d"),
    ("spc", " "),
    ("b", "b"),
    ("o", "o"),
    ("x", "x"),
    ("ret", "owner@galexy:/box> "),
    ("c", "c"),
    ("d", "d"),
    ("spc", " "),
    ("n", "n"),
    ("o", "o"),
    ("p", "p"),
    ("e", "e"),
    ("ret", "cd: no such directory"),
    ("t", "t"),
    ("o", "o"),
    ("u", "u"),
    ("c", "c"),
    ("h", "h"),
    ("spc", " "),
    ("a", "a"),
    ("a", "a"),
    ("ret", "owner@galexy:/box> "),
    ("t", "t"),
    ("o", "o"),
    ("u", "u"),
    ("c", "c"),
    ("h", "h"),
    ("spc", " "),
    ("b", "b"),
    ("b", "b"),
    ("ret", "owner@galexy:/box> "),
    ("e", "e"),
    ("c", "c"),
    ("h", "h"),
    ("o", "o"),
    ("spc", " "),
    ("shift+8", "*"),
    ("ret", "aa bb\n"),
    ("e", "e"),
    ("c", "c"),
    ("h", "h"),
    ("o", "o"),
    ("spc", " "),
    ("q", "q"),
    ("u", "u"),
    ("i", "i"),
    ("z", "z"),
    ("spc", " "),
    ("shift+backslash", "|"),
    ("spc", " "),
    ("c", "c"),
    ("a", "a"),
    ("t", "t"),
    ("ret", "quiz\n"),
];

/// Pipelines, `uptime`, `ls -l`, `history`, and a background job.
const USERLAND_KEYS: &[(&str, &str)] = &[
    ("b", "b"),
    ("e", "e"),
    ("tab", "bell "),
    ("ret", "owner@galexy> "),
    ("e", "e"),
    ("c", "c"),
    ("h", "h"),
    ("o", "o"),
    ("spc", " "),
    ("z", "z"),
    ("e", "e"),
    ("d", "d"),
    ("minus", "-"),
    ("6", "6"),
    ("6", "6"),
    ("spc", " "),
    ("shift+backslash", "|"),
    ("spc", " "),
    ("g", "g"),
    ("r", "r"),
    ("e", "e"),
    ("p", "p"),
    ("spc", " "),
    ("z", "z"),
    ("e", "e"),
    ("d", "d"),
    ("spc", " "),
    ("shift+backslash", "|"),
    ("spc", " "),
    ("h", "h"),
    ("e", "e"),
    ("a", "a"),
    ("d", "d"),
    // `zed-66` only. A kernel `Ns:` line can land between the payload
    // and its newline, so the sync must not require `\n`.
    ("ret", "zed-66"),
    ("u", "u"),
    ("p", "p"),
    ("t", "t"),
    ("i", "i"),
    ("m", "m"),
    ("e", "e"),
    ("ret", "uptime:"),
    ("l", "l"),
    ("s", "s"),
    ("spc", " "),
    ("minus", "-"),
    ("l", "l"),
    ("ret", "? 0 bell"),
    ("e", "e"),
    ("c", "c"),
    ("h", "h"),
    ("o", "o"),
    ("spc", " "),
    ("n", "n"),
    ("o", "o"),
    ("t", "t"),
    ("e", "e"),
    ("6", "6"),
    ("6", "6"),
    ("ret", "note66\n"),
    ("h", "h"),
    ("i", "i"),
    ("s", "s"),
    ("t", "t"),
    ("o", "o"),
    ("r", "r"),
    ("y", "y"),
    ("ret", "note66"),
    ("e", "e"),
    ("c", "c"),
    ("h", "h"),
    ("o", "o"),
    ("spc", " "),
    ("h", "h"),
    ("i", "i"),
    ("spc", " "),
    ("shift+7", "&"),
    ("ret", "owner@galexy> "),
    ("j", "j"),
    ("o", "o"),
    ("b", "b"),
    ("s", "s"),
    ("ret", "[1] echo"),
];

#[test]
fn shell_userland_typing_e2e() {
    let keys = with_login(USERLAND_KEYS);
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "[1] echo",
        Duration::from_millis(30),
        Duration::from_secs(180),
    );
    assert!(
        serial.matches("zed-66").count() >= 2,
        "pipeline did not print zed-66; serial:\n{serial}"
    );
    assert!(
        serial.contains("uptime:"),
        "uptime did not print; serial:\n{serial}"
    );
    assert!(
        serial.contains("[1] echo"),
        "jobs did not list the background echo; serial:\n{serial}"
    );
}

#[test]
fn shell_pipeline_glob_typing_e2e() {
    let keys = with_login(PIPE_GLOB_KEYS);
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "quiz\n",
        Duration::from_millis(30),
        Duration::from_secs(180),
    );
    let missed = serial
        .find("cd: no such directory")
        .unwrap_or_else(|| panic!("failed cd did not report; serial:\n{serial}"));
    assert!(
        serial[missed..].contains("owner@galexy:/box> "),
        "failed cd changed the prompt; serial:\n{serial}"
    );
    assert!(
        serial.contains("aa bb\n"),
        "glob did not expand echo *; serial:\n{serial}"
    );
    assert!(
        serial.contains("quiz\n"),
        "echo | cat did not print the payload; serial:\n{serial}"
    );
}

/// `cat testing/banner.txt`, a scratch file written with `echo`, and
/// `mkdir` / `cd` / `ls`. `testing/hello` is not console text. A tar
/// name cannot be replaced.
/// `rm` drops a scratch file and refuses a directory that still has a child.
#[test]
fn shell_util_typing_e2e() {
    util_typing_e2e_on("galexy-os");
}

/// `ls testing` lists that directory. The shell used to reject every
/// argument except `-l`, so a subdirectory never reached the program.
#[test]
fn shell_ls_subdir_typing_e2e() {
    let serial = boot_typed(
        "galexy-os",
        &[
            ("ls testing", "banner.txt\n"),
            ("ls -l testing", "? 0 banner.txt"),
            ("ls testing/", "banner.txt\n"),
            ("ls /", "testing/\n"),
            ("ls testing/banner.txt", "ls: not a directory"),
            ("ls missing", "ls: no such directory"),
            ("ls -x", "ls: usage: ls [-l] [path]"),
        ],
        "ls: usage: ls [-l] [path]",
        Duration::from_secs(120),
    );
    assert_passwords_masked(&serial);
    assert!(
        !serial.contains("[PANIC]"),
        "ls subdir panicked; serial:\n{serial}"
    );
    assert!(
        serial.contains("banner.txt\n"),
        "ls testing did not list banner.txt; serial:\n{serial}"
    );
    assert!(
        serial.contains("? 0 banner.txt"),
        "ls -l testing did not stat the child; serial:\n{serial}"
    );
}

/// `edit note`: type two lines, move with the arrows, save, leave, reopen,
/// append `!`, save again, then `cat` the file. Tab is one byte drawn to
/// the next column of 8 (`hi` then Tab lands on `@1,9@`; one backspace
/// returns to `@1,3@`). A second file stores that byte and `cat` prints
/// it. The status marker `@line,col@` is 1-based and is reprinted on
/// every redraw, so each key syncs on the marker from that redraw.
#[test]
fn shell_edit_typing_e2e() {
    edit_typing_e2e_on("galexy-os");
}

/// Same keystrokes on the `gxld`-linked ramdisk.
#[test]
fn gxld_image_edit_typing_e2e() {
    edit_typing_e2e_on("galexy-os-gxld");
}

const EDIT_KEYS: &[(&str, &str)] = &[
    ("e", "e"),
    ("d", "d"),
    ("i", "i"),
    ("t", "t"),
    ("spc", " "),
    ("n", "n"),
    ("o", "o"),
    ("t", "t"),
    ("e", "e"),
    ("ret", "@1,1@"),
    ("h", "@1,2@"),
    ("i", "@1,3@"),
    // `hi` sits at display column 2, so one tab runs to column 8
    // (`@1,9@`). One backspace deletes that byte.
    ("tab", "@1,9@"),
    ("backspace", "@1,3@"),
    // Ctrl-G used to repeat the shortcut bar. The page lists keys that
    // are not on that bar; the next key closes it and is not inserted.
    ("ctrl+g", "close this help"),
    ("x", "@1,3@"),
    ("left", "@1,2@"),
    ("right", "@1,3@"),
    ("ret", "@2,1@"),
    ("y", "@2,2@"),
    ("o", "@2,3@"),
    ("ctrl+o", "Wrote 5"),
    ("ctrl+x", "owner@galexy> "),
    ("e", "e"),
    ("d", "d"),
    ("i", "i"),
    ("t", "t"),
    ("spc", " "),
    ("n", "n"),
    ("o", "o"),
    ("t", "t"),
    ("e", "e"),
    ("ret", "@1,1@"),
    ("ctrl+e", "@1,3@"),
    ("shift+1", "@1,4@"),
    ("ctrl+o", "Wrote 6"),
    ("ctrl+x", "owner@galexy> "),
    ("c", "c"),
    ("a", "a"),
    ("t", "t"),
    ("spc", " "),
    ("n", "n"),
    ("o", "o"),
    ("t", "t"),
    ("e", "e"),
    ("ret", "hi!\nyo\n"),
    // A saved tab is the byte itself. At column 0 it stops at column 8.
    // The buffer is that byte plus `!` (no trailing newline), so the
    // status line says `Wrote 2`.
    ("e", "e"),
    ("d", "d"),
    ("i", "i"),
    ("t", "t"),
    ("spc", " "),
    ("t", "t"),
    ("a", "a"),
    ("b", "b"),
    ("ret", "@1,1@"),
    ("tab", "@1,9@"),
    ("shift+1", "@1,10@"),
    ("ctrl+o", "Wrote 2"),
    ("ctrl+x", "owner@galexy> "),
    ("c", "c"),
    ("a", "a"),
    ("t", "t"),
    ("spc", " "),
    ("t", "t"),
    ("a", "a"),
    ("b", "b"),
    ("ret", "\t!\n"),
];

/// `edit t.rs` typing `pri` lists `println` before Ctrl-T. `edit h.py`
/// typing `pri` lists `print`. Ctrl-T still accepts the Rust word.
#[test]
fn shell_edit_complete_typing_e2e() {
    let keys = with_login(&[
        ("e", "e"),
        ("d", "d"),
        ("i", "i"),
        ("t", "t"),
        ("spc", " "),
        ("t", "t"),
        ("dot", "."),
        ("r", "r"),
        ("s", "s"),
        ("ret", "@1,1@"),
        ("p", "p"),
        ("r", "r"),
        ("i", "i"),
        ("ctrl+t", "@1,8@"),
        ("ctrl+x", "Unsaved"),
        ("ctrl+x", "owner@galexy> "),
        ("e", "e"),
        ("d", "d"),
        ("i", "i"),
        ("t", "t"),
        ("spc", " "),
        ("h", "h"),
        ("dot", "."),
        ("p", "p"),
        ("y", "y"),
        ("ret", "@1,1@"),
        ("p", "p"),
        ("r", "r"),
        ("i", "i"),
        ("ctrl+x", "Unsaved"),
        ("ctrl+x", "owner@galexy> "),
    ]);
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "owner@galexy> ",
        Duration::from_millis(30),
        Duration::from_secs(180),
    );
    let rust = serial
        .find("println")
        .expect("typing pri did not list println");
    let python = serial[rust..]
        .find("Python")
        .map(|off| rust + off)
        .expect("edit h.py did not name Python");
    assert!(
        serial[python..].contains("print"),
        "typing pri in Python did not list print; serial:\n{serial}"
    );
    assert!(
        !serial[python..].contains("println"),
        "the Python list invented a Rust name; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[user task panicked]"),
        "edit panicked; serial:\n{serial}"
    );
}

/// `edit t.rs`: line numbers are on the gutter, Ctrl-T turns `pri` into
/// `println`, and `{` is reported as an unclosed brace.
#[test]
fn shell_edit_lang_typing_e2e() {
    let keys = with_login(&[
        ("e", "e"),
        ("d", "d"),
        ("i", "i"),
        ("t", "t"),
        ("spc", " "),
        ("t", "t"),
        ("dot", "."),
        ("r", "r"),
        ("s", "s"),
        ("ret", "@1,1@"),
        ("p", "p"),
        ("r", "r"),
        ("i", "i"),
        ("ctrl+t", "println"),
        ("shift+bracket_left", "unclosed"),
        ("ctrl+x", "Unsaved"),
        ("ctrl+x", "owner@galexy> "),
    ]);
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "owner@galexy> ",
        Duration::from_millis(30),
        Duration::from_secs(180),
    );
    assert!(
        serial.contains("   1|"),
        "edit did not draw a line number; serial:\n{serial}"
    );
    assert!(
        serial.contains("\u{1b}[7m"),
        "edit title was not reverse; serial:\n{serial}"
    );
    assert!(
        serial.contains("Rust"),
        "a .rs buffer did not name Rust; serial:\n{serial}"
    );
    assert!(
        serial.contains("println"),
        "Ctrl-T did not complete println; serial:\n{serial}"
    );
    assert!(
        serial.contains("unclosed"),
        "the open brace was not reported; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[user task panicked]"),
        "edit panicked; serial:\n{serial}"
    );
}

/// `nano note` is the screen editor. A leftover ramdisk ELF named `nano`
/// used to start without the keyboard grant and exit `keyboard denied`.
#[test]
fn shell_nano_alias_typing_e2e() {
    let keys = with_login(&[
        ("n", "n"),
        ("a", "a"),
        ("n", "n"),
        ("o", "o"),
        ("spc", " "),
        ("n", "n"),
        ("o", "o"),
        ("t", "t"),
        ("e", "e"),
        ("ret", "@1,1@"),
        ("ctrl+x", "owner@galexy> "),
    ]);
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "owner@galexy> ",
        Duration::from_millis(30),
        Duration::from_secs(180),
    );
    assert!(
        serial.contains("galexy edit"),
        "nano did not open the editor; serial:\n{serial}"
    );
    assert!(
        serial.contains("[loader] program 'edit' ready"),
        "nano did not spawn edit; serial:\n{serial}"
    );
    assert!(
        !serial.contains("keyboard denied"),
        "nano was spawned without the keyboard grant; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[loader] program 'nano' ready"),
        "a stale nano ELF was launched; serial:\n{serial}"
    );
}

fn edit_typing_e2e_on(image_name: &str) {
    let keys = with_login(EDIT_KEYS);
    let serial = boot_and_type(
        &image(image_name),
        &keys,
        "[boot] main loop ready",
        "\t!\n",
        Duration::from_millis(30),
        Duration::from_secs(240),
    );
    assert!(
        serial.contains("Wrote 5"),
        "edit did not save the first buffer; serial:\n{serial}"
    );
    assert!(
        serial.contains("Wrote 6"),
        "edit did not save the reopened buffer; serial:\n{serial}"
    );
    assert!(
        serial.contains("hi!\nyo\n"),
        "cat did not print the edited file; serial:\n{serial}"
    );
    assert!(
        serial.contains("\t!\n"),
        "cat did not print the saved tab; serial:\n{serial}"
    );
    assert!(
        !serial.contains("edit: keyboard denied"),
        "edit was spawned without the keyboard grant; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[pf] ring-3 task fault"),
        "edit faulted; serial:\n{serial}"
    );
}

/// Milestone 74/75: the login image carries `rustc`, and the kernel
/// imports `srlib/` before the prompt. No arguments, so the shell's
/// existing bare-name launch is enough. That launch does not pass
/// session tokens, so the compiler still cannot open the galfs JSON;
/// the proof here is the import line, then the compiler's own usage
/// text rather than `command not found`.
#[test]
fn rustc_image_login_typing_e2e() {
    if env!("GALEXY_HAVE_RUSTC") != "1" {
        eprintln!("rustc_image_login_typing_e2e: skipped (no target/galexy-rustc/rustc)");
        return;
    }
    let keys = with_login(&[
        ("r", "r"),
        ("u", "u"),
        ("s", "s"),
        ("t", "t"),
        ("c", "c"),
        ("ret", "Usage: rustc"),
    ]);
    let serial = boot_and_type(
        &image("galexy-os-rustc"),
        &keys,
        "[boot] main loop ready",
        "Usage: rustc",
        Duration::from_millis(30),
        Duration::from_secs(360),
    );
    let sysroot = serial
        .find("rustc-sysroot: 33 entries")
        .expect("sysroot import line missing");
    let ready = serial
        .find("[boot] main loop ready")
        .expect("boot ready line missing");
    assert!(
        sysroot < ready,
        "sysroot import ran after the prompt; serial:\n{serial}"
    );
    assert!(
        serial.contains("Usage: rustc"),
        "rustc did not run; serial:\n{serial}"
    );
    assert!(
        !serial.contains("command not found"),
        "shell rejected rustc; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[pf] ring-3 task fault"),
        "rustc faulted; serial:\n{serial}"
    );
}

/// Milestone 76: a ramdisk program with arguments gets a NUL argv,
/// inherits the session, and the prompt returns after it exits.
#[test]
fn rustc_print_cfg_typing_e2e() {
    if env!("GALEXY_HAVE_RUSTC") != "1" {
        eprintln!("rustc_print_cfg_typing_e2e: skipped (no target/galexy-rustc/rustc)");
        return;
    }
    let keys = with_login(&[
        ("r", "r"),
        ("u", "u"),
        ("s", "s"),
        ("t", "t"),
        ("c", "c"),
        ("spc", " "),
        ("minus", "-"),
        ("minus", "-"),
        ("p", "p"),
        ("r", "r"),
        ("i", "i"),
        ("n", "n"),
        ("t", "t"),
        ("spc", " "),
        ("c", "c"),
        ("f", "f"),
        ("g", "g"),
        ("ret", "owner@galexy>"),
    ]);
    let serial = boot_and_type(
        &image("galexy-os-rustc"),
        &keys,
        "[boot] main loop ready",
        "target_os=\"galexy\"",
        Duration::from_millis(30),
        Duration::from_secs(360),
    );
    let cfg = serial
        .find("target_os=\"galexy\"")
        .expect("rustc --print cfg did not report target_os");
    let prompt = serial
        .rfind("owner@galexy>")
        .expect("prompt missing after rustc");
    assert!(
        cfg < prompt,
        "prompt did not return after rustc --print cfg; serial:\n{serial}"
    );
    assert!(
        serial.contains("panic=\"abort\""),
        "cfg missing panic=abort; serial:\n{serial}"
    );
    assert!(
        !serial.contains("command not found"),
        "shell rejected rustc --print cfg; serial:\n{serial}"
    );
    assert!(
        !serial.contains("target file"),
        "rustc could not read the target JSON; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[pf] ring-3 task fault"),
        "rustc faulted; serial:\n{serial}"
    );
}

/// Milestone 77: type a one-line hello, compile it, run `/hello`.
///
/// The source is `fn main(){println!("hello from rustc on galexy");}`
/// written with `echo … > hello.rs` (66 bytes, under `LINE_MAX`).
#[test]
fn rustc_hello_typing_e2e() {
    if env!("GALEXY_HAVE_RUSTC") != "1" {
        eprintln!("rustc_hello_typing_e2e: skipped (no target/galexy-rustc/rustc)");
        return;
    }
    let keys = with_login(&[
        ("e", "e"),
        ("c", "c"),
        ("h", "h"),
        ("o", "o"),
        ("spc", " "),
        ("f", "f"),
        ("n", "n"),
        ("spc", " "),
        ("m", "m"),
        ("a", "a"),
        ("i", "i"),
        ("n", "n"),
        ("shift+9", "("),
        ("shift+0", ")"),
        ("shift+bracket_left", "{"),
        ("p", "p"),
        ("r", "r"),
        ("i", "i"),
        ("n", "n"),
        ("t", "t"),
        ("l", "l"),
        ("n", "n"),
        ("shift+1", "!"),
        ("shift+9", "("),
        ("shift+apostrophe", "\""),
        ("h", "h"),
        ("e", "e"),
        ("l", "l"),
        ("l", "l"),
        ("o", "o"),
        ("spc", " "),
        ("f", "f"),
        ("r", "r"),
        ("o", "o"),
        ("m", "m"),
        ("spc", " "),
        ("r", "r"),
        ("u", "u"),
        ("s", "s"),
        ("t", "t"),
        ("c", "c"),
        ("spc", " "),
        ("o", "o"),
        ("n", "n"),
        ("spc", " "),
        ("g", "g"),
        ("a", "a"),
        ("l", "l"),
        ("e", "e"),
        ("x", "x"),
        ("y", "y"),
        ("shift+apostrophe", "\""),
        ("shift+0", ")"),
        ("semicolon", ";"),
        ("shift+bracket_right", "}"),
        ("spc", " "),
        ("shift+dot", ">"),
        ("spc", " "),
        ("h", "h"),
        ("e", "e"),
        ("l", "l"),
        ("l", "l"),
        ("o", "o"),
        ("dot", "."),
        ("r", "r"),
        ("s", "s"),
        ("ret", "owner@galexy>"),
        ("r", "r"),
        ("u", "u"),
        ("s", "s"),
        ("t", "t"),
        ("c", "c"),
        ("spc", " "),
        ("h", "h"),
        ("e", "e"),
        ("l", "l"),
        ("l", "l"),
        ("o", "o"),
        ("dot", "."),
        ("r", "r"),
        ("s", "s"),
        ("spc", " "),
        ("minus", "-"),
        ("o", "o"),
        ("spc", " "),
        ("slash", "/"),
        ("h", "h"),
        ("e", "e"),
        ("l", "l"),
        ("l", "l"),
        ("o", "o"),
        ("ret", "owner@galexy>"),
        ("slash", "/"),
        ("h", "h"),
        ("e", "e"),
        ("l", "l"),
        ("l", "l"),
        ("o", "o"),
        ("ret", "hello from rustc on galexy"),
    ]);
    let serial = boot_and_type(
        &image("galexy-os-rustc"),
        &keys,
        "[boot] main loop ready",
        "hello from rustc on galexy",
        Duration::from_millis(30),
        Duration::from_secs(900),
    );
    let first = serial
        .find("hello from rustc on galexy")
        .expect("source line was not echoed");
    assert!(
        serial[first + 1..].contains("hello from rustc on galexy"),
        "/hello did not print; serial:\n{serial}"
    );
    assert!(
        serial.rfind("owner@galexy>").is_some(),
        "prompt missing; serial:\n{serial}"
    );
    assert!(
        !serial.contains("command not found"),
        "shell rejected a command; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[pf] ring-3 task fault"),
        "a program faulted; serial:\n{serial}"
    );
    assert!(
        !serial.contains("error:"),
        "rustc reported an error; serial:\n{serial}"
    );
    assert!(
        !serial.contains("target file"),
        "rustc could not read the target JSON; serial:\n{serial}"
    );
    assert!(
        !serial.contains("`--edition` is unspecified"),
        "rustc was started without an edition; serial:\n{serial}"
    );
}

/// `rustc test.rs` after a sealed volume is unlocked.
///
/// Boot 1 chooses a passphrase and seals the disk. Loading that seal
/// on boot 2 replaces the RAM tree, and the rlib bodies were never in
/// the v12 image. Boot 2 unlocks and compiles with no `--edition` and
/// no `--target`.
#[test]
fn rustc_after_unlock_typing_e2e() {
    if env!("GALEXY_HAVE_RUSTC") != "1" {
        eprintln!("rustc_after_unlock_typing_e2e: skipped (no target/galexy-rustc/rustc)");
        return;
    }
    let disk = common::fresh_galfs_image("rustc-unlock");
    let mut seal: Vec<(&str, &str)> = CREATE_VOLUME_KEYS.to_vec();
    seal.extend(LOGIN_ADMIN_TESTPASS_KEYS.iter().copied());
    seal.extend_from_slice(&SYNC_WHOAMI_KEYS[..5]);
    // The copy runs after `sync` has already echoed the prompt. An empty
    // final marker returns at that echo and kills the guest while the
    // ~90 MiB import is still allocating.
    let serial1 = common::boot_and_type_galfs(
        &image("galexy-os-rustc"),
        &disk,
        &seal,
        "Disk: ",
        "rustc-sysroot:",
        Duration::from_millis(30),
        Duration::from_secs(600),
    );
    assert!(
        !serial1.contains("[PANIC]"),
        "boot 1 panicked; serial:\n{serial1}"
    );
    assert!(
        serial1.contains("[galfs] formatted sealed disk"),
        "fresh disk was not sealed; serial:\n{serial1}"
    );
    assert!(
        serial1.contains("rustc-sysroot:"),
        "sysroot was not imported after the first unlock; serial:\n{serial1}"
    );

    let mut keys: Vec<(&str, &str)> = UNLOCK_GALFS_KEYS.to_vec();
    // Hold the username until the post-unlock copy prints. Typing `rustc`
    // while that copy is still running is the missing-target-file race.
    keys.last_mut().expect("unlock keys").1 = "rustc-sysroot:";
    keys.extend(LOGIN_ADMIN_TESTPASS_KEYS.iter().copied());
    keys.extend_from_slice(RUSTC_TEST_RS_KEYS);
    let serial = common::boot_and_type_galfs(
        &image("galexy-os-rustc"),
        &disk,
        &keys,
        "Volume passphrase: ",
        "t-ok",
        Duration::from_millis(30),
        Duration::from_secs(1200),
    );
    let sysroot = serial
        .rfind("rustc-sysroot:")
        .expect("boot 2 did not import the sysroot");
    let ready = serial
        .find("[boot] main loop ready")
        .expect("boot ready line missing");
    assert!(
        sysroot > ready,
        "sysroot import ran before unlock replaced the RAM tree; serial:\n{serial}"
    );
    let first = serial.find("t-ok").expect("source line was not echoed");
    assert!(
        serial[first + 1..].contains("t-ok"),
        "/t did not print; serial:\n{serial}"
    );
    assert!(
        !serial.contains("target file"),
        "rustc could not read the target JSON; serial:\n{serial}"
    );
    assert!(
        !serial.contains("`--edition` is unspecified"),
        "rustc was started without an edition; serial:\n{serial}"
    );
    assert!(
        !serial.contains("error:"),
        "rustc reported an error; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[pf] ring-3 task fault"),
        "a program faulted; serial:\n{serial}"
    );
}

/// `rustc test.rs` with no `-o` writes `test`. `ls` shows the source and
/// the binary, and typing `test` runs it. The compile prints neither ABI
/// warning from issue 162235.
#[test]
fn shell_rustc_default_out_typing_e2e() {
    if env!("GALEXY_HAVE_RUSTC") != "1" {
        eprintln!("shell_rustc_default_out_typing_e2e: skipped (no target/galexy-rustc/rustc)");
        return;
    }
    let mut owned = with_login(&[])
        .into_iter()
        .map(|(k, e)| (k.to_string(), e.to_string()))
        .collect::<Vec<_>>();
    owned.extend(type_line(
        "echo fn main(){println!(\"testing!!!\");} > test.rs",
        "owner@galexy>",
    ));
    owned.extend(type_line("rustc test.rs", "owner@galexy>"));
    owned.extend(type_line("ls", "owner@galexy>"));
    owned.extend(type_line("test", "testing!!!"));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(k, e)| (k.as_str(), e.as_str()))
        .collect();
    let serial = boot_and_type(
        &image("galexy-os-rustc"),
        &keys,
        "[boot] main loop ready",
        "testing!!!",
        Duration::from_millis(30),
        Duration::from_secs(900),
    );
    let ls_at = serial.rfind("owner@galexy> ls").expect("ls was not typed");
    let listing = &serial[ls_at..];
    let listing_end = listing
        .find("owner@galexy> test")
        .expect("test was not typed after ls");
    let listing = &listing[..listing_end];
    assert!(
        listing.contains("test.rs"),
        "ls hid test.rs; listing:\n{listing}"
    );
    assert!(
        listing.contains("\ntest\n"),
        "ls hid the test binary; listing:\n{listing}"
    );
    let first = serial
        .find("testing!!!")
        .expect("source line was not echoed");
    assert!(
        serial[first + 1..].contains("testing!!!"),
        "test did not print; serial:\n{serial}"
    );
    assert!(
        serial.contains("[loader] program '/test' ready"),
        "bare test did not spawn /test; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[pf] ring-3 task fault"),
        "a program faulted; serial:\n{serial}"
    );
    assert!(
        !serial.contains("command not found"),
        "shell rejected a command; serial:\n{serial}"
    );
    assert!(
        !serial.contains("error:"),
        "rustc reported an error; serial:\n{serial}"
    );
    assert!(
        !serial.contains("target feature `soft-float` must be enabled"),
        "rustc warned that soft-float is missing; serial:\n{serial}"
    );
    assert!(
        !serial.contains("target feature `sse` must be disabled"),
        "rustc warned that sse is enabled; serial:\n{serial}"
    );
}

/// `echo fn main(){println!("t-ok");} > t.rs`, then `rustc t.rs -o /t`, then `/t`.
const RUSTC_TEST_RS_KEYS: &[(&str, &str)] = &[
    ("e", "e"),
    ("c", "c"),
    ("h", "h"),
    ("o", "o"),
    ("spc", " "),
    ("f", "f"),
    ("n", "n"),
    ("spc", " "),
    ("m", "m"),
    ("a", "a"),
    ("i", "i"),
    ("n", "n"),
    ("shift+9", "("),
    ("shift+0", ")"),
    ("shift+bracket_left", "{"),
    ("p", "p"),
    ("r", "r"),
    ("i", "i"),
    ("n", "n"),
    ("t", "t"),
    ("l", "l"),
    ("n", "n"),
    ("shift+1", "!"),
    ("shift+9", "("),
    ("shift+apostrophe", "\""),
    ("t", "t"),
    ("minus", "-"),
    ("o", "o"),
    ("k", "k"),
    ("shift+apostrophe", "\""),
    ("shift+0", ")"),
    ("semicolon", ";"),
    ("shift+bracket_right", "}"),
    ("spc", " "),
    ("shift+dot", ">"),
    ("spc", " "),
    ("t", "t"),
    ("dot", "."),
    ("r", "r"),
    ("s", "s"),
    ("ret", "owner@galexy>"),
    ("r", "r"),
    ("u", "u"),
    ("s", "s"),
    ("t", "t"),
    ("c", "c"),
    ("spc", " "),
    ("t", "t"),
    ("dot", "."),
    ("r", "r"),
    ("s", "s"),
    ("spc", " "),
    ("minus", "-"),
    ("o", "o"),
    ("spc", " "),
    ("slash", "/"),
    ("t", "t"),
    ("ret", "owner@galexy>"),
    ("slash", "/"),
    ("t", "t"),
    ("ret", "t-ok"),
];

/// Passphrase `galfs` on a volume sealed by [`CREATE_VOLUME_KEYS`].
const UNLOCK_GALFS_KEYS: &[(&str, &str)] = &[
    ("g", "*"),
    ("a", "*"),
    ("l", "*"),
    ("f", "*"),
    ("s", "*"),
    ("ret", "Login as: "),
];

/// Milestone 69 differential: the `galexy-os-gxld` image carries init,
/// shell, hello and every util re-linked by `gxld` from the exact objects
/// and rlibs rustc hands `rust-lld`. Same keystrokes, same output.
#[test]
fn gxld_image_util_typing_e2e() {
    util_typing_e2e_on("galexy-os-gxld");
}

/// `hello` typed into the gxld-linked shell on the gxld-linked image.
#[test]
fn gxld_image_run_hello_typing_e2e() {
    let keys = with_login(RUN_HELLO_KEYS);
    let serial = boot_and_type(
        &image("galexy-os-gxld"),
        &keys,
        "[boot] main loop ready",
        "exited (syscall)",
        Duration::from_millis(30),
        Duration::from_secs(90),
    );
    assert!(
        serial.contains(HELLO_TEXT),
        "typed `hello` on the gxld image never produced user output; serial:\n{serial}"
    );
    assert!(
        serial.contains("exited (syscall)"),
        "user task exit marker missing on the gxld image; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[pf] ring-3 task fault"),
        "a gxld-linked program faulted; serial:\n{serial}"
    );
}

fn util_typing_e2e_on(image_name: &str) {
    let keys = with_login(UTIL_KEYS);
    let serial = boot_and_type(
        &image(image_name),
        &keys,
        "[boot] main loop ready",
        "rm: directory not empty",
        Duration::from_millis(30),
        Duration::from_secs(180),
    );
    assert!(
        serial.contains("plumbing works"),
        "typed `cat testing/banner.txt` missed the archive text; serial:\n{serial}"
    );
    assert!(
        serial.contains("scratch-hi\n"),
        "typed `echo >` did not round-trip; serial:\n{serial}"
    );
    assert!(
        serial.contains("more\n"),
        "typed `echo >>` did not append; serial:\n{serial}"
    );
    assert!(
        serial.contains("owner@galexy:/box> "),
        "typed `cd box` did not enter the directory; serial:\n{serial}"
    );
    assert!(
        serial.contains("inbox\n"),
        "typed create/write/read inside the directory failed; serial:\n{serial}"
    );
    assert!(
        serial.contains("box/"),
        "typed `ls` after `cd ..` missed the directory; serial:\n{serial}"
    );
    assert!(
        serial.contains("cat: not text"),
        "typed `cat testing/hello` should fail the console charset; serial:\n{serial}"
    );
    assert!(
        serial.contains("echo: cannot replace"),
        "typed `echo > bell` should be rejected; serial:\n{serial}"
    );
    assert!(
        serial.contains("cat: no such file"),
        "typed `rm note` should drop the scratch file; serial:\n{serial}"
    );
    assert!(
        serial.contains("rm: directory not empty"),
        "typed `rm box` should refuse a directory that still has a child; serial:\n{serial}"
    );
}

/// Login name and a shell command, edited in the middle of the line.
///
/// `ownr`, Left, Backspace, `n`, `e` is `owner`. `echo xqy`, Left, Left,
/// Right, Backspace submits `echo xy`. The Delete key is DEL and is the
/// same backspace. The old editor panicked when the cursor and the length
/// disagreed, which init reported as `[user task panicked]`.
const LINE_EDIT_LOGIN: &[(&str, &str)] = &[
    ("o", "o"),
    ("w", "w"),
    ("n", "n"),
    ("r", "r"),
    ("left", "\u{1b}[1D"),
    ("backspace", "\u{1b}[2D"),
    ("n", "\u{1b}[1D"),
    ("e", "\u{1b}[1D"),
    ("ret", "Password: "),
    ("t", "*"),
    ("e", "*"),
    ("s", "*"),
    ("t", "*"),
    ("p", "*"),
    ("a", "*"),
    ("s", "*"),
    ("s", "*"),
    ("ret", "owner@galexy> "),
];

const LINE_EDIT_ECHO: &[(&str, &str)] = &[
    ("e", "e"),
    ("c", "c"),
    ("h", "h"),
    ("o", "o"),
    ("spc", " "),
    ("x", "x"),
    ("q", "q"),
    ("y", "y"),
    ("left", "\u{1b}[1D"),
    ("left", "\u{1b}[1D"),
    ("right", "\u{1b}[1C"),
    ("backspace", "\u{1b}[2D"),
    ("ret", "xy\n"),
    ("e", "e"),
    ("c", "c"),
    ("h", "h"),
    ("o", "o"),
    ("spc", " "),
    ("x", "x"),
    ("q", "q"),
    ("y", "y"),
    ("left", "\u{1b}[1D"),
    ("delete", "\u{1b}[2D"),
    ("ret", "xy\n"),
];

#[test]
fn shell_line_edit_typing_e2e() {
    let mut keys = LINE_EDIT_LOGIN.to_vec();
    keys.extend(CLEAR_DEFAULT_PASSWD.iter().copied());
    keys.extend(LINE_EDIT_ECHO.iter().copied());
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "xy\n",
        Duration::from_millis(30),
        Duration::from_secs(180),
    );
    assert_passwords_masked(&serial);
    assert!(
        serial.matches("xy\n").count() >= 2,
        "edited echo did not print xy twice; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[user task panicked]"),
        "shell panicked while editing; serial:\n{serial}"
    );
    assert!(
        !serial.contains("command not found"),
        "edited line was not echo; serial:\n{serial}"
    );
}

/// Cap-wait exit status surfaces as `echo $?`.
#[test]
fn shell_echo_status_typing_e2e() {
    let keys = with_login(STATUS_AFTER_LOGIN);
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "",
        Duration::from_millis(30),
        Duration::from_secs(90),
    );
    assert_passwords_masked(&serial);
    assert!(
        serial.contains("hi\n"),
        "typed `echo hi` never printed; serial:\n{serial}"
    );
    // Builtin `echo $?` after a successful utility Cap-wait.
    assert!(
        serial.contains("0\n"),
        "typed `echo $?` never printed 0; serial:\n{serial}"
    );
}

/// `help` during must-change (before `passwd`) — sectioned output.
/// Sync on a late keys blurb so the console budget can drain across ticks.
const HELP_DURING_MUST_CHANGE: &[(&str, &str)] = &[
    ("h", "h"),
    ("e", "e"),
    ("l", "l"),
    ("p", "p"),
    ("ret", "history (saved on logout)"),
];

#[test]
fn shell_help_typing_e2e() {
    let mut keys = LOGIN_ADMIN_KEYS.to_vec();
    keys.extend(HELP_DURING_MUST_CHANGE.iter().copied());
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "the user created at setup is the administrator",
        Duration::from_millis(30),
        Duration::from_secs(90),
    );
    assert!(
        serial.contains("[kbd] virtio-input"),
        "QMP typing must land on virtio-input; serial:\n{serial}"
    );
    assert_passwords_masked(&serial);
    assert!(
        serial.contains("Galexy.OS shell\n"),
        "typed `help` missing title; serial:\n{serial}"
    );
    for section in ["files\n", "session\n", "caps\n", "system\n", "keys\n"] {
        assert!(
            serial.contains(section),
            "typed `help` missing section {section:?}; serial:\n{serial}"
        );
    }
    assert!(
        serial.contains("list directory") && serial.contains("flush galfs to disk"),
        "typed `help` missing files blurbs; serial:\n{serial}"
    );
    assert!(
        serial.contains("dashboard (alias: dashboard)"),
        "typed `help` missing fetch row; serial:\n{serial}"
    );
    assert!(
        serial.contains("masked password + confirm prompts"),
        "typed `help` missing passwd blurb; serial:\n{serial}"
    );
    assert!(
        serial.contains("history (saved on logout)"),
        "typed `help` missing keys blurb; serial:\n{serial}"
    );
    assert!(
        serial.contains("the user created at setup is the administrator"),
        "typed `help` missing notes; serial:\n{serial}"
    );
}

/// Username plus Enter on the i8042, so QMP is not only hitting virtio-input.
/// `Password:` cannot be spelled by the boot log, unlike a single letter.
#[test]
fn shell_ps2_typing_e2e() {
    let serial = boot_and_type_ps2(
        &image("galexy-os"),
        &LOGIN_ADMIN_KEYS[..6],
        "[boot] main loop ready",
        "Password: ",
        Duration::from_millis(30),
        Duration::from_secs(90),
    );
    assert!(
        serial.contains("[kbd] ps/2 i8042"),
        "PS/2 fallback was not selected; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[kbd] virtio-input"),
        "PS/2 boot must not claim virtio-input; serial:\n{serial}"
    );
}

/// Login dashboard + in-session up-arrow recall, then logout persists
/// `shell.history` for the next login.
const COMMAND_CENTER_KEYS: &[(&str, &str)] = &[
    ("e", "e"),
    ("c", "c"),
    ("h", "h"),
    ("o", "o"),
    ("spc", " "),
    ("a", "a"),
    ("a", "a"),
    ("ret", "aa\n"),
    ("e", "e"),
    ("c", "c"),
    ("h", "h"),
    ("o", "o"),
    ("spc", " "),
    ("b", "b"),
    ("b", "b"),
    ("ret", "bb\n"),
    // ArrowUp recalls the newest line onto the prompt.
    ("up", "echo bb"),
    ("ret", "bb\n"),
    ("up", "echo bb"),
    ("up", "echo aa"),
    ("ret", "aa\n"),
    ("l", "l"),
    ("o", "o"),
    ("g", "g"),
    ("o", "o"),
    ("u", "u"),
    ("t", "t"),
    ("ret", "Login as: "),
];

#[test]
fn shell_command_center_typing_e2e() {
    let mut keys = with_login(COMMAND_CENTER_KEYS);
    // History is flushed on logout; next login loads shell.history.
    keys.extend(LOGIN_ADMIN_TESTPASS_KEYS.iter().copied());
    keys.extend([
        ("c", "c"),
        ("a", "a"),
        ("t", "t"),
        ("spc", " "),
        ("s", "s"),
        ("h", "h"),
        ("e", "e"),
        ("l", "l"),
        ("l", "l"),
        ("dot", "."),
        ("h", "h"),
        ("i", "i"),
        ("s", "s"),
        ("t", "t"),
        ("o", "o"),
        ("r", "r"),
        ("y", "y"),
        ("ret", "echo aa\n"),
    ]);
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "",
        Duration::from_millis(30),
        Duration::from_secs(150),
    );
    assert_passwords_masked(&serial);
    assert!(
        serial.contains("command center"),
        "login dashboard missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("Uptime"),
        "login dashboard missing uptime; serial:\n{serial}"
    );
    assert!(
        serial.contains("Galfs"),
        "login dashboard missing galfs; serial:\n{serial}"
    );
    assert!(
        !console_shows_init(&serial),
        "init must stay off the console beside login; serial:\n{serial}"
    );
    // History file persisted across logout (plus passwd from with_login).
    assert!(
        serial.contains("echo aa\n") && serial.contains("echo bb\n"),
        "shell.history / recall missed echo lines; serial:\n{serial}"
    );
}

/// An empty passphrase does not open the login screen.
///
/// Boot 1 is a fresh disk: Enter stays on the passphrase prompt, then
/// `galfs` seals it and `Login as:` appears. Boot 2 is that sealed
/// disk: Enter stays on `Volume passphrase:`, then the same passphrase
/// reaches login.
#[test]
fn volume_locked_blocks_login_typing_e2e() {
    let disk = common::fresh_galfs_image("volume-gate");
    let mut keys: Vec<(&str, &str)> = vec![
        ("ret", "A disk is required."),
        ("1", "1"),
        ("ret", "New passphrase: "),
        ("ret", "A passphrase is required."),
    ];
    keys.extend(CREATE_VOLUME_KEYS.iter().copied().skip(2));
    let serial = common::boot_and_type_galfs(
        &image("galexy-os"),
        &disk,
        &keys,
        "Disk: ",
        "Login as: ",
        Duration::from_millis(30),
        Duration::from_secs(180),
    );
    assert!(
        !serial.contains("[PANIC]"),
        "boot 1 panicked; serial:\n{serial}"
    );
    assert!(
        !serial.contains("Volume stays locked"),
        "empty passphrase still skipped to a RAM login; serial:\n{serial}"
    );
    let required = serial
        .find("A passphrase is required.")
        .expect("empty passphrase was accepted");
    let login = serial.find("Login as:").expect("login never appeared");
    assert!(
        login > required,
        "login appeared before a passphrase was required; serial:\n{serial}"
    );
    assert!(
        serial.contains("[galfs] formatted sealed disk"),
        "fresh disk was not sealed; serial:\n{serial}"
    );

    let mut again: Vec<(&str, &str)> = vec![("ret", "A passphrase is required.")];
    again.extend(UNLOCK_GALFS_KEYS.iter().copied());
    let serial = common::boot_and_type_galfs(
        &image("galexy-os"),
        &disk,
        &again,
        "Volume passphrase: ",
        "Login as: ",
        Duration::from_millis(30),
        Duration::from_secs(180),
    );
    assert!(
        !serial.contains("[PANIC]"),
        "boot 2 panicked; serial:\n{serial}"
    );
    assert!(
        !serial.contains("Volume stays locked"),
        "empty passphrase still skipped a sealed disk; serial:\n{serial}"
    );
    let required = serial
        .find("A passphrase is required.")
        .expect("empty passphrase was accepted on the sealed disk");
    let login = serial
        .rfind("Login as:")
        .expect("login never appeared after unlock");
    assert!(
        login > required,
        "login appeared while the sealed volume was locked; serial:\n{serial}"
    );
}

/// Fresh disk: volume passphrase `galfs`, then account `owner` / `testpass`.
/// The name is clear. The password is masked.
const CREATE_VOLUME_KEYS: &[(&str, &str)] = &[
    ("1", "1"),
    ("ret", "New passphrase: "),
    ("g", "*"),
    ("a", "*"),
    ("l", "*"),
    ("f", "*"),
    ("s", "*"),
    ("ret", "Confirm: "),
    ("g", "*"),
    ("a", "*"),
    ("l", "*"),
    ("f", "*"),
    ("s", "*"),
    ("ret", "Account name: "),
    ("o", "o"),
    ("w", "w"),
    ("n", "n"),
    ("e", "e"),
    ("r", "r"),
    ("ret", "Password: "),
    ("t", "*"),
    ("e", "*"),
    ("s", "*"),
    ("t", "*"),
    ("p", "*"),
    ("a", "*"),
    ("s", "*"),
    ("s", "*"),
    ("ret", "Confirm: "),
    ("t", "*"),
    ("e", "*"),
    ("s", "*"),
    ("t", "*"),
    ("p", "*"),
    ("a", "*"),
    ("s", "*"),
    ("s", "*"),
    ("ret", "Resolver address, or skip: "),
    ("s", "s"),
    ("k", "k"),
    ("i", "i"),
    ("p", "p"),
    ("ret", "Login as: "),
];

/// Later boot of a volume sealed with `vault`.
const UNLOCK_VAULT_KEYS: &[(&str, &str)] = &[
    ("v", "*"),
    ("a", "*"),
    ("u", "*"),
    ("l", "*"),
    ("t", "*"),
    ("ret", "Login as: "),
];

/// After the account password is changed, replace the volume passphrase.
const VOLPASS_KEYS: &[(&str, &str)] = &[
    ("v", "v"),
    ("o", "o"),
    ("l", "l"),
    ("p", "p"),
    ("a", "a"),
    ("s", "s"),
    ("s", "s"),
    ("ret", "Current volume passphrase: "),
    ("g", "*"),
    ("a", "*"),
    ("l", "*"),
    ("f", "*"),
    ("s", "*"),
    ("ret", "New volume passphrase: "),
    ("v", "*"),
    ("a", "*"),
    ("u", "*"),
    ("l", "*"),
    ("t", "*"),
    ("ret", "Confirm: "),
    ("v", "*"),
    ("a", "*"),
    ("u", "*"),
    ("l", "*"),
    ("t", "*"),
    ("ret", "owner@galexy> "),
];

/// `cargo run` boots `galexy-os-desk` with both compilers. Typing the
/// names must enter the REPL and rustc, not the small-image miss.
#[test]
fn cargo_run_compilers_typing_e2e() {
    if env!("GALEXY_HAVE_PYTHON") != "1"
        || env!("GALEXY_HAVE_RUSTC") != "1"
        || env!("GALEXY_HAVE_DESK") != "1"
    {
        eprintln!("cargo_run_compilers_typing_e2e: skipped (desk image lacks python or rustc)");
        return;
    }
    let serial = boot_typed(
        "galexy-os-desk",
        &[
            ("python", ">>>"),
            ("exit()", "owner@galexy>"),
            ("rustc", "error:"),
        ],
        "error:",
        Duration::from_secs(900),
    );
    assert!(
        serial.contains(">>>"),
        "python did not reach the REPL; serial:\n{serial}"
    );
    assert!(
        !serial.contains("not in this image"),
        "cargo run image is missing a compiler; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[PANIC]") && !serial.contains("double fault"),
        "kernel panicked; serial:\n{serial}"
    );
}

/// After the first unlock, `ls` on the desk image is the command set,
/// `Desktop/`, `lib/`, and one target file.
#[test]
fn release_root_typing_e2e() {
    if env!("GALEXY_HAVE_DESK") != "1" {
        eprintln!("release_root_typing_e2e: skipped (no desk image)");
        return;
    }
    let disk = common::fresh_galfs_image("release-root");
    let mut owned: Vec<(String, String)> = Vec::new();
    for pairs in [CREATE_VOLUME_KEYS, LOGIN_ADMIN_TESTPASS_KEYS] {
        for (code, echo) in pairs {
            owned.push(((*code).to_string(), (*echo).to_string()));
        }
    }
    owned.extend(type_line("ls", "x86_64-unknown-galexy.json"));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial = common::boot_and_type_galfs(
        &image("galexy-os-desk"),
        &disk,
        &keys,
        "Disk: ",
        "",
        Duration::from_millis(30),
        Duration::from_secs(180),
    );
    let _ = std::fs::remove_file(&disk);
    assert!(
        !serial.contains("[PANIC]"),
        "desk image panicked; serial:\n{serial}"
    );
    let names = [
        "Desktop/",
        "lib/",
        "cat",
        "cp",
        "echo",
        "edit",
        "grep",
        "gxld",
        "head",
        "init",
        "ls",
        "mkdir",
        "mv",
        "python",
        "rm",
        "rustc",
        "shell",
        "stat",
        "tail",
        "touch",
        "truncate",
        "uptime",
        "wc",
        "x86_64-unknown-galexy.json",
    ];
    let mut prev = 0usize;
    for name in names {
        let needle = format!("\n{name}\n");
        let at = serial.find(&needle).unwrap_or_else(|| {
            panic!("ls missed {name}; serial:\n{serial}");
        });
        assert!(
            at >= prev,
            "{name} is out of order in ls; serial:\n{serial}"
        );
        prev = at;
    }
    assert_eq!(
        serial.matches("x86_64-unknown-galexy.json").count(),
        1,
        "the target file was listed twice; serial:\n{serial}"
    );
    for gone in [
        "testing/",
        "banner.txt",
        "a.o",
        "b.o",
        "gxldos",
        "bell",
        "chime",
        "probe",
        "spare",
        "stamp",
    ] {
        let needle = format!("\n{gone}\n");
        assert!(
            !serial.contains(&needle),
            "ls still listed {gone}; serial:\n{serial}"
        );
    }
}

/// The small login image has no compiler. The shell names the host
/// script instead of calling the command missing.
#[test]
fn compiler_missing_typing_e2e() {
    let disk = common::fresh_galfs_image("nocompiler");
    let mut owned: Vec<(String, String)> = Vec::new();
    for pairs in [CREATE_VOLUME_KEYS, LOGIN_ADMIN_TESTPASS_KEYS] {
        for (code, echo) in pairs {
            owned.push(((*code).to_string(), (*echo).to_string()));
        }
    }
    owned.extend(type_line("python", "python: not in this image"));
    owned.extend(type_line("rustc", "rustc: not in this image"));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial = common::boot_and_type_galfs(
        &image("galexy-os"),
        &disk,
        &keys,
        "Disk: ",
        "",
        Duration::from_millis(30),
        Duration::from_secs(180),
    );
    let _ = std::fs::remove_file(&disk);
    assert_passwords_masked(&serial);
    assert!(
        !serial.contains("[PANIC]"),
        "small image panicked; serial:\n{serial}"
    );
    assert!(
        serial.contains("python: not in this image\nscripts/build-galexy-python.sh"),
        "python miss did not name the build; serial:\n{serial}"
    );
    assert!(
        serial.contains("rustc: not in this image\nscripts/build-galexy-rustc.sh"),
        "rustc miss did not name the build; serial:\n{serial}"
    );
    assert!(
        !serial.contains("python: command not found")
            && !serial.contains("rustc: command not found"),
        "compiler miss still said command not found; serial:\n{serial}"
    );
}

/// `sync` (explicit commit, silent) then `whoami` after a `passwd`: proves
/// the shell is live and accepting commands after the password change.
const SYNC_WHOAMI_KEYS: &[(&str, &str)] = &[
    ("s", "s"),
    ("y", "y"),
    ("n", "n"),
    ("c", "c"),
    ("ret", "owner@galexy> "),
    ("w", "w"),
    ("h", "h"),
    ("o", "o"),
    ("a", "a"),
    ("m", "m"),
    ("i", "i"),
    ("ret", "owner\n"),
];

#[test]
fn passwd_on_sealed_disk_typing_e2e() {
    // galexy.os#86: on the production image with the data disk attached
    // (the `cargo run` shape), `passwd` froze the guest after the audit
    // line. Boot 1 chooses a volume passphrase and the admin password,
    // logs in with that password, changes it again, changes the volume
    // passphrase, and must see the commit. Boot 2 reopens the same disk
    // with the new volume passphrase and that account password.
    let disk = common::fresh_galfs_image("passwd");
    let mut keys: Vec<(&str, &str)> = CREATE_VOLUME_KEYS.to_vec();
    keys.extend(LOGIN_ADMIN_TESTPASS_KEYS.iter().copied());
    keys.extend(CLEAR_DEFAULT_PASSWD.iter().copied());
    keys.extend(SYNC_WHOAMI_KEYS.iter().copied());
    keys.extend(VOLPASS_KEYS.iter().copied());
    let serial = common::boot_and_type_galfs(
        &image("galexy-os"),
        &disk,
        &keys,
        "Disk: ",
        "",
        Duration::from_millis(30),
        Duration::from_secs(180),
    );
    assert_passwords_masked(&serial);
    assert!(
        !serial.contains("[PANIC]"),
        "boot 1 panicked; serial:\n{serial}"
    );
    assert!(
        serial.contains("[galfs] formatted sealed disk"),
        "unlock did not format the fresh disk; serial:\n{serial}"
    );
    assert!(
        serial.contains("This disk has no passphrase yet."),
        "fresh disk did not guide the passphrase choice; serial:\n{serial}"
    );
    assert!(
        serial.contains("Log in as the account you just created"),
        "fresh volume did not guide the first login; serial:\n{serial}"
    );
    assert!(
        serial.contains("Account name:"),
        "fresh volume did not ask for the account name; serial:\n{serial}"
    );
    assert!(
        serial.contains("[galfs] volume passphrase changed"),
        "volpass did not re-wrap the volume; serial:\n{serial}"
    );
    let audit = serial
        .find("[auth] passwd user=owner")
        .unwrap_or_else(|| panic!("passwd audit line missing; serial:\n{serial}"));
    let after = &serial[audit..];
    assert!(
        after.contains("owner@galexy> "),
        "no prompt after passwd (galexy.os#86 shape); serial:\n{serial}"
    );
    assert!(
        after.contains("[galfs] committing slot"),
        "the new hash never committed to disk; serial:\n{serial}"
    );
    assert!(
        !after.contains("sync skipped"),
        "unlocked volume must not skip its sync; serial:\n{serial}"
    );
    assert!(
        !serial.contains("passwd: change the default password"),
        "a chosen admin password must not raise the default-password gate; serial:\n{serial}"
    );

    // Boot 2: same disk, new volume passphrase, new account password.
    let mut keys: Vec<(&str, &str)> = UNLOCK_VAULT_KEYS.to_vec();
    keys.extend(LOGIN_ADMIN_TESTPASS_KEYS.iter().copied());
    keys.extend([
        ("w", "w"),
        ("h", "h"),
        ("o", "o"),
        ("a", "a"),
        ("m", "m"),
        ("i", "i"),
        ("ret", "owner\n"),
    ]);
    let serial2 = common::boot_and_type_galfs(
        &image("galexy-os"),
        &disk,
        &keys,
        "Volume passphrase: ",
        "",
        Duration::from_millis(30),
        Duration::from_secs(180),
    );
    let _ = std::fs::remove_file(&disk);
    assert_passwords_masked(&serial2);
    assert!(
        !serial2.contains("[PANIC]"),
        "boot 2 panicked; serial:\n{serial2}"
    );
    assert!(
        serial2.contains("[galfs] unlocked slot"),
        "boot 2 did not reopen the sealed volume; serial:\n{serial2}"
    );
    assert!(
        !serial2.contains("passwd: change the default password"),
        "the new password must clear the must-change gate across reboot; serial:\n{serial2}"
    );
    assert!(
        serial2.contains("[auth] session login user=owner"),
        "boot 2 login with the new password failed; serial:\n{serial2}"
    );
}

/// Milestone 127: the production image stores the name the seat typed.
/// That actor is the administrator. A later `useradd` does not get `sec`.
#[test]
fn first_user_is_the_administrator() {
    let disk = common::fresh_galfs_image("first-user");
    let mut owned: Vec<(String, String)> = Vec::new();
    for (code, echo) in [
        ("1", "1"),
        ("ret", "New passphrase: "),
        ("g", "*"),
        ("a", "*"),
        ("l", "*"),
        ("f", "*"),
        ("s", "*"),
        ("ret", "Confirm: "),
        ("g", "*"),
        ("a", "*"),
        ("l", "*"),
        ("f", "*"),
        ("s", "*"),
        ("ret", "Account name: "),
        ("ret", "Account name: "),
    ] {
        owned.push((code.to_string(), echo.to_string()));
    }
    owned.extend(type_line("admin", "Account name: "));
    owned.extend(type_line("ada", "Password: "));
    owned.extend(masked_word("seatpass"));
    owned.push(("ret".to_string(), "Confirm: ".to_string()));
    owned.extend(masked_word("nope"));
    owned.push(("ret".to_string(), "Account name: ".to_string()));
    owned.extend(type_line("ada", "Password: "));
    owned.extend(masked_word("seatpass"));
    owned.push(("ret".to_string(), "Confirm: ".to_string()));
    owned.extend(masked_word("seatpass"));
    owned.push(("ret".to_string(), "Resolver address, or skip: ".to_string()));
    owned.extend(type_line("skip", "Login as: "));
    owned.extend(type_line("ada", "Password: "));
    owned.extend(masked_word("seatpass"));
    owned.push(("ret".to_string(), "ada@galexy> ".to_string()));
    owned.extend(type_line("whoami", "ada\n"));
    owned.extend(type_line("users", "ada@galexy> "));
    owned.extend(type_line("useradd eve", "Password: "));
    owned.extend(masked_word("evepass"));
    owned.push(("ret".to_string(), "ada@galexy> ".to_string()));
    owned.extend(type_line("logout", "Login as: "));
    owned.extend(type_line("eve", "Password: "));
    owned.extend(masked_word("evepass"));
    owned.push(("ret".to_string(), "eve@galexy> ".to_string()));
    owned.extend(type_line(
        "sec net dial 10.0.2.2:22 ssh-open",
        "access denied",
    ));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial = common::boot_and_type_galfs(
        &image("galexy-os"),
        &disk,
        &keys,
        "Disk: ",
        "access denied",
        Duration::from_millis(30),
        Duration::from_secs(240),
    );
    let _ = std::fs::remove_file(&disk);
    assert_passwords_masked(&serial);
    assert!(
        !serial.contains("[PANIC]"),
        "production format panicked; serial:\n{serial}"
    );
    assert!(
        serial.contains("[galfs] formatted sealed disk"),
        "the fresh disk was not sealed; serial:\n{serial}"
    );
    assert!(
        serial.contains("A name is required."),
        "an empty name was accepted; serial:\n{serial}"
    );
    assert!(
        serial.contains("The name admin is not an account."),
        "the name admin was accepted; serial:\n{serial}"
    );
    assert!(
        serial.contains("passwords do not match"),
        "a mismatched password was stored; serial:\n{serial}"
    );
    assert!(
        serial.contains("[auth] session login user=ada"),
        "the seat's account did not log in; serial:\n{serial}"
    );
    let clean = common::strip_host_chrome(&serial);
    let listed = clean
        .find("users\nada\n")
        .unwrap_or_else(|| panic!("users did not list only ada; serial:\n{serial}"));
    let added = clean
        .find("useradd eve")
        .unwrap_or_else(|| panic!("useradd was not typed; serial:\n{serial}"));
    assert!(
        listed < added
            && !clean[listed..added].contains("eve")
            && !clean[listed..added].contains("owner"),
        "the fresh disk had another actor; serial:\n{serial}"
    );
    assert!(
        serial.contains("[auth] useradd user=eve"),
        "the first user could not create an account; serial:\n{serial}"
    );
    assert!(
        serial.contains("[auth] session login user=eve"),
        "the second user did not log in; serial:\n{serial}"
    );
    let eve = serial
        .rfind("[auth] session login user=eve")
        .expect("eve login");
    assert!(
        serial[eve..].contains("access denied"),
        "sec did not refuse the second user; serial:\n{serial}"
    );
    for secret in ["seatpass", "evepass", "nope"] {
        assert!(
            !serial.contains(secret),
            "serial carried {secret}; serial:\n{serial}"
        );
    }
}

/// A blank production disk walks the setup, including skip, and sends
/// nothing. The next boot asks only for the passphrase.
#[test]
fn first_boot_skip_sends_nothing() {
    let disk = common::fresh_galfs_image("first-boot");
    let mut owned: Vec<(String, String)> = Vec::new();
    for (code, echo) in [
        ("1", "1"),
        ("ret", "New passphrase: "),
        ("g", "*"),
        ("a", "*"),
        ("l", "*"),
        ("f", "*"),
        ("s", "*"),
        ("ret", "Confirm: "),
        ("g", "*"),
        ("a", "*"),
        ("l", "*"),
        ("f", "*"),
        ("s", "*"),
        ("ret", "Account name: "),
    ] {
        owned.push((code.to_string(), echo.to_string()));
    }
    owned.extend(type_line("ada", "Password: "));
    owned.extend(masked_word("seatpass"));
    owned.push(("ret".to_string(), "Confirm: ".to_string()));
    owned.extend(masked_word("seatpass"));
    owned.push(("ret".to_string(), "Resolver address, or skip: ".to_string()));
    owned.extend(type_line("skip", "Login as: "));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial = common::boot_and_type_galfs(
        &image("galexy-os"),
        &disk,
        &keys,
        "Disk: ",
        "Login as: ",
        Duration::from_millis(30),
        Duration::from_secs(180),
    );
    assert!(
        !serial.contains("[PANIC]"),
        "boot 1 panicked; serial:\n{serial}"
    );
    for line in [
        "This disk is not the system volume.",
        "Choose a disk. Formatting it installs the system.",
        "This disk has no passphrase yet.",
        "Account name:",
        "Resolver address, or skip:",
        "Lookups stay refused until net dns.",
        "New volume. Log in as the account you just created.",
    ] {
        assert!(serial.contains(line), "missing `{line}`; serial:\n{serial}");
    }
    assert!(
        serial.contains("[galfs] formatted sealed disk"),
        "the disk was not sealed; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[net] addr") && !serial.contains("[net] udp"),
        "skip sent, or dhcp ran; serial:\n{serial}"
    );
    assert!(
        !serial.contains("seatpass"),
        "serial carried the password; serial:\n{serial}"
    );
    assert_passwords_masked(&serial);

    let mut again: Vec<(&str, &str)> = vec![("ret", "A passphrase is required.")];
    again.extend(UNLOCK_GALFS_KEYS.iter().copied());
    let serial = common::boot_and_type_galfs(
        &image("galexy-os"),
        &disk,
        &again,
        "Volume passphrase: ",
        "Login as: ",
        Duration::from_millis(30),
        Duration::from_secs(180),
    );
    assert!(
        !serial.contains("[PANIC]"),
        "boot 2 panicked; serial:\n{serial}"
    );
    assert!(
        !serial.contains("Disk:")
            && !serial.contains("Account name:")
            && !serial.contains("Resolver address"),
        "a sealed disk asked the setup questions; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[net] addr") && !serial.contains("[net] udp"),
        "boot 2 sent; serial:\n{serial}"
    );
}

/// After first boot, the next boot offers the volume passphrase and
/// login. Disk, passphrase-setup, and first-user answers typed there
/// do not create an account. A non-admin still cannot `useradd`.
#[test]
fn first_boot_is_one_time() {
    let disk = common::fresh_galfs_image("one-time");
    let mut owned: Vec<(String, String)> = Vec::new();
    for (code, echo) in [
        ("1", "1"),
        ("ret", "New passphrase: "),
        ("g", "*"),
        ("a", "*"),
        ("l", "*"),
        ("f", "*"),
        ("s", "*"),
        ("ret", "Confirm: "),
        ("g", "*"),
        ("a", "*"),
        ("l", "*"),
        ("f", "*"),
        ("s", "*"),
        ("ret", "Account name: "),
    ] {
        owned.push((code.to_string(), echo.to_string()));
    }
    owned.extend(type_line("ada", "Password: "));
    owned.extend(masked_word("seatpass"));
    owned.push(("ret".to_string(), "Confirm: ".to_string()));
    owned.extend(masked_word("seatpass"));
    owned.push(("ret".to_string(), "Resolver address, or skip: ".to_string()));
    owned.extend(type_line("skip", "Login as: "));
    owned.extend(type_line("ada", "Password: "));
    owned.extend(masked_word("seatpass"));
    owned.push(("ret".to_string(), "ada@galexy> ".to_string()));
    owned.extend(type_line("useradd eve", "Password: "));
    owned.extend(masked_word("evepass"));
    owned.push(("ret".to_string(), "ada@galexy> ".to_string()));
    owned.extend(type_line("sync", "ada@galexy> "));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial = common::boot_and_type_galfs(
        &image("galexy-os"),
        &disk,
        &keys,
        "Disk: ",
        "[auth] useradd user=eve",
        Duration::from_millis(30),
        Duration::from_secs(300),
    );
    assert!(
        !serial.contains("[PANIC]"),
        "boot 1 panicked; serial:\n{serial}"
    );
    assert!(
        serial.contains("[galfs] formatted sealed disk"),
        "the disk was not sealed; serial:\n{serial}"
    );
    let added = serial
        .find("[auth] useradd user=eve")
        .unwrap_or_else(|| panic!("eve was not created; serial:\n{serial}"));
    assert!(
        serial[added..].contains("[galfs] committing slot"),
        "eve was not committed; serial:\n{serial}"
    );
    assert_passwords_masked(&serial);

    let mut again: Vec<(String, String)> = Vec::new();
    // A disk index is not a passphrase, and it does not format.
    again.push(("1".to_string(), "*".to_string()));
    again.push(("ret".to_string(), "Volume unlock failed".to_string()));
    // A new passphrase, typed twice as a setup would confirm it.
    again.extend(masked_word("zzpass"));
    again.push(("ret".to_string(), "Volume unlock failed".to_string()));
    again.extend(masked_word("zzpass"));
    again.push(("ret".to_string(), "Volume unlock failed".to_string()));
    again.extend(masked_word("galfs"));
    again.push(("ret".to_string(), "Login as: ".to_string()));
    // A first-user name at login does not create that account.
    again.extend(type_line("zoe", "Password: "));
    again.extend(masked_word("newpass"));
    again.push(("ret".to_string(), "Login incorrect".to_string()));
    again.extend(type_line("ada", "Password: "));
    again.extend(masked_word("seatpass"));
    again.push(("ret".to_string(), "ada@galexy> ".to_string()));
    again.extend(type_line("users", "ada@galexy> "));
    // Logout returns to login. The volume stays open until the next
    // boot, and the prompt is login, not the disk or the account.
    again.extend(type_line("logout", "Login as: "));
    again.extend(type_line("zoe", "Password: "));
    again.extend(masked_word("newpass"));
    again.push(("ret".to_string(), "Login incorrect".to_string()));
    again.extend(type_line("eve", "Password: "));
    again.extend(masked_word("evepass"));
    again.push(("ret".to_string(), "eve@galexy> ".to_string()));
    again.extend(type_line("useradd mallory", "Password: "));
    again.extend(masked_word("mallpass"));
    again.push(("ret".to_string(), "useradd: access denied".to_string()));
    again.extend(type_line("users", "eve@galexy> "));
    let keys: Vec<(&str, &str)> = again
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial = common::boot_and_type_galfs(
        &image("galexy-os"),
        &disk,
        &keys,
        "Volume passphrase: ",
        "useradd: access denied",
        Duration::from_millis(30),
        Duration::from_secs(300),
    );
    let _ = std::fs::remove_file(&disk);
    assert!(
        !serial.contains("[PANIC]"),
        "boot 2 panicked; serial:\n{serial}"
    );
    for line in [
        "Disk:",
        "Account name:",
        "New passphrase:",
        "Resolver address",
        "This disk is not the system volume.",
        "This disk has no passphrase yet.",
        "Choose a disk.",
    ] {
        assert!(
            !serial.contains(line),
            "a sealed disk asked `{line}`; serial:\n{serial}"
        );
    }
    assert!(
        serial.contains("Volume passphrase:") && serial.contains("Login as:"),
        "boot 2 did not offer the passphrase and login; serial:\n{serial}"
    );
    assert!(
        serial.matches("Volume unlock failed").count() >= 3,
        "setup answers were accepted as the volume passphrase; serial:\n{serial}"
    );
    assert!(
        serial.contains("Login incorrect"),
        "a new name at login was accepted; serial:\n{serial}"
    );
    assert!(
        serial.contains("[auth] session login user=ada")
            && serial.contains("[auth] session login user=eve"),
        "the existing accounts did not log in; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[auth] session login user=zoe")
            && !serial.contains("[auth] useradd user=zoe")
            && !serial.contains("[auth] useradd user=mallory"),
        "setup answers created an account; serial:\n{serial}"
    );
    assert!(
        serial.contains("useradd: access denied"),
        "a non-admin added a user; serial:\n{serial}"
    );
    let clean = common::strip_host_chrome(&serial);
    assert!(
        clean.matches("users\nada\neve\n").count() >= 2,
        "users did not list ada and eve; serial:\n{serial}"
    );
    assert!(
        !clean.contains("\nzoe\n") && !clean.contains("\nmallory\n"),
        "a typed setup name became an account; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[net] addr") && !serial.contains("[net] udp"),
        "boot 2 sent; serial:\n{serial}"
    );
    assert_passwords_masked(&serial);
    for secret in ["seatpass", "evepass", "newpass", "mallpass", "zzpass"] {
        assert!(
            !serial.contains(secret),
            "serial carried {secret}; serial:\n{serial}"
        );
    }
}

/// The reviewer tour: a fresh disk, two seats, and a card that makes
/// owner's Desktop visible to eve. The foreign path is `/owner@Desktop`.
#[test]
fn reviewer_demo_typing_e2e() {
    let disk = common::fresh_galfs_image("demo");
    let mut owned: Vec<(String, String)> = Vec::new();
    for pairs in [CREATE_VOLUME_KEYS, LOGIN_ADMIN_TESTPASS_KEYS, VOLPASS_KEYS] {
        for (code, echo) in pairs {
            owned.push(((*code).to_string(), (*echo).to_string()));
        }
    }
    owned.extend(type_line("cd Desktop", "owner@galexy:/Desktop> "));
    owned.extend(type_line("echo hi > note", "owner@galexy:/Desktop> "));
    owned.extend(type_line("cd /", "owner@galexy> "));
    owned.extend(type_line("useradd eve", "Password: "));
    owned.extend([
        ("e".to_string(), "*".to_string()),
        ("v".to_string(), "*".to_string()),
        ("e".to_string(), "*".to_string()),
        ("ret".to_string(), "owner@galexy> ".to_string()),
        ("f2".to_string(), "[tty] 2".to_string()),
        // tty2 asked for a passphrase at boot, before tty1 chose one.
        // Enter continues; the volume is already open.
        ("ret".to_string(), "Login as: ".to_string()),
    ]);
    owned.extend(type_line("eve", "Password: "));
    owned.extend([
        ("e".to_string(), "*".to_string()),
        ("v".to_string(), "*".to_string()),
        ("e".to_string(), "*".to_string()),
        ("ret".to_string(), "eve@galexy> ".to_string()),
    ]);
    owned.extend(type_line("cd /owner@Desktop", "cd: no such directory"));
    owned.push(("f1".to_string(), "[tty] 1".to_string()));
    owned.extend(type_line("grant lr /Desktop shell2", "owner@galexy> "));
    owned.push(("f2".to_string(), "[tty] 2".to_string()));
    owned.extend(type_line(
        "cd /owner@Desktop",
        "eve@galexy:/owner@Desktop> ",
    ));
    owned.extend(type_line("ls", "note\n"));
    owned.extend(type_line("cat note", "hi\n"));
    owned.push(("f1".to_string(), "[tty] 1".to_string()));
    owned.extend(type_line("revoke lr /Desktop shell2", "owner@galexy> "));
    owned.push(("f2".to_string(), "[tty] 2".to_string()));
    owned.extend(type_line("cd ..", "eve@galexy> "));
    owned.extend(type_line("cd /owner@Desktop", "cd: no such directory"));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial = common::boot_and_type_galfs(
        &image("galexy-os"),
        &disk,
        &keys,
        "Disk: ",
        "",
        Duration::from_millis(30),
        Duration::from_secs(240),
    );
    let _ = std::fs::remove_file(&disk);
    assert_passwords_masked(&serial);
    assert!(
        !serial.contains("[PANIC]"),
        "demo panicked; serial:\n{serial}"
    );
    assert!(
        !serial.contains("grant: not found") && !serial.contains("grant: failed"),
        "grant did not reach the parked seat; serial:\n{serial}"
    );
    assert!(
        serial.contains("[auth] grant actor=owner path=Desktop rights=0x5 target=shell2"),
        "grant audit line missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("[auth] revoke actor=owner path=Desktop rights=0x5 target=shell2"),
        "revoke audit line missing; serial:\n{serial}"
    );
    let revoked = serial
        .rfind("[auth] revoke actor=owner path=Desktop")
        .expect("revoke line");
    assert!(
        serial[revoked..].contains("cd: no such directory"),
        "the card was still visible after revoke; serial:\n{serial}"
    );
}

/// Init's own log lines are kernel serial (`Ns: [init] …`), not the seat
/// console. A login screen that contains `[init]` without that prefix
/// means init wrote on the TTY it shares with F1. The prefix may sit
/// mid-line: the dashboard row and `[init] ready` can share one UART
/// line when their bytes meet without a newline.
fn console_shows_init(serial: &str) -> bool {
    serial.lines().any(|line| {
        let mut rest = line;
        while let Some(i) = rest.find("[init]") {
            if !kernel_stamp_before(&rest[..i]) {
                return true;
            }
            rest = &rest[i + "[init]".len()..];
        }
        false
    })
}

/// True when `head` ends in the kernel serial stamp `Ns: `.
fn kernel_stamp_before(head: &str) -> bool {
    let b = head.as_bytes();
    if b.len() < 4 || &b[b.len() - 3..] != b"s: " {
        return false;
    }
    let mut j = b.len() - 3;
    if j == 0 || !b[j - 1].is_ascii_digit() {
        return false;
    }
    while j > 0 && b[j - 1].is_ascii_digit() {
        j -= 1;
    }
    true
}

/// True end-to-end: TYPES `hello` into the running kernel through
/// QEMU's QMP `send-key` (real PS/2 IRQs into the keyboard driver) and
/// asserts the user program's console output on COM1 (screen+serial
/// mirror make the result observable headless).
#[test]
fn shell_run_hello_typing_e2e() {
    // Typing starts only after the kernel's main loop (the shell's key
    // consumer) is live — serial marker, not a sleep: init timing under
    // TCG varies. Each key syncs on the guest's echo, so host load can
    // never overflow the i8042 queue between keys.
    // After `crash` the seat is logged out again — login, then probe.
    let mut keys = with_login(SUPERVISOR_AFTER_LOGIN);
    // New shell is logged out; password was changed before crash.
    keys.extend(LOGIN_ADMIN_TESTPASS_KEYS.iter().copied());
    keys.extend([("x", "x"), ("y", "beat\n")]);
    let serial = boot_and_type(
        &image("galexy-os-crashseam"),
        &keys,
        "[boot] main loop ready",
        "beat\n",
        Duration::from_millis(30),
        Duration::from_secs(120),
    );
    assert!(
        serial.contains(HELLO_TEXT),
        "typed `hello` never produced user output; serial:\n{serial}"
    );
    assert!(
        serial.contains("exited (syscall)"),
        "user task exit marker missing after typed run; serial:\n{serial}"
    );
    let fault_at = serial
        .find("[pf] ring-3 task fault")
        .expect("typed `crash` never faulted the shell");
    let after_fault = &serial[fault_at..];
    let prompt_at = after_fault.find("owner@galexy> ").unwrap_or_else(|| {
        panic!("login after fault never produced admin prompt; serial:\n{serial}")
    });
    assert!(
        after_fault[prompt_at..].contains("beat\n"),
        "linger stopped printing after the shell restarted; serial:\n{serial}"
    );
}

/// True end-to-end under UEFI: the same `hello` typing flow, into the
/// OVMF-booted kernel — the APIC delivery path (LAPIC timer + I/O APIC
/// keyboard) drives the whole thing there. OVMF boot flakiness → 3 retries.
#[test]
fn shell_run_hello_typing_e2e_uefi() {
    let image = image("galexy-os");
    let keys = with_login(RUN_HELLO_KEYS);
    let mut last = String::new();
    for _ in 0..3 {
        last = boot_and_type_uefi(
            &image,
            &keys,
            "[boot] main loop ready",
            "exited (syscall)",
            Duration::from_millis(30),
            Duration::from_secs(90),
        );
        if last.contains(HELLO_TEXT) && last.contains("exited (syscall)") {
            break;
        }
    }
    assert!(
        last.contains(HELLO_TEXT),
        "typed `hello` under UEFI never produced user output; serial:\n{last}"
    );
    assert!(
        last.contains("exited (syscall)"),
        "user task exit marker missing after typed run (UEFI); serial:\n{last}"
    );
}

/// Milestone 68: `stdmin` is a `std` program (`HashMap<String, Vec<u32>>`,
/// `format!`) on `x86_64-unknown-galexy`. The line it writes is the proof
/// the unsupported PAL linked and the `galexy-rt` allocator served it.
#[test]
fn shell_stdmin_typing_e2e() {
    const LINE: &str = "stdmin: a=[1, 2]";
    const KEYS: &[(&str, &str)] = &[
        ("t", "t"),
        ("e", "e"),
        ("s", "s"),
        ("t", "t"),
        ("i", "i"),
        ("n", "n"),
        ("g", "g"),
        ("slash", "/"),
        ("s", "s"),
        ("t", "t"),
        ("d", "d"),
        ("m", "m"),
        ("i", "i"),
        ("n", "n"),
        ("ret", LINE),
    ];
    let keys = with_login(KEYS);
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "exited (syscall)",
        Duration::from_millis(30),
        Duration::from_secs(90),
    );
    assert!(
        serial.contains(LINE),
        "typed `stdmin` never produced the HashMap line; serial:\n{serial}"
    );
    assert!(
        serial.contains("exited (syscall)"),
        "stdmin exit marker missing; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[pf] ring-3 task fault"),
        "stdmin faulted; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[user task panicked]"),
        "stdmin panicked; serial:\n{serial}"
    );
}

/// A foreground `std` program reads one cooked line from `stdin`.
///
/// The argument is what makes the shell Cap-wait and hand over the
/// keyboard. A bare `testing/` name stays fire-and-forget, the way
/// `testing/linger` does. The PAL echoes each key; Enter returns the
/// line with its newline.
#[test]
fn shell_stdline_typing_e2e() {
    const KEYS: &[(&str, &str)] = &[
        ("t", "t"),
        ("e", "e"),
        ("s", "s"),
        ("t", "t"),
        ("i", "i"),
        ("n", "n"),
        ("g", "g"),
        ("slash", "/"),
        ("s", "s"),
        ("t", "t"),
        ("d", "d"),
        ("l", "l"),
        ("i", "i"),
        ("n", "n"),
        ("e", "e"),
        ("spc", " "),
        ("x", "x"),
        ("ret", "line? "),
        ("h", "h"),
        ("i", "i"),
        ("ret", "got hi"),
    ];
    let keys = with_login(KEYS);
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "exited (syscall)",
        Duration::from_millis(30),
        Duration::from_secs(90),
    );
    assert!(
        serial.contains("got hi"),
        "typed line never came back from stdin; serial:\n{serial}"
    );
    assert!(
        serial.contains("exited (syscall)"),
        "stdline exit marker missing; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[pf] ring-3 task fault"),
        "stdline faulted; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[user task panicked]"),
        "stdline panicked; serial:\n{serial}"
    );
    assert!(
        !serial.contains("eof"),
        "stdin was closed before Enter; serial:\n{serial}"
    );
}

/// F2 runs a command on the second shell; F1 returns to the first.
#[test]
fn shell_tty_switch_e2e() {
    // F1 clears the default password first so F2's login uses testpass.
    let mut keys = with_login(&[]);
    keys.extend(TTY_AFTER_F2.iter().copied());
    keys.extend(LOGIN_ADMIN_TESTPASS_KEYS.iter().copied());
    keys.extend(TTY_AFTER_LOGIN.iter().copied());
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "hi",
        Duration::from_millis(30),
        Duration::from_secs(120),
    );
    let tty2 = serial.find("[tty] 2").expect("F2 never switched consoles");
    let hi = serial[tty2..]
        .find("hi")
        .expect("echo on tty 2 never printed");
    let tty1 = serial[tty2 + hi..]
        .find("[tty] 1")
        .expect("F1 never switched back");
    assert!(
        serial[tty2 + hi + tty1..].contains('z'),
        "the first shell did not echo after F1; serial:\n{serial}"
    );
    assert_passwords_masked(&serial);
}

#[test]
fn smp_test_passes() {
    let (code, serial) = boot(&image("test-smp"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-smp should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-smp] passed"),
        "test-smp success marker missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-smp] online=2"),
        "the SMP substrate must count 2 PCs; serial:\n{serial}"
    );
    assert!(
        serial.contains("owners: t1=0 t2=1 t3=0 t4=1"),
        "pin-at-spawn distribution marker missing; serial:\n{serial}"
    );
}

/// Milestone 104: one kernel at `-smp 4` and `-smp 8`. The suite stays
/// at 2. A ninth CPU is not booted; `enabled_ids` panics on a ninth
/// type-0 record and the destination of an IPI is still a `u8`.
#[test]
fn cpus_four_and_eight() {
    for smp in [4u8, 8] {
        let (code, serial) = common::boot_smp(&image("test-cpus"), smp);
        assert_eq!(
            code,
            Some(QEMU_EXIT_SUCCESS),
            "test-cpus -smp {smp} should exit Success; serial:\n{serial}"
        );
        assert!(
            serial.contains("[test-cpus] passed"),
            "-smp {smp} marker missing; serial:\n{serial}"
        );
        assert!(
            serial.contains(&format!("[test-cpus] online={smp}")),
            "-smp {smp} online count; serial:\n{serial}"
        );
        let last = smp - 1;
        assert!(
            serial.contains(&format!("ap rank {last}")) && serial.contains("online"),
            "AP rank {last} did not print online; serial:\n{serial}"
        );
        assert!(
            serial.contains("ap rank 1") && serial.contains("online"),
            "AP rank 1 did not print online; serial:\n{serial}"
        );
    }
}

#[test]
fn ipi_test_passes() {
    // The shootdown IPI machinery (M19): broadcast + lock-free ack, end to
    // end across the two CPUs the harness always provides.
    let (code, serial) = boot(&image("test-ipi"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-ipi should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-ipi] passed"),
        "test-ipi success marker missing; serial:\n{serial}"
    );
}

#[test]
fn lockgrow_test_passes() {
    // galexy.os#86: heap growth under a held lock must not deadlock
    // against a CPU spinning IF=0 on that lock. The AP's lock spin acks
    // the BSP's shootdown without the IPI.
    let (code, serial) = boot(&image("test-lockgrow"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-lockgrow should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-lockgrow] passed"),
        "test-lockgrow success marker missing; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[shootdown] cpu 0 waiting on cpu 1"),
        "the AP must ack from its lock spin, not stall the BSP; serial:\n{serial}"
    );
}

#[test]
fn smpuser_test_passes() {
    // The ring-3 blobs print via the console mirror (screen + serial), so
    // the fact the AP-side task's WRITE syscall ran is visible headless.
    let (code, serial) = boot(&image("test-smpuser"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-smpuser should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-smpuser] passed"),
        "test-smpuser success marker missing; serial:\n{serial}"
    );
    // Ring-3 completion proof, matching the milestone pattern (the blob
    // prints to the SCREEN; the observe-headless path is the scratch page
    // — see test-user's design note): both DONE marks must appear.
    assert!(
        serial.contains("[test-smpuser] task 0 marked done")
            && serial.contains("[test-smpuser] task 1 marked done"),
        "both ring-3 tasks must reach their scratch-mark (both CPUs ran a program); serial:\n{serial}"
    );
}

#[test]
fn smpstress_test_passes() {
    // M19 stress: idle-CPU steal proof + concurrent heap growth (shootdown
    // crossings) + hammering with exact frame closure.
    let (code, serial) = boot(&image("test-smpstress"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-smpstress should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-smpstress] passed"),
        "test-smpstress success marker missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-smpstress] phase A: steal proven"),
        "the steal proof must show the owner flip; serial:\n{serial}"
    );
}

#[test]
fn uefi_image_boots_and_timer_ticks() {
    // Since the APIC work (M17), the timer is LAPIC-delivered on every boot
    // path — the UEFI image is live, not just booting: assert the heartbeat.
    //
    // OVMF's first-boot device enumeration is flaky under QEMU (the disk is
    // sometimes "Not Found" when BDS builds boot options) — retry up to 3x.
    let image = image("galexy-os");
    let mut last = String::new();
    for _ in 0..3 {
        last = boot_uefi_until(&image, Duration::from_secs(45), uefi_shell_live);
        if uefi_shell_live(&last) {
            break;
        }
    }
    assert!(
        last.contains("boot info: rsdp_addr"),
        "UEFI boot info marker missing after 3 attempts; serial:\n{last}"
    );
    assert!(
        last.contains("[mm] frame allocator ready"),
        "UEFI memory bring-up marker missing; serial:\n{last}"
    );
    assert!(
        serial_uptime_secs(&last) >= 1,
        "UEFI timer uptime prefix missing (LAPIC timer must tick under OVMF); serial:\n{last}"
    );
    assert!(
        last.contains("[acpi] madt ready"),
        "UEFI MADT discovery marker missing; serial:\n{last}"
    );
    assert!(
        last.contains("[apic] lapic up"),
        "UEFI LAPIC enable marker missing; serial:\n{last}"
    );
}

#[test]
fn main_kernel_boots_and_timer_ticks() {
    // The interactive kernel never exits; verify liveness markers instead.
    // (Generous window: TCG boot + banner render stretch badly when the
    // host is loaded — 20 s was observed to cut the first heartbeat off.)
    // The cap stays 45s for a loaded host. The boot returns as soon as
    // the markers are in the log; sitting out the rest of the window
    // does not check anything further.
    let serial = boot_liveness_until(&image("galexy-os"), Duration::from_secs(45), |serial| {
        serial_uptime_secs(serial) >= 1
            && serial.contains("boot info: rsdp_addr")
            && serial.contains("[loader] program 'shell' ready")
    });
    assert!(
        serial.contains("boot info: rsdp_addr"),
        "boot info marker missing; serial:\n{serial}"
    );
    assert!(
        serial_uptime_secs(&serial) >= 1,
        "timer uptime prefix missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("[loader] program 'shell' ready"),
        "ring-3 shell was not spawned; serial:\n{serial}"
    );
}

/// KVM-only ceilings (µs). TCG is recorded in `docs/PERF.md` and is not
/// gated. These are loose until a host where `KVM_CREATE_VCPU` succeeds
/// records a release run. The landing host faults on `VMCLEAR` during
/// that probe, so `use_kvm()` is false there and these ceilings stay
/// unenforced.
const BENCH_YIELD_US: u64 = 2_000_000;
const BENCH_SPAWN_US: u64 = 2_000_000;
const BENCH_PIPE_US: u64 = 2_000_000;
const BENCH_GALFS_US: u64 = 5_000_000;
const BENCH_REPAINT_US: u64 = 5_000_000;

fn bench_us(serial: &str, name: &str) -> u64 {
    let key = format!("[bench] name={name} us=");
    let line = serial
        .lines()
        .find(|line| line.contains(&key))
        .unwrap_or_else(|| panic!("missing {key}; serial:\n{serial}"));
    let raw = line
        .split("us=")
        .nth(1)
        .unwrap_or_else(|| panic!("bad bench line {line}"));
    raw.trim()
        .parse()
        .unwrap_or_else(|_| panic!("bad bench us in {line}"))
}

#[test]
fn bench_test_passes() {
    let (code, serial) = boot(&image("test-bench"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-bench should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-bench] passed"),
        "test-bench success marker missing; serial:\n{serial}"
    );
    let yield_us = bench_us(&serial, "yield");
    let spawn_us = bench_us(&serial, "spawn");
    let pipe_us = bench_us(&serial, "pipe");
    let galfs_us = bench_us(&serial, "galfs");
    let repaint_us = bench_us(&serial, "repaint");
    assert!(yield_us > 0 && spawn_us > 0 && pipe_us > 0);
    if use_kvm() {
        assert!(yield_us < BENCH_YIELD_US, "yield {yield_us} us");
        assert!(spawn_us < BENCH_SPAWN_US, "spawn {spawn_us} us");
        assert!(pipe_us < BENCH_PIPE_US, "pipe {pipe_us} us");
        assert!(galfs_us < BENCH_GALFS_US, "galfs {galfs_us} us");
        assert!(repaint_us < BENCH_REPAINT_US, "repaint {repaint_us} us");
    }
}

/// True when the UEFI interactive boot has shown every marker the test
/// asserts, including a one-second timer heartbeat.
fn uefi_shell_live(serial: &str) -> bool {
    serial_uptime_secs(serial) >= 1
        && serial.contains("boot info: rsdp_addr")
        && serial.contains("[mm] frame allocator ready")
        && serial.contains("[acpi] madt ready")
        && serial.contains("[apic] lapic up")
}

/// Highest `Ns:` uptime prefix seen in a serial transcript (tickless may
/// skip printing on the exact `1s:` boundary).
fn net_lines(lines: &[(&str, &str)], final_marker: &str, timeout: Duration) -> String {
    let mut owned: Vec<(String, String)> = with_login(&[])
        .into_iter()
        .map(|(code, echo)| (code.to_string(), echo.to_string()))
        .collect();
    owned.extend(type_line("net up", "10.0.2.15/24 via 10.0.2.2"));
    for (line, marker) in lines {
        owned.extend(type_line(line, marker));
    }
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        final_marker,
        Duration::from_millis(30),
        timeout,
    )
}

#[test]
fn usb_test_passes() {
    let (code, serial) = boot_xhci(&image("test-usb"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-usb should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-usb] passed"),
        "controller proof missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("[xhci] link up"),
        "controller did not report a link; serial:\n{serial}"
    );
}

#[test]
fn usb_list_shows_the_keyboard() {
    let mut owned: Vec<(String, String)> = with_login(&[])
        .into_iter()
        .map(|(code, echo)| (code.to_string(), echo.to_string()))
        .collect();
    owned.extend(type_line("usb", "0627:0001"));
    owned.extend(type_line("svc status usb", "usb running"));
    owned.extend(type_line("useradd eve", "Password: "));
    owned.extend([
        ("e".to_string(), "*".to_string()),
        ("v".to_string(), "*".to_string()),
        ("e".to_string(), "*".to_string()),
        ("ret".to_string(), "owner@galexy> ".to_string()),
    ]);
    // The USB keyboard's F-keys are not console switches. Log eve in
    // on this seat. The password is typed through the same HID pipe.
    owned.extend(type_line("logout", "Login as: "));
    owned.extend(type_line("eve", "Password: "));
    owned.extend([
        ("e".to_string(), "*".to_string()),
        ("v".to_string(), "*".to_string()),
        ("e".to_string(), "*".to_string()),
        ("ret".to_string(), "eve@galexy> ".to_string()),
    ]);
    owned.extend(type_line("usb", "0627:0001"));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial = boot_and_type_usb(
        &image("galexy-os"),
        &keys,
        "unclaimed",
        "usb running",
        Duration::from_millis(30),
        Duration::from_secs(240),
    );
    let hits = serial.matches("0627:0001").count();
    assert!(
        hits >= 2,
        "list should repeat the keyboard id (saw {hits}); serial:\n{serial}"
    );
    assert!(
        serial.contains("claimed hid-kbd"),
        "the boot keyboard should be claimed; serial:\n{serial}"
    );
    assert!(
        serial.contains("unclaimed"),
        "the tablet is a different protocol and stays unclaimed; serial:\n{serial}"
    );
    assert!(
        serial.contains("[xhci] hid armed"),
        "the interrupt pipe should arm; serial:\n{serial}"
    );
    assert!(
        serial.contains("usb running"),
        "svc status usb; serial:\n{serial}"
    );
    let eve = serial
        .find("[auth] session login user=eve")
        .expect("eve never logged in");
    assert!(
        serial[eve..].contains("0627:0001"),
        "the usb use rule names usb-list, so eve's list shows the keyboard; serial:\n{serial}"
    );
}

#[test]
fn wire_test_passes() {
    let (code, serial) = boot_galfs_once_virtio(&image("test-wire"), false);
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-wire should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-wire] passed"),
        "wire proof missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-wire] mac 52:54:00:12:34:56"),
        "logged mac; serial:\n{serial}"
    );
}

#[test]
fn lane_test_passes() {
    let (code, serial) = boot(&image("test-lane"));
    assert_eq!(
        code,
        Some(QEMU_EXIT_SUCCESS),
        "test-lane should exit with Success; serial:\n{serial}"
    );
    assert!(
        serial.contains("[test-lane] passed"),
        "lane proof missing; serial:\n{serial}"
    );
    assert!(serial.contains("[test-lane] shell denied"));
}

/// Milestone 80: the service takes the QEMU user-net lease and the host
/// receives one datagram whose payload is `galexy`.
#[test]
fn net_udp_and_tcp_reach_the_host() {
    let udp = std::net::UdpSocket::bind("0.0.0.0:4580").expect("bind udp 4580");
    udp.set_read_timeout(Some(Duration::from_millis(200)))
        .expect("udp timeout");
    let tcp = std::net::TcpListener::bind("0.0.0.0:4581").expect("bind tcp 4581");
    tcp.set_nonblocking(true).expect("tcp nonblocking");
    let got = Arc::new(AtomicUsize::new(0));
    let flag = Arc::clone(&got);
    let reader = std::thread::spawn(move || {
        let mut buf = [0u8; 256];
        for _ in 0..900 {
            if let Ok((n, _)) = udp.recv_from(&mut buf) {
                if buf[..n].windows(6).any(|w| w == b"galexy") {
                    flag.store(n, Ordering::Relaxed);
                    return;
                }
            }
        }
    });
    let mut owned: Vec<(String, String)> = with_login(&[])
        .into_iter()
        .map(|(code, echo)| (code.to_string(), echo.to_string()))
        .collect();
    owned.extend(type_line("net up", "10.0.2.15/24 via 10.0.2.2"));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "[net] tcp ok",
        Duration::from_millis(30),
        Duration::from_secs(180),
    );
    let _ = tcp.accept();
    reader.join().expect("udp reader");
    assert!(
        got.load(Ordering::Relaxed) > 0,
        "host did not receive the galexy datagram; serial:\n{serial}"
    );
    assert!(
        serial.contains("[net] udp ok") && serial.contains("[net] tcp ok"),
        "guest did not finish the proofs; serial:\n{serial}"
    );
    assert!(
        serial.contains("[net] link up mac=52:54:00:12:34:56"),
        "link log missing; serial:\n{serial}"
    );
    let addr = serial
        .find("[net] addr 10.0.2.15/24")
        .expect("dhcp did not log an address");
    assert!(addr > 0, "dhcp did not log an address; serial:\n{serial}");
}

/// A static IPv6 address on an empty link, then a fresh boot that learns
/// DHCPv4 and DHCPv6 and pins an IPv6 resolver.
#[test]
fn net_v6_print_static_and_dns() {
    let mut owned: Vec<(String, String)> = with_login(&[])
        .into_iter()
        .map(|(code, echo)| (code.to_string(), echo.to_string()))
        .collect();
    owned.extend(type_line(
        "net up fe80::1/64 via fe80::1",
        "fe80::1/64 via fe80::1",
    ));
    owned.extend(type_line("net", "fe80::1/64 via fe80::1"));
    owned.extend(type_line("shutdown", "[init] power"));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "[init] power",
        Duration::from_millis(30),
        Duration::from_secs(180),
    );
    assert!(
        serial.contains("fe80::1/64 via fe80::1"),
        "static v6 was not installed; serial:\n{serial}"
    );
    assert!(
        !serial.contains("10.0.2.15"),
        "static v6 started DHCPv4; serial:\n{serial}"
    );

    let mut owned: Vec<(String, String)> = with_login(&[])
        .into_iter()
        .map(|(code, echo)| (code.to_string(), echo.to_string()))
        .collect();
    owned.extend(type_line("net up", "10.0.2.15/24 via 10.0.2.2"));
    owned.extend(type_line("net", "fe80::"));
    owned.extend(type_line("connect --putkey", "wrote"));
    owned.extend(type_line("net dns fec0::2 /k", "ok"));
    owned.extend(type_line("shutdown", "[init] power"));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "[init] power",
        Duration::from_millis(30),
        Duration::from_secs(240),
    );
    assert!(
        serial.contains("fe80::5054:ff:fe12:3456/64"),
        "link-local missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("10.0.2.15/24 via 10.0.2.2"),
        "dhcpv4 missing; serial:\n{serial}"
    );
    assert!(
        serial.contains("ok"),
        "net dns did not accept the v6 resolver; serial:\n{serial}"
    );
    let _ = std::fs::write("/tmp/net-v6-seat.txt", &serial);
}

/// Milestone 126: one NTP reply sets civil UTC. A missing rule sends
/// nothing. A name is one lookup on the pinned DNS-over-TLS resolver.
/// No pin prints `access denied` and sends no packet. `10.0.2.2` and
/// `10.0.2.3` stay refused as resolvers.
#[test]
fn net_time_sets_the_date() {
    let unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_secs();
    let mut buf = [0u8; 19];
    let n = galexy_core::format_utc(unix, &mut buf).expect("civil");
    let when = std::str::from_utf8(&buf[..n]).expect("utf8").to_string();
    let shown = format!("{when} utc");
    let day = when[..10].to_string();
    let (cert_der, key_der) = listener_identity();
    let dot_hits = Arc::new(AtomicUsize::new(0));
    let query = Arc::new(Mutex::new(Vec::new()));
    let dot_bg = Arc::clone(&dot_hits);
    let query_bg = Arc::clone(&query);
    // A resolved 10.0.2.2 is dropped, the same as a resolver pin of that
    // address. The answer is the host address the NTP socket also hears.
    let dot = std::thread::spawn(move || {
        host_dot_serve_answer(
            cert_der,
            key_der,
            dot_bg,
            Some(query_bg),
            [172, 30, 0, 2],
            "127.0.0.1",
            18_853,
        )
    });
    wait_local_port(18_853);
    let proxy = start_dot_proxy(853, 18_853);
    let ntp = start_fixed_ntp(unix);
    let mut owned: Vec<(String, String)> = with_login(&[])
        .into_iter()
        .map(|(code, echo)| (code.to_string(), echo.to_string()))
        .collect();
    owned.extend(type_line("net up", "10.0.2.15/24 via 10.0.2.2"));
    owned.extend(type_line("net link", "10.0.2.15/24 via 10.0.2.2"));
    owned.extend(type_line("svc date", "unset"));
    owned.extend(type_line("net dns 10.0.2.2", "access denied"));
    owned.extend(type_line("net dns 10.0.2.3", "access denied"));
    owned.extend(type_line("net dns 1.1.1.1", "clock not set"));
    owned.extend(type_line("net time example", "bad"));
    owned.extend(type_line("sec net time time.example shell", "ok"));
    owned.extend(type_line("net time time.example", "access denied"));
    owned.extend(type_line("net time 10.0.2.2", "access denied"));
    owned.extend(type_line("sec net time 1.2.3.4 shell", "ok"));
    owned.extend(type_line("net time 10.0.2.2", "access denied"));
    owned.extend(type_line("sec net time 10.0.2.2 shell", "ok"));
    owned.extend(type_line("net time 10.0.2.2", &shown));
    owned.extend(type_line("svc date", &day));
    owned.extend(type_line("net dns 1.1.1.1", "ok "));
    owned.extend(type_line("connect --putkey", "wrote"));
    owned.extend(type_line("net dns 172.30.0.2 /k", "ok"));
    owned.extend(type_line("sec net time cloudflare-dns.com shell", "ok"));
    owned.extend(type_line("net time cloudflare-dns.com", &shown));
    owned.extend(type_line("sec net time 10.0.2.2 shell2", "ok"));
    owned.extend(type_line("useradd eve", "Password: "));
    owned.extend([
        ("e".into(), "*".into()),
        ("v".into(), "*".into()),
        ("e".into(), "*".into()),
        ("ret".into(), "owner@galexy> ".into()),
        ("f2".into(), "[tty] 2".into()),
    ]);
    owned.extend(type_line("eve", "Password: "));
    owned.extend([
        ("e".into(), "*".into()),
        ("v".into(), "*".into()),
        ("e".into(), "*".into()),
        ("ret".into(), "eve@galexy> ".into()),
    ]);
    owned.extend(type_line("net time 10.0.2.2", "access denied"));
    owned.extend(type_line("net time cloudflare-dns.com", "access denied"));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial = boot_and_type_rtc(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "eve@galexy>",
        Duration::from_millis(30),
        Duration::from_secs(360),
        "base=1990-01-01,clock=vm",
    );
    let hits = ntp.hits();
    drop(ntp);
    drop(proxy);
    drop(dot);
    let asked = query.lock().map(|q| q.clone()).unwrap_or_default();
    assert!(
        !serial.contains("[PANIC]") && !serial.contains("double fault"),
        "kernel panicked; serial:\n{serial}"
    );
    assert!(
        serial.contains("[date] unset"),
        "the 1990 chip should not seed Date; serial:\n{serial}"
    );
    assert!(
        serial.contains(&format!("[date] set {shown}")),
        "the transmit time did not set Date; serial:\n{serial}"
    );
    assert!(
        serial.contains(&shown),
        "net time did not print the civil time; serial:\n{serial}"
    );
    assert!(
        serial.contains("clock not set"),
        "an unset clock did not refuse net dns; serial:\n{serial}"
    );
    assert!(
        serial.lines().any(dns_ok_line),
        "net dns did not proceed after the clock was set; serial:\n{serial}"
    );
    assert_eq!(
        hits, 2,
        "the address query and the domain query each send once; serial:\n{serial}"
    );
    assert_eq!(
        dot_hits.load(Ordering::Relaxed),
        1,
        "an unpinned name sent a lookup; serial:\n{serial}"
    );
    assert!(
        asked.windows(10).any(|w| w == b"cloudflare") && asked.windows(3).any(|w| w == b"com"),
        "the lookup was not for cloudflare-dns.com: {asked:?}"
    );
    assert!(
        !serial.contains("udp/53") && !serial.contains("port 53"),
        "plaintext DNS showed up; serial:\n{serial}"
    );
    assert!(
        serial.contains("access denied"),
        "a refusal did not print access denied; serial:\n{serial}"
    );
}

struct NtpServer {
    child: std::process::Child,
    hits_path: std::path::PathBuf,
    script: std::path::PathBuf,
    pid_path: std::path::PathBuf,
}

impl NtpServer {
    fn hits(&self) -> usize {
        std::fs::read_to_string(&self.hits_path)
            .ok()
            .and_then(|text| text.trim().parse().ok())
            .unwrap_or(0)
    }
}

impl Drop for NtpServer {
    fn drop(&mut self) {
        if let Ok(pid) = std::fs::read_to_string(&self.pid_path) {
            let _ = std::process::Command::new("sudo")
                .args(["-n", "kill", "-TERM", pid.trim()])
                .status();
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.script);
        let _ = std::fs::remove_file(&self.hits_path);
        let _ = std::fs::remove_file(&self.pid_path);
    }
}

/// One NTP server on UDP 123. The guest reaches it at `10.0.2.2`.
/// The reply's transmit time is `unix`. Port 123 is privileged, so the
/// process is started with `sudo -n`.
fn start_fixed_ntp(unix: u64) -> NtpServer {
    let id = std::process::id();
    let dir = std::env::temp_dir();
    let hits_path = dir.join(format!("galexy-ntp-{id}.hits"));
    let pid_path = dir.join(format!("galexy-ntp-{id}.pid"));
    let script = dir.join(format!("galexy-ntp-{id}.py"));
    let src = r#"import os, socket, struct, sys, time
hits_path, pid_path, unix = sys.argv[1], sys.argv[2], int(sys.argv[3])
ntp = (unix + 2208988800) & 0xFFFFFFFF
open(pid_path, "w").write(str(os.getpid()))
os.chmod(pid_path, 0o644)
hits = 0
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
s.bind(("0.0.0.0", 123))
s.settimeout(0.2)
def publish():
    with open(hits_path, "w") as out:
        out.write(str(hits))
    os.chmod(hits_path, 0o644)
publish()
end = time.time() + 500
while time.time() < end:
    try:
        data, addr = s.recvfrom(128)
    except socket.timeout:
        continue
    if len(data) < 48 or (data[0] & 7) != 3:
        continue
    hits += 1
    publish()
    reply = bytearray(48)
    reply[0] = 0x24
    reply[1] = 1
    reply[24:32] = data[40:48]
    reply[40:44] = struct.pack("!I", ntp)
    s.sendto(reply, addr)
"#;
    std::fs::write(&script, src).expect("write ntp helper");
    let mut child = std::process::Command::new("sudo")
        .args([
            "-n",
            "python3",
            script.to_str().expect("script path"),
            hits_path.to_str().expect("hits path"),
            pid_path.to_str().expect("pid path"),
            &unix.to_string(),
        ])
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("sudo python3 for the NTP helper");
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        if std::fs::read_to_string(&hits_path).is_ok() {
            break;
        }
        if let Some(status) = child.try_wait().expect("ntp wait") {
            let mut err = String::new();
            if let Some(stderr) = child.stderr.as_mut() {
                let _ = std::io::Read::read_to_string(stderr, &mut err);
            }
            panic!("ntp helper exited {status}: {err}");
        }
        if std::time::Instant::now() > deadline {
            panic!("ntp helper did not bind UDP 123");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    NtpServer {
        child,
        hits_path,
        script,
        pid_path,
    }
}

struct PortProxy {
    child: std::process::Child,
    script: std::path::PathBuf,
    pid_path: std::path::PathBuf,
}

impl Drop for PortProxy {
    fn drop(&mut self) {
        if let Ok(pid) = std::fs::read_to_string(&self.pid_path) {
            let _ = std::process::Command::new("sudo")
                .args(["-n", "kill", "-TERM", pid.trim()])
                .status();
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.script);
        let _ = std::fs::remove_file(&self.pid_path);
    }
}

/// Port 853 is the resolver port. Some hosts refuse an unprivileged
/// bind there, so a root proxy forwards it to the server on `dest`.
fn start_dot_proxy(listen: u16, dest: u16) -> PortProxy {
    let id = std::process::id();
    let dir = std::env::temp_dir();
    let pid_path = dir.join(format!("galexy-dot-proxy-{id}.pid"));
    let script = dir.join(format!("galexy-dot-proxy-{id}.py"));
    let src = r#"import os, socket, sys, threading, time
listen_port, dest_port, pid_path = int(sys.argv[1]), int(sys.argv[2]), sys.argv[3]
open(pid_path, "w").write(str(os.getpid()))
os.chmod(pid_path, 0o644)
s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
s.bind(("0.0.0.0", listen_port))
s.listen(16)
s.settimeout(0.5)

def pump(src, dst):
    try:
        while True:
            data = src.recv(16384)
            if not data:
                break
            dst.sendall(data)
    except Exception:
        pass
    try:
        dst.shutdown(socket.SHUT_WR)
    except Exception:
        pass

end = time.time() + 500
while time.time() < end:
    try:
        client, _ = s.accept()
    except socket.timeout:
        continue
    try:
        upstream = socket.create_connection(("127.0.0.1", dest_port), 5)
    except Exception:
        client.close()
        continue
    threading.Thread(target=pump, args=(client, upstream), daemon=True).start()
    threading.Thread(target=pump, args=(upstream, client), daemon=True).start()
"#;
    std::fs::write(&script, src).expect("write dot proxy");
    let mut child = std::process::Command::new("sudo")
        .args([
            "-n",
            "python3",
            script.to_str().expect("script path"),
            &listen.to_string(),
            &dest.to_string(),
            pid_path.to_str().expect("pid path"),
        ])
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("sudo python3 for the DNS-over-TLS proxy");
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        if std::fs::read_to_string(&pid_path).is_ok() {
            break;
        }
        if let Some(status) = child.try_wait().expect("proxy wait") {
            let mut err = String::new();
            if let Some(stderr) = child.stderr.as_mut() {
                let _ = std::io::Read::read_to_string(stderr, &mut err);
            }
            panic!("dot proxy exited {status}: {err}");
        }
        if std::time::Instant::now() > deadline {
            panic!("dot proxy did not bind");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    PortProxy {
        child,
        script,
        pid_path,
    }
}

/// Forward `[fd00::1]:853` to the unprivileged resolver. Port 853 is
/// privileged, and the guest dials that address on the tap.
fn start_v6_dot_proxy(dest: u16) -> PortProxy {
    let id = std::process::id();
    let dir = std::env::temp_dir();
    let pid_path = dir.join(format!("galexy-dot6-proxy-{id}.pid"));
    let script = dir.join(format!("galexy-dot6-proxy-{id}.py"));
    let src = r#"import os, socket, sys, threading, time
dest_port, pid_path = int(sys.argv[1]), sys.argv[2]
open(pid_path, "w").write(str(os.getpid()))
os.chmod(pid_path, 0o644)
s = socket.socket(socket.AF_INET6, socket.SOCK_STREAM)
s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
s.setsockopt(socket.IPPROTO_IPV6, socket.IPV6_V6ONLY, 1)
s.bind(("fd00::1", 853))
s.listen(16)
s.settimeout(0.5)

def pump(src, dst):
    try:
        while True:
            data = src.recv(16384)
            if not data:
                break
            dst.sendall(data)
    except Exception:
        pass
    try:
        dst.shutdown(socket.SHUT_WR)
    except Exception:
        pass

end = time.time() + 500
while time.time() < end:
    try:
        client, _ = s.accept()
    except socket.timeout:
        continue
    try:
        upstream = socket.create_connection(("127.0.0.1", dest_port), 5)
    except Exception:
        client.close()
        continue
    threading.Thread(target=pump, args=(client, upstream), daemon=True).start()
    threading.Thread(target=pump, args=(upstream, client), daemon=True).start()
"#;
    std::fs::write(&script, src).expect("write v6 dot proxy");
    let mut child = std::process::Command::new("sudo")
        .args([
            "-n",
            "python3",
            script.to_str().expect("script path"),
            &dest.to_string(),
            pid_path.to_str().expect("pid path"),
        ])
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("sudo python3 for the v6 DNS-over-TLS proxy");
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        if std::fs::read_to_string(&pid_path).is_ok() {
            break;
        }
        if let Some(status) = child.try_wait().expect("proxy wait") {
            let mut err = String::new();
            if let Some(stderr) = child.stderr.as_mut() {
                let _ = std::io::Read::read_to_string(stderr, &mut err);
            }
            panic!("v6 dot proxy exited {status}: {err}");
        }
        if std::time::Instant::now() > deadline {
            panic!("v6 dot proxy did not bind");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    PortProxy {
        child,
        script,
        pid_path,
    }
}

fn wait_local_port(port: u16) {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    loop {
        if std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(200)).is_ok() {
            return;
        }
        if std::time::Instant::now() > deadline {
            panic!("nothing accepted on {port}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// A logged-in seat pings the QEMU user-net gateway and prints the echo reply.
#[test]
fn ping_gateway_replies() {
    let serial = net_lines(
        &[
            ("net link", "10.0.2.15/24 via 10.0.2.2"),
            ("ping 10.0.2.2", "reply from 10.0.2.2"),
        ],
        "reply from 10.0.2.2",
        Duration::from_secs(180),
    );
    assert!(
        serial.contains("reply from 10.0.2.2"),
        "the gateway did not answer ICMP echo; serial:\n{serial}"
    );
    assert!(
        !serial.contains("timeout"),
        "ping timed out; serial:\n{serial}"
    );
}

/// A logged-in seat pings a DNS name. The name is resolved over the
/// pinned DNS-over-TLS resolver once, then three ICMP echoes go to
/// that answer. A bad pin and a seat without the ping card send no query.
#[test]
fn ping_name_resolves() {
    let (cert_der, key_der) = listener_identity();
    let dot_hits = Arc::new(AtomicUsize::new(0));
    let query = Arc::new(Mutex::new(Vec::new()));
    let dot_bg = Arc::clone(&dot_hits);
    let query_bg = Arc::clone(&query);
    let dot = std::thread::spawn(move || host_dot_serve(cert_der, key_der, dot_bg, Some(query_bg)));
    let mut owned: Vec<(String, String)> = with_login(&[])
        .into_iter()
        .map(|(code, echo)| (code.to_string(), echo.to_string()))
        .collect();
    owned.extend(type_line("net up", "10.0.2.15/24 via 10.0.2.2"));
    owned.extend(type_line("net link", "10.0.2.15/24 via 10.0.2.2"));
    owned.extend(type_line("connect --putkey", "wrote"));
    owned.extend(type_line("net dns 172.30.0.2 /bad", "ok"));
    owned.extend(type_line("ping google.com", "access denied"));
    owned.extend(type_line("net dns 172.30.0.2 /k", "ok"));
    owned.extend(type_line("useradd eve", "Password: "));
    owned.extend([
        ("e".into(), "*".into()),
        ("v".into(), "*".into()),
        ("e".into(), "*".into()),
        ("ret".into(), "owner@galexy> ".into()),
        ("f2".into(), "[tty] 2".into()),
    ]);
    owned.extend(type_line("eve", "Password: "));
    owned.extend([
        ("e".into(), "*".into()),
        ("v".into(), "*".into()),
        ("e".into(), "*".into()),
        ("ret".into(), "eve@galexy> ".into()),
    ]);
    owned.extend(type_line("ping google.com", "access denied"));
    owned.push(("f1".into(), "[tty] 1".into()));
    owned.extend(type_line("ping google.com", "reply from 172.30.0.2"));
    owned.extend(type_line("ping 10.0.2.2", "reply from 10.0.2.2"));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "reply from 10.0.2.2",
        Duration::from_millis(30),
        Duration::from_secs(240),
    );
    drop(dot);
    let pin = listener_pin();
    let mut hex = String::new();
    for byte in pin {
        hex.push_str(&format!("{byte:02x}"));
    }
    let asked = query.lock().map(|q| q.clone()).unwrap_or_default();
    assert!(
        !serial.contains("[PANIC]") && !serial.contains("double fault"),
        "kernel panicked; serial:\n{serial}"
    );
    assert!(
        !serial.contains(&hex),
        "serial carried the resolver key; serial:\n{serial}"
    );
    assert!(
        !serial.contains("udp/53") && !serial.contains("port 53"),
        "plaintext DNS showed up; serial:\n{serial}"
    );
    assert!(
        serial.contains("reply from 172.30.0.2"),
        "the name did not answer; serial:\n{serial}"
    );
    assert!(
        serial.contains("reply from 10.0.2.2"),
        "an address ping stopped answering; serial:\n{serial}"
    );
    assert_eq!(
        serial.matches("[net] dot ").count(),
        1,
        "the lookup ran more than once; serial:\n{serial}"
    );
    assert_eq!(
        dot_hits.load(Ordering::Relaxed),
        1,
        "a denied card or a bad pin sent a query; hits"
    );
    assert!(
        asked.windows(6).any(|w| w == b"google") && asked.windows(3).any(|w| w == b"com"),
        "the query was not for google.com: {asked:?}"
    );
}

/// One `ping` looks the name up once, records three timed echoes, and
/// prints sent, received, and those times. `nslookup` prints the name
/// and the address from that same resolver.
#[test]
fn ping_three_echoes_and_nslookup() {
    let (cert_der, key_der) = listener_identity();
    let dot_hits = Arc::new(AtomicUsize::new(0));
    let query = Arc::new(Mutex::new(Vec::new()));
    let dot_bg = Arc::clone(&dot_hits);
    let query_bg = Arc::clone(&query);
    let dot = std::thread::spawn(move || host_dot_serve(cert_der, key_der, dot_bg, Some(query_bg)));
    let mut owned: Vec<(String, String)> = with_login(&[])
        .into_iter()
        .map(|(code, echo)| (code.to_string(), echo.to_string()))
        .collect();
    owned.extend(type_line("net up", "10.0.2.15/24 via 10.0.2.2"));
    owned.extend(type_line("net link", "10.0.2.15/24 via 10.0.2.2"));
    owned.extend(type_line("connect --putkey", "wrote"));
    owned.extend(type_line("net dns 172.30.0.2 /k", "ok"));
    owned.extend(type_line("ping google.com", "sent 3"));
    owned.extend(type_line("nslookup google.com", "google.com 172.30.0.2"));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "google.com 172.30.0.2",
        Duration::from_millis(30),
        Duration::from_secs(240),
    );
    drop(dot);
    let pin = listener_pin();
    let mut hex = String::new();
    for byte in pin {
        hex.push_str(&format!("{byte:02x}"));
    }
    let asked = query.lock().map(|q| q.clone()).unwrap_or_default();
    let visible = strip_host_chrome(&serial);
    assert!(
        !serial.contains("[PANIC]") && !serial.contains("double fault"),
        "kernel panicked; serial:\n{serial}"
    );
    assert!(
        !serial.contains(&hex),
        "serial carried the resolver key; serial:\n{serial}"
    );
    assert!(
        !serial.contains("udp/53") && !serial.contains("port 53"),
        "plaintext DNS showed up; serial:\n{serial}"
    );
    assert!(
        !visible.contains("timeout"),
        "an echo was lost; serial:\n{visible}"
    );
    assert_eq!(
        visible
            .lines()
            .filter(|line| timed_echo_line(line, "172.30.0.2"))
            .count(),
        3,
        "one ping did not record three timed echoes; serial:\n{visible}"
    );
    assert!(
        visible.lines().any(ping_summary_line),
        "the summary did not list three times; serial:\n{visible}"
    );
    assert!(
        visible.contains("google.com 172.30.0.2"),
        "nslookup did not print the address; serial:\n{visible}"
    );
    assert_eq!(
        serial.matches("[net] dot ").count(),
        2,
        "ping and nslookup should each look the name up once; serial:\n{serial}"
    );
    assert_eq!(
        dot_hits.load(Ordering::Relaxed),
        2,
        "a ping echo sent its own query; hits"
    );
    assert!(
        asked.windows(6).any(|w| w == b"google") && asked.windows(3).any(|w| w == b"com"),
        "the query was not for google.com: {asked:?}"
    );
}

fn timed_echo_line(line: &str, ip: &str) -> bool {
    let Some(rest) = line.strip_prefix(&format!("reply from {ip} time ")) else {
        return false;
    };
    let Some(num) = rest.strip_suffix(" ms") else {
        return false;
    };
    !num.is_empty() && num.bytes().all(|b| b.is_ascii_digit())
}

fn ping_summary_line(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("sent 3 received 3 time ") else {
        return false;
    };
    let Some(nums) = rest.strip_suffix(" ms") else {
        return false;
    };
    let parts: Vec<&str> = nums.split(' ').filter(|s| !s.is_empty()).collect();
    parts.len() == 3 && parts.iter().all(|s| s.bytes().all(|b| b.is_ascii_digit()))
}

/// Milestone 125. No key file reads the certificate. The listener
/// certificate chains to neither the bundle nor a wrong pin, so the pin
/// is refused and no query is sent. The key file accepts only that key.
/// `10.0.2.2` and `10.0.2.3` stay refused.
#[test]
fn resolver_pin_still_wins() {
    let (cert_der, key_der) = listener_identity();
    let dot_hits = Arc::new(AtomicUsize::new(0));
    let query = Arc::new(Mutex::new(Vec::new()));
    let dot_bg = Arc::clone(&dot_hits);
    let query_bg = Arc::clone(&query);
    let dot = std::thread::spawn(move || host_dot_serve(cert_der, key_der, dot_bg, Some(query_bg)));
    let mut owned: Vec<(String, String)> = with_login(&[])
        .into_iter()
        .map(|(code, echo)| (code.to_string(), echo.to_string()))
        .collect();
    owned.extend(type_line("net up", "10.0.2.15/24 via 10.0.2.2"));
    owned.extend(type_line("net link", "10.0.2.15/24 via 10.0.2.2"));
    owned.extend(type_line("net dns 10.0.2.2", "access denied"));
    owned.extend(type_line("net dns 10.0.2.3", "access denied"));
    owned.extend(type_line("connect --putkey", "wrote"));
    owned.extend(type_line("net dns 10.0.2.2 /k", "access denied"));
    owned.extend(type_line("net dns 10.0.2.3 /k", "access denied"));
    owned.extend(type_line("net dns 172.30.0.2", "chain refused"));
    owned.extend(type_line("ping google.com", "access denied"));
    owned.extend(type_line("net dns 172.30.0.2 /bad", "ok"));
    owned.extend(type_line("ping google.com", "access denied"));
    owned.extend(type_line("net dns 172.30.0.2 /k", "ok"));
    owned.extend(type_line("ping google.com", "reply from 172.30.0.2"));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "reply from 172.30.0.2",
        Duration::from_millis(30),
        Duration::from_secs(240),
    );
    drop(dot);
    let pin = listener_pin();
    let mut hex = String::new();
    for byte in pin {
        hex.push_str(&format!("{byte:02x}"));
    }
    let asked = query.lock().map(|q| q.clone()).unwrap_or_default();
    assert!(
        !serial.contains("[PANIC]") && !serial.contains("double fault"),
        "kernel panicked; serial:\n{serial}"
    );
    assert!(
        !serial.contains(&hex),
        "serial carried the resolver key; serial:\n{serial}"
    );
    assert!(
        !serial.contains("udp/53") && !serial.contains("port 53"),
        "plaintext DNS showed up; serial:\n{serial}"
    );
    assert_eq!(
        dot_hits.load(Ordering::Relaxed),
        1,
        "a certificate that does not chain sent a query; serial:\n{serial}"
    );
    assert!(
        asked.windows(6).any(|w| w == b"google") && asked.windows(3).any(|w| w == b"com"),
        "the query was not for google.com: {asked:?}"
    );
    assert_eq!(
        serial.matches("access denied").count(),
        6,
        "a refused resolver or a bad pin was accepted; serial:\n{serial}"
    );
    assert!(
        serial.contains("chain refused"),
        "a certificate that chains to neither did not say why; serial:\n{serial}"
    );
}

/// A `sec` dial rule lets `fetch` connect. A different key still
/// handshakes and is refused. No rule is `access denied`.
#[test]
fn fetch_grant_typing_e2e() {
    let (cert_der, key_der, pin) = host_echo_cert();
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_bg = Arc::clone(&hits);
    let server = std::thread::spawn(move || host_echo_serve(4582, cert_der, key_der, hits_bg));
    let wrong = "11".repeat(32);
    let save_pin = format!("echo {pin} > k");
    let save_wrong = format!("echo {wrong} > b");
    let serial = net_lines(
        &[
            (save_pin.as_str(), "owner@galexy>"),
            ("net allow echo 10.0.2.2:4582 k", "ok"),
            ("fetch echo", "access denied"),
            ("sec net dial echo:4582 fetch", "ok"),
            ("fetch echo", "lane ok"),
            (save_wrong.as_str(), "owner@galexy>"),
            ("net allow bad 10.0.2.2:4582 b", "ok"),
            ("sec net dial bad:4582 fetch", "ok"),
            ("fetch bad", "changed"),
        ],
        "changed",
        Duration::from_secs(150),
    );
    drop(server);
    assert!(
        serial.contains("lane ok"),
        "granted fetch did not print the body; serial:\n{serial}"
    );
    assert!(
        serial.contains("access denied"),
        "ungranted fetch was not refused; serial:\n{serial}"
    );
    assert!(
        serial.contains("fp=") && serial.contains("result=") && !serial.contains("key="),
        "audit line; serial:\n{serial}"
    );
    let n = hits.load(Ordering::Relaxed);
    assert_eq!(
        n, 2,
        "the allowed echo dial and the wrong-key dial; got {n}; serial:\n{serial}"
    );
}

/// A program dials only when a `sec` rule names it. No rule is
/// `access denied` and `dial` stays up. Storage asks are unchanged.
#[test]
fn cards_and_asks_typing_e2e() {
    let (cert_der, key_der, pin) = host_echo_cert();
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_bg = Arc::clone(&hits);
    let server = std::thread::spawn(move || host_echo_serve(4584, cert_der, key_der, hits_bg));
    let save_pin = format!("echo {pin} > k");
    let mut owned: Vec<(String, String)> = with_login(&[])
        .into_iter()
        .map(|(code, echo)| (code.to_string(), echo.to_string()))
        .collect();
    owned.extend(type_line(save_pin.as_str(), "owner@galexy>"));
    owned.extend(type_line("net up", "10.0.2.15/24 via 10.0.2.2"));
    owned.extend(type_line("net allow echo 10.0.2.2:4584 k", "ok"));
    owned.extend(type_line("dial echo", "still up"));
    owned.extend(type_line("sec net dial echo:4584 dial", "ok"));
    owned.extend(type_line("dial echo", "lane ok"));
    owned.extend(type_line("useradd eve", "Password: "));
    owned.extend([
        ("e".to_string(), "*".to_string()),
        ("v".to_string(), "*".to_string()),
        ("e".to_string(), "*".to_string()),
        ("ret".to_string(), "owner@galexy> ".to_string()),
        ("f2".to_string(), "[tty] 2".to_string()),
    ]);
    owned.extend(type_line("eve", "Password: "));
    owned.extend([
        ("e".to_string(), "*".to_string()),
        ("v".to_string(), "*".to_string()),
        ("e".to_string(), "*".to_string()),
        ("ret".to_string(), "eve@galexy> ".to_string()),
    ]);
    owned.extend(type_line("fetch echo", "access denied"));
    owned.extend(type_line("ping 10.0.2.2", "access denied"));
    owned.extend(type_line("net serve echo", "access denied"));
    owned.extend(type_line("dial echo", "lane ok"));
    owned.push(("f1".to_string(), "[tty] 1".to_string()));
    owned.extend(type_line("cd Desktop", "owner@galexy:/Desktop> "));
    owned.extend(type_line("echo hi > note", "owner@galexy:/Desktop> "));
    owned.extend(type_line("cd /", "owner@galexy> "));
    owned.push(("f2".to_string(), "[tty] 2".to_string()));
    owned.extend(type_line(
        "cat /owner@Desktop/note /owner@Desktop/note",
        "wants storage",
    ));
    owned.extend(type_line("no", "cat: failed"));
    owned.extend(type_line("cat /owner@Desktop/note", "wants storage"));
    owned.extend(type_line("yes", "hi"));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "hi",
        Duration::from_millis(30),
        Duration::from_secs(300),
    );
    drop(server);
    assert!(
        !serial.contains("[PANIC]") && !serial.contains("double fault"),
        "kernel panicked; serial:\n{serial}"
    );
    let eve = serial.find("eve@galexy>").expect("eve never logged in");
    assert!(
        serial[..eve].contains("access denied"),
        "a dial with no rule was allowed; serial:\n{serial}"
    );
    assert_eq!(
        serial.matches("wants storage").count(),
        2,
        "one prompt per cat run; serial:\n{serial}"
    );
    assert!(
        serial.matches("cat: failed").count() >= 2,
        "no must refuse both opens; serial:\n{serial}"
    );
    assert!(
        serial.contains("still up"),
        "dial must stay up after no; serial:\n{serial}"
    );
    assert!(
        !serial.contains("task 'dial' killed") && !serial.contains("task 'cat' killed"),
        "a no must not kill the program; serial:\n{serial}"
    );
    let yes_at = serial.rfind("wants storage").expect("storage yes");
    assert!(
        serial[yes_at..].contains("hi"),
        "yes did not open the file; serial:\n{serial}"
    );
    // Admin dials twice in one run, eve's yes dials twice. The no run
    // and eve's fetch, ping, and serve open no TCP.
    assert_eq!(
        hits.load(Ordering::Relaxed),
        4,
        "handshakes; serial:\n{serial}"
    );
}

/// `connect` is `TcpStream::connect`. A `sec` rule names the program.
/// UDP and a timeout stay `unsupported`. An address with no rule is
/// `access denied` and the program stays up.
#[test]
fn connect_asks_then_dials() {
    let (cert_der, key_der, pin) = host_echo_cert();
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_bg = Arc::clone(&hits);
    let server = std::thread::spawn(move || host_echo_serve(4586, cert_der, key_der, hits_bg));
    let save_pin = format!("echo {pin} > k");
    let mut owned: Vec<(String, String)> = with_login(&[])
        .into_iter()
        .map(|(code, echo)| (code.to_string(), echo.to_string()))
        .collect();
    owned.extend(type_line(save_pin.as_str(), "owner@galexy>"));
    owned.extend(type_line("net up", "10.0.2.15/24 via 10.0.2.2"));
    owned.extend(type_line("net allow echo 10.0.2.2:4586 k", "ok"));
    owned.extend(type_line("sec net dial echo:4586 connect", "ok"));
    owned.extend(type_line("useradd eve", "Password: "));
    owned.extend([
        ("e".to_string(), "*".to_string()),
        ("v".to_string(), "*".to_string()),
        ("e".to_string(), "*".to_string()),
        ("ret".to_string(), "owner@galexy> ".to_string()),
        ("f2".to_string(), "[tty] 2".to_string()),
    ]);
    owned.extend(type_line("eve", "Password: "));
    owned.extend([
        ("e".to_string(), "*".to_string()),
        ("v".to_string(), "*".to_string()),
        ("e".to_string(), "*".to_string()),
        ("ret".to_string(), "eve@galexy> ".to_string()),
    ]);
    owned.extend(type_line("connect --bind", "access denied"));
    owned.extend(type_line("connect --udp", "unsupported"));
    owned.extend(type_line("connect --timeout", "unsupported"));
    owned.extend(type_line("connect 10.0.2.2:9", "access denied"));
    owned.extend(type_line("connect echo", "lane ok"));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "lane ok",
        Duration::from_millis(30),
        Duration::from_secs(300),
    );
    drop(server);
    assert!(
        !serial.contains("[PANIC]") && !serial.contains("double fault"),
        "kernel panicked; serial:\n{serial}"
    );
    assert!(
        !serial.contains("nodelay"),
        "setsockopt was accepted; serial:\n{serial}"
    );
    let eve = serial.find("eve@galexy>").expect("eve never logged in");
    assert!(
        !serial[..eve].contains("lane ok"),
        "connect dialed before its rule was used; serial:\n{serial}"
    );
    assert!(
        serial.matches("unsupported").count() >= 2,
        "udp and timeout stay unsupported; serial:\n{serial}"
    );
    assert!(
        serial.matches("access denied").count() >= 2,
        "an ungranted address and bind stay denied; serial:\n{serial}"
    );
    assert!(
        serial.contains("still up"),
        "a refusal must leave the program up; serial:\n{serial}"
    );
    assert!(
        !serial.contains("task 'connect' killed"),
        "a refusal must not kill the program; serial:\n{serial}"
    );
    assert!(
        serial.contains("lane ok"),
        "the ruled dial did not read the lane; serial:\n{serial}"
    );
    assert_eq!(
        hits.load(Ordering::Relaxed),
        1,
        "only the accepted dial opens TCP; serial:\n{serial}"
    );
}

/// `lane.read` dials when a `sec` rule names the script file.
/// `socket.connect` on a script with no rule raises `OSError`.
#[test]
fn python_lane_typing_e2e() {
    if env!("GALEXY_HAVE_PYTHON") != "1" || env!("GALEXY_HAVE_DESK") != "1" {
        eprintln!("python_lane_typing_e2e: skipped (no desk image with python)");
        return;
    }
    let (cert_der, key_der, pin) = host_echo_cert();
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_bg = Arc::clone(&hits);
    let server = std::thread::spawn(move || host_echo_serve(4582, cert_der, key_der, hits_bg));
    let save_pin = format!("echo {pin} > k");
    let mut owned: Vec<(String, String)> = with_login(&[])
        .into_iter()
        .map(|(code, echo)| (code.to_string(), echo.to_string()))
        .collect();
    owned.extend(type_line(save_pin.as_str(), "owner@galexy>"));
    owned.extend(type_line("net up", "10.0.2.15/24 via 10.0.2.2"));
    owned.extend(type_line("net allow echo 10.0.2.2:4582 k", "ok"));
    owned.extend(type_line(
        "echo print(lane.read(\"echo\")) > lane.py",
        "owner@galexy>",
    ));
    owned.extend(type_line("sec net dial echo:4582 /lane.py", "ok"));
    owned.extend(type_line("python lane.py", "lane ok"));
    owned.extend(type_line("useradd eve", "Password: "));
    owned.extend([
        ("e".to_string(), "*".to_string()),
        ("v".to_string(), "*".to_string()),
        ("e".to_string(), "*".to_string()),
        ("ret".to_string(), "owner@galexy> ".to_string()),
        ("f2".to_string(), "[tty] 2".to_string()),
    ]);
    owned.extend(type_line("eve", "Password: "));
    owned.extend([
        ("e".to_string(), "*".to_string()),
        ("v".to_string(), "*".to_string()),
        ("e".to_string(), "*".to_string()),
        ("ret".to_string(), "eve@galexy> ".to_string()),
    ]);
    owned.extend(type_line(
        "echo import socket; print(socket.connect(\"echo\")) > sock.py",
        "eve@galexy>",
    ));
    owned.extend(type_line("python sock.py", "OSError"));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial = boot_and_type(
        &image("galexy-os-desk"),
        &keys,
        "[boot] main loop ready",
        "OSError",
        Duration::from_millis(30),
        Duration::from_secs(900),
    );
    drop(server);
    assert!(
        !serial.contains("[PANIC]") && !serial.contains("double fault"),
        "kernel panicked; serial:\n{serial}"
    );
    assert!(
        !serial.contains("module 'socket' is not allowed"),
        "import socket was refused; serial:\n{serial}"
    );
    let eve = serial.find("eve@galexy>").expect("eve never logged in");
    assert!(
        serial[..eve].contains("lane ok"),
        "admin's lane.read did not print the body; serial:\n{serial}"
    );
    assert!(
        serial.contains("OSError"),
        "a script with no rule was not OSError; serial:\n{serial}"
    );
    assert!(
        !serial.contains("task 'python' killed"),
        "a refusal must not kill the interpreter; serial:\n{serial}"
    );
    assert_eq!(
        hits.load(Ordering::Relaxed),
        1,
        "only the ruled script opens TCP; serial:\n{serial}"
    );
}

/// Milestone 83: `serve` attaches a gate, and the next inbound lane is
/// delivered to that listener. A second admin seat holds the write bit
/// and still receives no lane.
#[test]
fn serve_hands_the_lane_to_its_listener() {
    let port = 4591u16;
    let client = std::thread::spawn(move || host_lane_send(port, b"handoff-lane"));
    let pin = "11".repeat(32);
    let save_pin = format!("echo {pin} > k");
    let mut owned: Vec<(String, String)> = with_login(&[])
        .into_iter()
        .map(|(code, echo)| (code.to_string(), echo.to_string()))
        .collect();
    owned.extend(type_line(save_pin.as_str(), "owner@galexy>"));
    owned.extend(type_line("net up", "10.0.2.15/24 via 10.0.2.2"));
    owned.extend(type_line("net allow echo 10.0.2.2:4591 k", "ok"));
    owned.extend(type_line("sec net listen *:4591 shell", "ok"));
    owned.extend(type_line("sec net listen *:4591 shell2", "ok"));
    owned.extend(type_line("net serve echo", "attached"));
    owned.push(("f2".to_string(), "[tty] 2".to_string()));
    owned.extend(type_line("owner", "Password: "));
    owned.extend([
        ("t".to_string(), "*".to_string()),
        ("e".to_string(), "*".to_string()),
        ("s".to_string(), "*".to_string()),
        ("t".to_string(), "*".to_string()),
        ("p".to_string(), "*".to_string()),
        ("a".to_string(), "*".to_string()),
        ("s".to_string(), "*".to_string()),
        ("s".to_string(), "*".to_string()),
        ("ret".to_string(), "owner@galexy> ".to_string()),
    ]);
    owned.extend(type_line("net serve echo", "held"));
    owned.push(("f1".to_string(), "[tty] 1".to_string()));
    owned.extend(type_line("net serve echo", "handoff-lane"));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial = boot_and_type_fwd(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "handoff-lane",
        Duration::from_millis(30),
        Duration::from_secs(300),
        port,
    );
    let _ = client.join();
    assert!(
        !serial.contains("[PANIC]") && !serial.contains("double fault"),
        "kernel panicked; serial:\n{serial}"
    );
    let attached = serial
        .find("attached")
        .expect("the gate was not attached; serial:\n{serial}");
    let held = serial
        .find("held")
        .expect("the other seat was not answered; serial:\n{serial}");
    let body = serial
        .find("handoff-lane")
        .expect("the listener did not receive the lane; serial:\n{serial}");
    assert!(
        attached < held && held < body,
        "the lane arrived out of order; serial:\n{serial}"
    );
    assert_eq!(
        serial.matches("handoff-lane").count(),
        1,
        "the lane was delivered more than once; serial:\n{serial}"
    );
    assert!(
        serial.contains("result=handed") && serial.contains("fp=") && !serial.contains("key="),
        "audit line; serial:\n{serial}"
    );
}

/// Milestone 85: connections a peer never finishes are closed on the
/// deadline, and `svc status shell` still answers.
#[test]
fn net_flood_deadline_leaves_the_seat() {
    let stall = std::net::TcpListener::bind("0.0.0.0:4583").expect("bind tcp 4583");
    stall.set_nonblocking(true).expect("stall nonblocking");
    let held = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&held);
    let stop = Arc::new(AtomicBool::new(false));
    let stop_bg = Arc::clone(&stop);
    let accepter = std::thread::spawn(move || {
        let mut open = Vec::new();
        let deadline = std::time::Instant::now() + Duration::from_secs(200);
        while !stop_bg.load(Ordering::Relaxed) && std::time::Instant::now() < deadline {
            if let Ok((sock, _)) = stall.accept() {
                let _ = sock.set_read_timeout(Some(Duration::from_secs(30)));
                open.push(sock);
                count.fetch_add(1, Ordering::Relaxed);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        drop(open);
    });
    let serial = net_lines(
        &[
            ("net link", "10.0.2.15/24 via 10.0.2.2"),
            ("svc status net", "net running"),
            ("svc status shell", "shell running"),
        ],
        "[net] deadline",
        Duration::from_secs(180),
    );
    stop.store(true, Ordering::Relaxed);
    let _ = accepter.join();
    assert!(
        serial.contains("shell running"),
        "svc status shell did not answer; serial:\n{serial}"
    );
    assert!(
        serial.contains("[net] deadline"),
        "the deadline never fired; serial:\n{serial}"
    );
    let running_at = serial.find("shell running").unwrap_or(usize::MAX);
    let deadline_at = serial.find("[net] deadline").unwrap_or(0);
    assert!(
        running_at < deadline_at,
        "status answered after the deadline; serial:\n{serial}"
    );
    assert!(
        held.load(Ordering::Relaxed) > 0,
        "the stall peer accepted nothing; serial:\n{serial}"
    );
}

fn host_lane_send(port: u16, body: &'static [u8]) {
    let deadline = std::time::Instant::now() + Duration::from_secs(240);
    while std::time::Instant::now() < deadline && !serial_fwd_contains("held") {
        std::thread::sleep(Duration::from_millis(50));
    }
    if !serial_fwd_contains("held") {
        return;
    }
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let verifier = Arc::new(HostPin {
        pin: listener_pin(),
        provider: provider.clone(),
    });
    let config = Arc::new(
        rustls::ClientConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])
            .expect("tls 1.3")
            .dangerous()
            .with_custom_certificate_verifier(verifier)
            .with_no_client_auth(),
    );
    let mut sock = loop {
        if std::time::Instant::now() > deadline {
            return;
        }
        match std::net::TcpStream::connect_timeout(
            &std::net::SocketAddr::from(([127, 0, 0, 1], port)),
            Duration::from_secs(2),
        ) {
            Ok(sock) => break sock,
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    };
    let _ = sock.set_read_timeout(Some(Duration::from_secs(60)));
    let _ = sock.set_write_timeout(Some(Duration::from_secs(30)));
    let name = rustls::pki_types::ServerName::try_from("echo").expect("server name");
    let mut conn = rustls::ClientConnection::new(config, name).expect("tls client");
    {
        let mut tls = rustls::Stream::new(&mut conn, &mut sock);
        let _ = tls.write_all(body);
    }
    conn.send_close_notify();
    while conn.wants_write() {
        let _ = conn.write_tls(&mut sock);
    }
}

fn serial_fwd_contains(needle: &str) -> bool {
    let Ok(rd) = std::fs::read_dir(std::env::temp_dir()) else {
        return false;
    };
    let prefix = format!("galexy-serial-typing_fwd-{}", std::process::id());
    for ent in rd.flatten() {
        let name = ent.file_name().to_string_lossy().into_owned();
        if !name.starts_with(&prefix) || !name.ends_with(".log") {
            continue;
        }
        if std::fs::read_to_string(ent.path())
            .map(|text| text.contains(needle))
            .unwrap_or(false)
        {
            return true;
        }
    }
    false
}

#[derive(Debug)]
struct HostPin {
    pin: [u8; 32],
    provider: Arc<rustls::crypto::CryptoProvider>,
}

impl rustls::client::danger::ServerCertVerifier for HostPin {
    fn verify_server_cert(
        &self,
        end_entity: &rustls::pki_types::CertificateDer<'_>,
        _intermediates: &[rustls::pki_types::CertificateDer<'_>],
        _server_name: &rustls::pki_types::ServerName<'_>,
        _ocsp: &[u8],
        _now: rustls::pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        let Some(got) = cert_ed25519(end_entity.as_ref()) else {
            return Err(rustls::Error::General("pin-miss".into()));
        };
        if got != self.pin {
            return Err(rustls::Error::General("pin-mismatch".into()));
        }
        Ok(rustls::client::danger::ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &rustls::pki_types::CertificateDer<'_>,
        _dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        Err(rustls::Error::PeerIncompatible(
            rustls::PeerIncompatible::ServerDoesNotSupportTls12Or13,
        ))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )?;
        Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        vec![rustls::SignatureScheme::ED25519]
    }
}

fn listener_pin() -> [u8; 32] {
    let der = include_bytes!("../../userspace/net/src/listener_cert.der");
    cert_ed25519(der).expect("listener ed25519 pin")
}

fn cert_ed25519(der: &[u8]) -> Option<[u8; 32]> {
    let oid = [0x06, 0x03, 0x2b, 0x65, 0x70];
    let at = der.windows(oid.len()).position(|w| w == oid)?;
    let rest = &der[at + oid.len()..];
    let bit = rest.windows(3).position(|w| w == [0x03, 0x21, 0x00])?;
    if rest.len() < bit + 35 {
        return None;
    }
    let mut key = [0u8; 32];
    key.copy_from_slice(&rest[bit + 3..bit + 35]);
    Some(key)
}

/// Milestones 110–114. One boot: DNS-over-TLS to a pinned resolver,
/// a dial whose destination is that answer, one address card, one
/// port card, and a bind of the stored local address.
#[test]
fn milestones_110_through_114() {
    let (cert_der, key_der) = listener_identity();
    let dot_hits = Arc::new(AtomicUsize::new(0));
    let echo_hits = Arc::new(AtomicUsize::new(0));
    let dot_bg = Arc::clone(&dot_hits);
    let echo_bg = Arc::clone(&echo_hits);
    let dot_cert = cert_der.clone();
    let dot_key = key_der.clone();
    let echo_cert = cert_der.clone();
    let echo_key = key_der;
    let dot = std::thread::spawn(move || host_dot_serve(dot_cert, dot_key, dot_bg, None));
    let echo = std::thread::spawn(move || host_pinned_echo(4594, echo_cert, echo_key, echo_bg));
    let mut owned: Vec<(String, String)> = with_login(&[])
        .into_iter()
        .map(|(code, echo)| (code.to_string(), echo.to_string()))
        .collect();
    owned.extend(type_line("connect --putkey", "wrote"));
    owned.extend(type_line("net up", "10.0.2.15/24 via 10.0.2.2"));
    owned.extend(type_line("net dns 172.30.0.2 /bad", "ok"));
    owned.extend(type_line("net allow docs dns:4594 /k", "ok"));
    owned.extend(type_line("net resolve docs", "access denied"));
    owned.extend(type_line("net dns 172.30.0.2 /k", "ok"));
    owned.extend(type_line("net resolve docs", "172.30.0.2"));
    owned.extend(type_line("useradd eve", "Password: "));
    owned.extend([
        ("e".into(), "*".into()),
        ("v".into(), "*".into()),
        ("e".into(), "*".into()),
        ("ret".into(), "owner@galexy> ".into()),
        ("f2".into(), "[tty] 2".into()),
    ]);
    owned.extend(type_line("eve", "Password: "));
    owned.extend([
        ("e".into(), "*".into()),
        ("v".into(), "*".into()),
        ("e".into(), "*".into()),
        ("ret".into(), "eve@galexy> ".into()),
    ]);
    owned.extend(type_line("connect --resolve docs", "access denied"));
    owned.push(("f1".into(), "[tty] 1".into()));
    owned.extend(type_line("sec net dial docs:4594 connect", "ok"));
    owned.extend(type_line("sec net dial 172.30.0.2:4594 connect", "ok"));
    owned.extend(type_line("connect docs", "lane ok"));
    owned.push(("f2".into(), "[tty] 2".into()));
    owned.extend(type_line("connect docs", "lane ok"));
    owned.push(("f1".into(), "[tty] 1".into()));
    owned.extend(type_line("net addr 172.30.0.2 4594 /k", "ok"));
    owned.extend(type_line("connect 172.30.0.2", "lane ok"));
    owned.extend(type_line("connect 10.9.9.9", "access denied"));
    owned.push(("f2".into(), "[tty] 2".into()));
    owned.extend(type_line("connect 172.30.0.2", "lane ok"));
    owned.push(("f1".into(), "[tty] 1".into()));
    owned.extend(type_line("net port 4594 172.30.0.2", "ok"));
    owned.extend(type_line("connect 172.30.0.2:4594", "lane ok"));
    owned.extend(type_line("connect 172.30.0.2:9", "access denied"));
    owned.extend(type_line("net link", "10.0.2.15"));
    owned.extend(type_line("net addr 10.0.2.15 0 /k", "ok"));
    owned.extend(type_line("connect --bind 0.0.0.0", "access denied"));
    owned.extend(type_line(
        "connect --bind 10.0.2.15",
        "[net] bound 10.0.2.15",
    ));
    owned.push(("f2".into(), "[tty] 2".into()));
    owned.extend(type_line("connect --bind 10.0.2.15", "access denied"));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "[net] bound 10.0.2.15",
        Duration::from_millis(30),
        Duration::from_secs(300),
    );
    drop(dot);
    drop(echo);
    let pin = "a758b0f4e66caafe2efc3136f19126281107cd81384526e92e9cf153fda1e38f";
    assert!(
        !serial.contains("[PANIC]") && !serial.contains("double fault"),
        "kernel panicked; serial:\n{serial}"
    );
    assert!(
        !serial.contains(pin),
        "serial carried the resolver key; serial:\n{serial}"
    );
    assert!(
        !serial.contains("udp/53") && !serial.contains("port 53"),
        "plaintext DNS showed up; serial:\n{serial}"
    );
    assert!(
        serial.contains("[net] dot 172.30.0.2"),
        "the lookup did not print an answer; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[net] dot 10.0.2.2") && !serial.contains("[net] dial 10.0.2.2"),
        "the gateway was the destination; serial:\n{serial}"
    );
    assert_eq!(
        serial.matches("[net] bound 10.0.2.15").count(),
        1,
        "bind ran more than once; serial:\n{serial}"
    );
    assert!(
        serial.contains("rights=0x1"),
        "the read grant was not logged; serial:\n{serial}"
    );
    assert_eq!(
        dot_hits.load(Ordering::Relaxed),
        2,
        "DNS-over-TLS queries; serial:\n{serial}"
    );
    assert_eq!(
        echo_hits.load(Ordering::Relaxed),
        5,
        "peer handshakes; serial:\n{serial}"
    );
}

/// Milestones 115 and 116. Write on the port card accepts one inbound
/// connection that the runner forwarded. A seat without that card does
/// not complete the handshake, and a second listener receives nothing.
/// Read on a datagram card sends one payload to the stored peer. Write
/// does not send. Port 53 stays unused.
#[test]
fn milestones_115_and_116() {
    let peer = host_ipv4();
    let peer_text = format!("{}.{}.{}.{}", peer[0], peer[1], peer[2], peer[3]);
    let dgram_hits = Arc::new(AtomicUsize::new(0));
    let dns_hits = Arc::new(AtomicUsize::new(0));
    let dns_up = Arc::new(AtomicBool::new(false));
    let refused = Arc::new(AtomicUsize::new(0));
    let dgram_bg = Arc::clone(&dgram_hits);
    let dns_bg = Arc::clone(&dns_hits);
    let dns_flag = Arc::clone(&dns_up);
    let refused_bg = Arc::clone(&refused);
    let udp = std::thread::spawn(move || host_dgram_count(4597, b"card-datagram", dgram_bg, None));
    let dns =
        std::thread::spawn(move || host_dgram_count(53, b"card-datagram", dns_bg, Some(dns_flag)));
    let inbound = std::thread::spawn(move || host_listen_body(4596, b"outside-lane", refused_bg));
    let mut owned: Vec<(String, String)> = with_login(&[])
        .into_iter()
        .map(|(code, echo)| (code.to_string(), echo.to_string()))
        .collect();
    owned.extend(type_line("net up", "10.0.2.15/24 via 10.0.2.2"));
    owned.extend(type_line("net peer nope 0.0.0.0 9", "bad"));
    owned.extend(type_line("net peer nope 172.30.0.2 53", "bad"));
    owned.extend(type_line("net port 4596 10.0.2.15", "ok"));
    owned.extend(type_line("useradd eve", "Password: "));
    owned.extend([
        ("e".into(), "*".into()),
        ("v".into(), "*".into()),
        ("e".into(), "*".into()),
        ("ret".into(), "owner@galexy> ".into()),
        ("f2".into(), "[tty] 2".into()),
    ]);
    owned.extend(type_line("eve", "Password: "));
    owned.extend([
        ("e".into(), "*".into()),
        ("v".into(), "*".into()),
        ("e".into(), "*".into()),
        ("ret".into(), "eve@galexy> ".into()),
    ]);
    owned.extend(type_line("connect --listen 4596", "access denied"));
    owned.push(("f1".into(), "[tty] 1".into()));
    owned.extend(type_line("sec net listen *:4596 shell", "ok"));
    owned.extend(type_line("sec net listen *:4596 connect", "ok"));
    owned.extend(type_line("net listen 4596", "attached"));
    owned.push(("f2".into(), "[tty] 2".into()));
    owned.extend(type_line("connect --listen 4596", "held"));
    owned.push(("f1".into(), "[tty] 1".into()));
    owned.extend(type_line("net listen 4596", "outside-lane"));
    let peer_cmd = format!("net peer peer {peer_text} 4597");
    owned.extend(type_line(&peer_cmd, "ok"));
    owned.push(("f2".into(), "[tty] 2".into()));
    owned.extend(type_line("connect --send peer", "access denied"));
    owned.push(("f1".into(), "[tty] 1".into()));
    let send_rule = format!("sec net dial {peer_text}:4597 connect");
    owned.extend(type_line(&send_rule, "ok"));
    owned.push(("f2".into(), "[tty] 2".into()));
    owned.extend(type_line("connect --send peer", "sent"));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial = boot_and_type_fwd(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "sent",
        Duration::from_millis(30),
        Duration::from_secs(300),
        4596,
    );
    drop(udp);
    drop(dns);
    let _ = inbound.join();
    assert!(
        !serial.contains("[PANIC]") && !serial.contains("double fault"),
        "kernel panicked; serial:\n{serial}"
    );
    assert!(
        refused.load(Ordering::Relaxed) > 0,
        "the handshake completed before the write card; serial:\n{serial}"
    );
    assert!(
        serial.contains("[net] listen 4596"),
        "the gate did not open; serial:\n{serial}"
    );
    assert_eq!(
        serial.matches("outside-lane").count(),
        1,
        "the body was delivered more than once; serial:\n{serial}"
    );
    let attached = serial.find("attached").unwrap_or(usize::MAX);
    let held = serial.find("held").unwrap_or(0);
    let body = serial.find("outside-lane").unwrap_or(0);
    assert!(
        attached < held && held < body,
        "the lane arrived out of order; serial:\n{serial}"
    );
    assert!(
        !serial.contains("[net] dial 10.0.2.2"),
        "the gateway answered a dial; serial:\n{serial}"
    );
    assert_eq!(
        dgram_hits.load(Ordering::Relaxed),
        1,
        "the peer did not receive one datagram; serial:\n{serial}"
    );
    if dns_up.load(Ordering::Relaxed) {
        assert_eq!(
            dns_hits.load(Ordering::Relaxed),
            0,
            "a UDP/53 payload arrived; serial:\n{serial}"
        );
    }
    assert!(
        serial.contains(&format!("[net] dgram {peer_text} 4597")),
        "the stored peer was not the destination; serial:\n{serial}"
    );
    assert_eq!(
        serial.matches("[net] dgram").count(),
        1,
        "more than one card datagram was sent; serial:\n{serial}"
    );
    assert!(
        !serial.contains("udp/53") && !serial.contains("port 53"),
        "plaintext DNS showed up; serial:\n{serial}"
    );
}

fn host_ipv4() -> [u8; 4] {
    let text = std::fs::read_to_string("/proc/net/fib_trie").unwrap_or_default();
    let mut last = None;
    for line in text.lines() {
        let trimmed = line.trim().trim_start_matches("|--").trim();
        let head = trimmed.split(['/', ' ']).next().unwrap_or("");
        if let Some(ip) = parse_dotted(head) {
            last = Some(ip);
        }
        if trimmed.contains("host LOCAL") {
            if let Some(ip) = last {
                if ip[0] != 127 && !(ip[0] == 172 && ip[1] == 17) {
                    return ip;
                }
            }
        }
    }
    panic!("no host address in /proc/net/fib_trie");
}

fn parse_dotted(text: &str) -> Option<[u8; 4]> {
    let mut ip = [0u8; 4];
    let mut n = 0usize;
    for part in text.split('.') {
        if n == 4 || part.is_empty() || part.len() > 3 {
            return None;
        }
        ip[n] = part.parse::<u8>().ok()?;
        n += 1;
    }
    if n == 4 {
        Some(ip)
    } else {
        None
    }
}

/// The usual socket calls are the cards. Eve's `connect` asks. No
/// leaves the program up and opens nothing. Yes binds the stored
/// address, accepts on the stored port, dials `address:port`, sends
/// one datagram, and receives one reply from that peer. Port 53 is
/// refused. `setsockopt` is not accepted.
#[test]
fn socket_compat_cards() {
    let peer = host_ipv4();
    let peer_text = format!("{}.{}.{}.{}", peer[0], peer[1], peer[2], peer[3]);
    let (cert_der, key_der) = listener_identity();
    let echo_hits = Arc::new(AtomicUsize::new(0));
    let dgram_hits = Arc::new(AtomicUsize::new(0));
    let refused = Arc::new(AtomicUsize::new(0));
    let echo_bg = Arc::clone(&echo_hits);
    let dgram_bg = Arc::clone(&dgram_hits);
    let refused_bg = Arc::clone(&refused);
    let echo = std::thread::spawn(move || host_pinned_echo(4604, cert_der, key_der, echo_bg));
    let udp = std::thread::spawn(move || {
        host_dgram_reply(4602, b"card-datagram", b"card-back", dgram_bg)
    });
    let inbound = std::thread::spawn(move || {
        host_card_listen(
            4601,
            b"outside-lane",
            "still up",
            "[net] listen 4601",
            refused_bg,
            280,
        )
    });
    let mut owned: Vec<(String, String)> = with_login(&[])
        .into_iter()
        .map(|(code, echo)| (code.to_string(), echo.to_string()))
        .collect();
    owned.extend(type_line("connect --putkey", "wrote"));
    let addr = format!("net addr {peer_text} 4604 /k");
    owned.extend(type_line(&addr, "ok"));
    let port = format!("net port 4604 {peer_text}");
    owned.extend(type_line(&port, "ok"));
    owned.extend(type_line("net up", "10.0.2.15/24 via 10.0.2.2"));
    owned.extend(type_line("net link", "10.0.2.15"));
    owned.extend(type_line("net addr 10.0.2.15 0 /k", "ok"));
    owned.extend(type_line("net port 4601 10.0.2.15", "ok"));
    let peer_cmd = format!("net peer peer {peer_text} 4602");
    owned.extend(type_line(&peer_cmd, "ok"));
    let dns = format!("net peer nope {peer_text} 53");
    owned.extend(type_line(&dns, "bad"));
    owned.extend(type_line("useradd eve", "Password: "));
    owned.extend([
        ("e".into(), "*".into()),
        ("v".into(), "*".into()),
        ("e".into(), "*".into()),
        ("ret".into(), "owner@galexy> ".into()),
        ("f2".into(), "[tty] 2".into()),
    ]);
    owned.extend(type_line("eve", "Password: "));
    owned.extend([
        ("e".into(), "*".into()),
        ("v".into(), "*".into()),
        ("e".into(), "*".into()),
        ("ret".into(), "eve@galexy> ".into()),
    ]);
    owned.push(("f1".into(), "[tty] 1".into()));
    let dial_rule = format!("sec net dial {peer_text}:4604 connect");
    let dgram_rule = format!("sec net dial {peer_text}:4602 connect");
    owned.extend(type_line(&dial_rule, "ok"));
    owned.extend(type_line(&dgram_rule, "ok"));
    owned.extend(type_line("sec net listen *:4601 connect", "ok"));
    owned.push(("f2".into(), "[tty] 2".into()));
    let dial = format!("connect {peer_text}:4604");
    owned.extend(type_line(&dial, "lane ok"));
    owned.extend(type_line("connect --bind 10.0.2.15", "access denied"));
    owned.extend(type_line("connect --accept 10.0.2.15:4601", "outside-lane"));
    owned.extend(type_line("connect --send peer", "sent"));
    owned.extend(type_line("connect --recv peer", "card-back"));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial = boot_and_type_fwd(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "card-back",
        Duration::from_millis(30),
        Duration::from_secs(420),
        4601,
    );
    drop(echo);
    drop(udp);
    let _ = inbound.join();
    assert!(
        !serial.contains("[PANIC]") && !serial.contains("double fault"),
        "kernel panicked; serial:\n{serial}"
    );
    assert!(
        !serial.contains("nodelay"),
        "setsockopt was accepted; serial:\n{serial}"
    );
    assert!(
        !serial.contains("udp/53") && !serial.contains("port 53"),
        "port 53 was used; serial:\n{serial}"
    );
    assert!(
        serial.contains("still up"),
        "no must leave the program up; serial:\n{serial}"
    );
    assert!(
        !serial.contains("task 'connect' killed"),
        "a no must not kill the program; serial:\n{serial}"
    );
    assert!(
        refused.load(Ordering::Relaxed) > 0,
        "the handshake completed before the listen card; serial:\n{serial}"
    );
    assert_eq!(
        echo_hits.load(Ordering::Relaxed),
        1,
        "only the accepted address:port dial opens TCP; serial:\n{serial}"
    );
    assert_eq!(
        serial.matches("[net] bound 10.0.2.15").count(),
        2,
        "bind should run for the yes and for accept; serial:\n{serial}"
    );
    assert!(
        serial.contains("[net] listen 4601"),
        "listen did not open the gate; serial:\n{serial}"
    );
    assert_eq!(
        serial.matches("outside-lane").count(),
        1,
        "the inbound body should arrive once; serial:\n{serial}"
    );
    assert!(
        serial.contains(&format!("[net] dgram {peer_text} 4602")),
        "the datagram was not sent; serial:\n{serial}"
    );
    assert!(
        serial.contains(&format!("[net] dgram in {peer_text} 4602")),
        "the datagram was not received; serial:\n{serial}"
    );
    assert!(
        dgram_hits.load(Ordering::Relaxed) >= 1,
        "the peer did not see the datagram; serial:\n{serial}"
    );
    assert!(
        serial.contains("access denied"),
        "a bind from a non-admin seat was allowed; serial:\n{serial}"
    );
}

/// Python `socket` calls the same cards. No is `OSError`. Yes binds,
/// dials an address and a port, sends, receives, and listens.
#[test]
fn python_socket_cards() {
    if env!("GALEXY_HAVE_PYTHON") != "1" {
        eprintln!("python_socket_cards: skipped (no python ELF)");
        return;
    }
    let peer = host_ipv4();
    let peer_text = format!("{}.{}.{}.{}", peer[0], peer[1], peer[2], peer[3]);
    let (cert_der, key_der) = listener_identity();
    let echo_hits = Arc::new(AtomicUsize::new(0));
    let dgram_hits = Arc::new(AtomicUsize::new(0));
    let refused = Arc::new(AtomicUsize::new(0));
    let echo_bg = Arc::clone(&echo_hits);
    let dgram_bg = Arc::clone(&dgram_hits);
    let refused_bg = Arc::clone(&refused);
    let echo = std::thread::spawn(move || host_pinned_echo(4607, cert_der, key_der, echo_bg));
    let udp = std::thread::spawn(move || {
        host_dgram_reply(4606, b"card-datagram", b"card-back", dgram_bg)
    });
    let inbound = std::thread::spawn(move || {
        host_card_listen(
            4605,
            b"py-body",
            "OSError",
            "[net] listen 4605",
            refused_bg,
            800,
        )
    });
    let mut owned: Vec<(String, String)> = with_login(&[])
        .into_iter()
        .map(|(code, echo)| (code.to_string(), echo.to_string()))
        .collect();
    owned.extend(type_line("connect --putkey", "wrote"));
    let addr = format!("net addr {peer_text} 4607 /k");
    owned.extend(type_line(&addr, "ok"));
    let port = format!("net port 4607 {peer_text}");
    owned.extend(type_line(&port, "ok"));
    owned.extend(type_line("net up", "10.0.2.15/24 via 10.0.2.2"));
    owned.extend(type_line("net link", "10.0.2.15"));
    owned.extend(type_line("net addr 10.0.2.15 0 /k", "ok"));
    owned.extend(type_line("net port 4605 10.0.2.15", "ok"));
    let peer_cmd = format!("net peer peer {peer_text} 4606");
    owned.extend(type_line(&peer_cmd, "ok"));
    owned.extend(type_line("useradd eve", "Password: "));
    owned.extend([
        ("e".into(), "*".into()),
        ("v".into(), "*".into()),
        ("e".into(), "*".into()),
        ("ret".into(), "owner@galexy> ".into()),
        ("f2".into(), "[tty] 2".into()),
    ]);
    owned.extend(type_line("eve", "Password: "));
    owned.extend([
        ("e".into(), "*".into()),
        ("v".into(), "*".into()),
        ("e".into(), "*".into()),
        ("ret".into(), "eve@galexy> ".into()),
    ]);
    owned.extend(type_line(
        "echo import socket; print(socket.bind(\"10.0.2.15\")) > deny.py",
        "eve@galexy>",
    ));
    owned.extend(type_line("python deny.py", "OSError"));
    let dial = format!("echo import socket; print(socket.connect(\"{peer_text}:4607\")) > dial.py");
    owned.extend(type_line(&dial, "eve@galexy>"));
    owned.push(("f1".into(), "[tty] 1".into()));
    let dial_rule = format!("sec net dial {peer_text}:4607 /eve@dial.py");
    owned.extend(type_line(&dial_rule, "ok"));
    owned.push(("f2".into(), "[tty] 2".into()));
    owned.extend(type_line("python dial.py", "lane ok"));
    owned.extend(type_line(
        "echo import socket; print(socket.send(\"peer\",\"card-datagram\")) > send.py",
        "eve@galexy>",
    ));
    owned.push(("f1".into(), "[tty] 1".into()));
    let send_rule = format!("sec net dial {peer_text}:4606 /eve@send.py");
    owned.extend(type_line(&send_rule, "ok"));
    owned.push(("f2".into(), "[tty] 2".into()));
    owned.extend(type_line("python send.py", "ok"));
    owned.extend(type_line(
        "echo import socket; print(socket.recv(\"peer\")) > recv.py",
        "eve@galexy>",
    ));
    owned.push(("f1".into(), "[tty] 1".into()));
    let recv_rule = format!("sec net dial {peer_text}:4606 /eve@recv.py");
    owned.extend(type_line(&recv_rule, "ok"));
    owned.push(("f2".into(), "[tty] 2".into()));
    owned.extend(type_line("python recv.py", "card-back"));
    owned.extend(type_line(
        "echo import socket;a=socket.listen;print(a(\"4605\"));print(a(\"4605\")) > a",
        "eve@galexy>",
    ));
    owned.push(("f1".into(), "[tty] 1".into()));
    owned.extend(type_line("sec net listen *:4605 /eve@a", "ok"));
    owned.push(("f2".into(), "[tty] 2".into()));
    owned.extend(type_line("python a", "attached"));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial = boot_and_type_fwd(
        &image("galexy-os-python"),
        &keys,
        "[boot] main loop ready",
        "py-body",
        Duration::from_millis(30),
        Duration::from_secs(900),
        4605,
    );
    drop(echo);
    drop(udp);
    let _ = inbound.join();
    assert!(
        !serial.contains("[PANIC]") && !serial.contains("double fault"),
        "kernel panicked; serial:\n{serial}"
    );
    assert!(
        serial.contains("OSError"),
        "a denied bind was not OSError; serial:\n{serial}"
    );
    assert!(
        !serial.contains("task 'python' killed"),
        "a no must not kill the interpreter; serial:\n{serial}"
    );
    assert!(
        refused.load(Ordering::Relaxed) > 0,
        "the handshake completed before the listen card; serial:\n{serial}"
    );
    assert_eq!(
        echo_hits.load(Ordering::Relaxed),
        1,
        "only the granted connect opens TCP; serial:\n{serial}"
    );
    assert!(
        serial.contains("[net] bound 10.0.2.15"),
        "bind did not run; serial:\n{serial}"
    );
    assert!(
        serial.contains("[net] listen 4605"),
        "listen did not open the gate; serial:\n{serial}"
    );
    assert!(
        serial.contains("py-body"),
        "the inbound body did not arrive; serial:\n{serial}"
    );
    assert!(
        serial.contains(&format!("[net] dgram {peer_text} 4606")),
        "the datagram was not sent; serial:\n{serial}"
    );
    assert!(
        serial.contains(&format!("[net] dgram in {peer_text} 4606")),
        "the datagram was not received; serial:\n{serial}"
    );
    assert!(
        dgram_hits.load(Ordering::Relaxed) >= 1,
        "the peer did not see the datagram; serial:\n{serial}"
    );
}

fn host_dgram_count(
    port: u16,
    needle: &[u8],
    hits: Arc<AtomicUsize>,
    bound: Option<Arc<AtomicBool>>,
) {
    let Ok(sock) = std::net::UdpSocket::bind(("0.0.0.0", port)) else {
        return;
    };
    if let Some(flag) = bound {
        flag.store(true, Ordering::Relaxed);
    }
    let _ = sock.set_read_timeout(Some(Duration::from_millis(200)));
    let mut buf = [0u8; 256];
    let deadline = std::time::Instant::now() + Duration::from_secs(280);
    while std::time::Instant::now() < deadline {
        if let Ok((n, _)) = sock.recv_from(&mut buf) {
            if buf[..n].windows(needle.len()).any(|w| w == needle) {
                hits.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

fn tls_body(port: u16, body: &[u8], budget: Duration) -> bool {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let verifier = Arc::new(HostPin {
        pin: listener_pin(),
        provider: provider.clone(),
    });
    let config = Arc::new(
        rustls::ClientConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])
            .expect("tls 1.3")
            .dangerous()
            .with_custom_certificate_verifier(verifier)
            .with_no_client_auth(),
    );
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut sock) = std::net::TcpStream::connect_timeout(&addr, budget) else {
        return false;
    };
    let _ = sock.set_read_timeout(Some(budget));
    let _ = sock.set_write_timeout(Some(budget));
    let name = rustls::pki_types::ServerName::try_from("echo").expect("server name");
    let Ok(mut conn) = rustls::ClientConnection::new(config, name) else {
        return false;
    };
    let mut tls = rustls::Stream::new(&mut conn, &mut sock);
    tls.write_all(body).is_ok() && !conn.is_handshaking()
}

fn host_listen_body(port: u16, body: &'static [u8], refused: Arc<AtomicUsize>) {
    let deadline = std::time::Instant::now() + Duration::from_secs(240);
    while std::time::Instant::now() < deadline && !serial_fwd_contains("still up") {
        std::thread::sleep(Duration::from_millis(20));
    }
    // Slirp accepts the host TCP connection before the guest does. The
    // proof is the TLS handshake, which needs the listen card.
    if !serial_fwd_contains("[net] listen") && !tls_body(port, body, Duration::from_millis(800)) {
        refused.fetch_add(1, Ordering::Relaxed);
    }
    while std::time::Instant::now() < deadline && !serial_fwd_contains("held") {
        std::thread::sleep(Duration::from_millis(50));
    }
    if !serial_fwd_contains("held") {
        return;
    }
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let verifier = Arc::new(HostPin {
        pin: listener_pin(),
        provider: provider.clone(),
    });
    let config = Arc::new(
        rustls::ClientConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])
            .expect("tls 1.3")
            .dangerous()
            .with_custom_certificate_verifier(verifier)
            .with_no_client_auth(),
    );
    let mut sock = loop {
        if std::time::Instant::now() > deadline {
            return;
        }
        match std::net::TcpStream::connect_timeout(
            &std::net::SocketAddr::from(([127, 0, 0, 1], port)),
            Duration::from_secs(2),
        ) {
            Ok(sock) => break sock,
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    };
    let _ = sock.set_read_timeout(Some(Duration::from_secs(60)));
    let _ = sock.set_write_timeout(Some(Duration::from_secs(30)));
    let name = rustls::pki_types::ServerName::try_from("echo").expect("server name");
    let mut conn = rustls::ClientConnection::new(config, name).expect("tls client");
    {
        let mut tls = rustls::Stream::new(&mut conn, &mut sock);
        let _ = tls.write_all(body);
    }
    conn.send_close_notify();
    while conn.wants_write() {
        let _ = conn.write_tls(&mut sock);
    }
}

/// Count one datagram, then keep replying to its source so a later
/// receive on the card can take a copy. Port 53 is not this socket.
fn host_dgram_reply(port: u16, needle: &[u8], reply: &[u8], hits: Arc<AtomicUsize>) {
    let Ok(sock) = std::net::UdpSocket::bind(("0.0.0.0", port)) else {
        return;
    };
    let _ = sock.set_read_timeout(Some(Duration::from_millis(200)));
    let mut buf = [0u8; 256];
    let mut src = None;
    let deadline = std::time::Instant::now() + Duration::from_secs(400);
    while std::time::Instant::now() < deadline {
        if let Ok((n, from)) = sock.recv_from(&mut buf) {
            if buf[..n].windows(needle.len()).any(|w| w == needle) {
                hits.fetch_add(1, Ordering::Relaxed);
                src = Some(from);
            }
        }
        if let Some(from) = src {
            let _ = sock.send_to(reply, from);
        }
    }
}

/// One TLS probe before `ready` must fail. After `ready`, write `body`.
fn host_card_listen(
    port: u16,
    body: &'static [u8],
    early: &str,
    ready: &str,
    refused: Arc<AtomicUsize>,
    secs: u64,
) {
    let deadline = std::time::Instant::now() + Duration::from_secs(secs);
    while std::time::Instant::now() < deadline && !serial_fwd_contains(early) {
        std::thread::sleep(Duration::from_millis(20));
    }
    if !serial_fwd_contains(ready) && !tls_body(port, body, Duration::from_millis(800)) {
        refused.fetch_add(1, Ordering::Relaxed);
    }
    while std::time::Instant::now() < deadline && !serial_fwd_contains(ready) {
        std::thread::sleep(Duration::from_millis(50));
    }
    if !serial_fwd_contains(ready) {
        return;
    }
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let verifier = Arc::new(HostPin {
        pin: listener_pin(),
        provider: provider.clone(),
    });
    let config = Arc::new(
        rustls::ClientConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])
            .expect("tls 1.3")
            .dangerous()
            .with_custom_certificate_verifier(verifier)
            .with_no_client_auth(),
    );
    let mut sock = loop {
        if std::time::Instant::now() > deadline {
            return;
        }
        match std::net::TcpStream::connect_timeout(
            &std::net::SocketAddr::from(([127, 0, 0, 1], port)),
            Duration::from_secs(2),
        ) {
            Ok(sock) => break sock,
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    };
    let _ = sock.set_read_timeout(Some(Duration::from_secs(60)));
    let _ = sock.set_write_timeout(Some(Duration::from_secs(30)));
    let name = rustls::pki_types::ServerName::try_from("echo").expect("server name");
    let mut conn = rustls::ClientConnection::new(config, name).expect("tls client");
    {
        let mut tls = rustls::Stream::new(&mut conn, &mut sock);
        let _ = tls.write_all(body);
    }
    conn.send_close_notify();
    while conn.wants_write() {
        let _ = conn.write_tls(&mut sock);
    }
}

fn listener_identity() -> (Vec<u8>, Vec<u8>) {
    (
        include_bytes!("../../userspace/net/src/listener_cert.der").to_vec(),
        include_bytes!("../../userspace/net/src/listener_key.der").to_vec(),
    )
}

fn host_echo_cert() -> (Vec<u8>, Vec<u8>, String) {
    let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ED25519).expect("ed25519 key");
    let params = rcgen::CertificateParams::new(vec!["echo".into()]).expect("cert params");
    let cert = params.self_signed(&key).expect("self sign");
    let der = cert.der().to_vec();
    let pin = ed25519_pin(&der);
    let key_der = key.serialize_der();
    (der, key_der, pin)
}

/// A `sec` rule on `connect` dials the names and the address. `dial`
/// has no rule, so it is refused and stays up. Listen stays refused.
#[test]
fn outbound_card_dials_two_names() {
    let alpha = std::thread::spawn(|| host_http_serve(4610, b"alpha-body"));
    let beta = std::thread::spawn(|| host_http_serve(4611, b"beta-body"));
    let mut owned: Vec<(String, String)> = with_login(&[])
        .into_iter()
        .map(|(code, echo)| (code.to_string(), echo.to_string()))
        .collect();
    owned.extend(type_line("net up", "10.0.2.15/24 via 10.0.2.2"));
    owned.extend(type_line("net allow alpha 10.0.2.2:4610", "ok"));
    owned.extend(type_line("net allow img.alpha 10.0.2.2:4610", "ok"));
    owned.extend(type_line("net allow beta 10.0.2.2:4611", "ok"));
    owned.extend(type_line("net allow echo 10.0.2.2:4612", "ok"));
    owned.extend(type_line("sec net dial alpha:4610 connect", "ok"));
    owned.extend(type_line("sec net dial *.alpha:4610 connect", "ok"));
    owned.extend(type_line("sec net dial beta:4611 connect", "ok"));
    owned.extend(type_line("sec net dial 10.0.2.2:4610 connect", "ok"));
    owned.extend(type_line("useradd eve", "Password: "));
    owned.extend([
        ("e".to_string(), "*".to_string()),
        ("v".to_string(), "*".to_string()),
        ("e".to_string(), "*".to_string()),
        ("ret".to_string(), "owner@galexy> ".to_string()),
    ]);
    owned.extend([("f2".to_string(), "[tty] 2".to_string())]);
    owned.extend(type_line("eve", "Password: "));
    owned.extend([
        ("e".to_string(), "*".to_string()),
        ("v".to_string(), "*".to_string()),
        ("e".to_string(), "*".to_string()),
        ("ret".to_string(), "eve@galexy> ".to_string()),
    ]);
    owned.extend(type_line("connect --http alpha", "alpha-body"));
    owned.extend(type_line("connect --http img.alpha", "alpha-body"));
    owned.extend(type_line("connect --http beta", "beta-body"));
    owned.extend(type_line("connect --http 10.0.2.2:4610", "alpha-body"));
    owned.extend(type_line("connect --listen 4613", "access denied"));
    owned.extend(type_line("dial echo", "still up"));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "still up",
        Duration::from_millis(30),
        Duration::from_secs(300),
    );
    drop(alpha);
    drop(beta);
    assert!(
        !serial.contains("[PANIC]") && !serial.contains("double fault"),
        "kernel panicked; serial:\n{serial}"
    );
    let eve = serial.find("eve@galexy>").expect("eve never logged in");
    let after = &serial[eve..];
    assert!(
        after.contains("access denied"),
        "dial without a rule was allowed; serial:\n{serial}"
    );
    assert!(
        after.matches("alpha-body").count() >= 3 && after.contains("beta-body"),
        "both names, the subdomain, and the address must return a body; serial:\n{serial}"
    );
    assert!(
        !after.contains("attached"),
        "a dial rule accepted a listen; serial:\n{serial}"
    );
    assert!(
        after.contains("still up"),
        "a refused listen and a no must leave the program up; serial:\n{serial}"
    );
}

fn ed25519_pin(der: &[u8]) -> String {
    let oid = [0x06, 0x03, 0x2b, 0x65, 0x70];
    let pos = der
        .windows(oid.len())
        .position(|w| w == oid)
        .expect("ed25519 oid");
    let rest = &der[pos + oid.len()..];
    let bit = rest
        .windows(3)
        .position(|w| w == [0x03, 0x21, 0x00])
        .expect("ed25519 bit string");
    rest[bit + 3..bit + 35]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn host_http_serve(port: u16, marker: &'static [u8]) {
    let listener = std::net::TcpListener::bind(("0.0.0.0", port)).expect("bind http");
    listener.set_nonblocking(true).expect("http nonblocking");
    let deadline = std::time::Instant::now() + Duration::from_secs(400);
    let mut response = b"HTTP/1.0 200 OK\r\nContent-Length: ".to_vec();
    response.extend_from_slice(marker.len().to_string().as_bytes());
    response.extend_from_slice(b"\r\n\r\n");
    response.extend_from_slice(marker);
    while std::time::Instant::now() < deadline {
        let Ok((mut sock, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        let _ = sock.set_nonblocking(false);
        let _ = sock.set_read_timeout(Some(Duration::from_secs(8)));
        let _ = sock.set_write_timeout(Some(Duration::from_secs(8)));
        let mut got = Vec::new();
        let mut buf = [0u8; 256];
        while !got.windows(4).any(|w| w == b"\r\n\r\n") && got.len() < 1024 {
            match sock.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => got.extend_from_slice(&buf[..n]),
            }
        }
        let _ = sock.write_all(&response);
        let _ = sock.shutdown(std::net::Shutdown::Both);
    }
}

fn host_echo_serve(port: u16, cert_der: Vec<u8>, key_der: Vec<u8>, hits: Arc<AtomicUsize>) {
    let cert = rustls::pki_types::CertificateDer::from(cert_der);
    let key = rustls::pki_types::PrivateKeyDer::try_from(key_der).expect("key der");
    let provider = rustls::crypto::ring::default_provider();
    let config = Arc::new(
        rustls::ServerConfig::builder_with_provider(provider.into())
            .with_protocol_versions(&[&rustls::version::TLS13])
            .expect("tls 1.3")
            .with_no_client_auth()
            .with_single_cert(vec![cert], key)
            .expect("server config"),
    );
    let listener = std::net::TcpListener::bind(("0.0.0.0", port)).expect("bind echo");
    listener.set_nonblocking(true).expect("echo nonblocking");
    let deadline = std::time::Instant::now() + Duration::from_secs(400);
    while std::time::Instant::now() < deadline {
        let Ok((mut sock, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        hits.fetch_add(1, Ordering::Relaxed);
        let _ = sock.set_nonblocking(false);
        let _ = sock.set_read_timeout(Some(Duration::from_secs(8)));
        let _ = sock.set_write_timeout(Some(Duration::from_secs(8)));
        let mut conn = rustls::ServerConnection::new(Arc::clone(&config)).expect("tls");
        {
            let mut tls = rustls::Stream::new(&mut conn, &mut sock);
            let _ = tls.write_all(b"lane ok");
        }
        conn.send_close_notify();
        while conn.wants_write() {
            let _ = conn.write_tls(&mut sock);
        }
        let _ = sock.shutdown(std::net::Shutdown::Both);
    }
}

fn host_pinned_echo(port: u16, cert_der: Vec<u8>, key_der: Vec<u8>, hits: Arc<AtomicUsize>) {
    let config = tls_server(cert_der, key_der);
    let listener = std::net::TcpListener::bind(("0.0.0.0", port)).expect("bind echo");
    listener.set_nonblocking(true).expect("echo nonblocking");
    let deadline = std::time::Instant::now() + Duration::from_secs(400);
    while std::time::Instant::now() < deadline {
        let Ok((mut sock, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        let _ = sock.set_nonblocking(false);
        let _ = sock.set_read_timeout(Some(Duration::from_secs(8)));
        let _ = sock.set_write_timeout(Some(Duration::from_secs(8)));
        let mut conn = rustls::ServerConnection::new(Arc::clone(&config)).expect("tls");
        {
            let mut tls = rustls::Stream::new(&mut conn, &mut sock);
            if tls.write_all(b"lane ok").is_ok() {
                hits.fetch_add(1, Ordering::Relaxed);
            }
        }
        conn.send_close_notify();
        while conn.wants_write() {
            let _ = conn.write_tls(&mut sock);
        }
        let _ = sock.shutdown(std::net::Shutdown::Both);
    }
}

fn host_dot_serve(
    cert_der: Vec<u8>,
    key_der: Vec<u8>,
    hits: Arc<AtomicUsize>,
    query_out: Option<Arc<Mutex<Vec<u8>>>>,
) {
    host_dot_serve_answer(
        cert_der,
        key_der,
        hits,
        query_out,
        [172, 30, 0, 2],
        "0.0.0.0",
        853,
    );
}

fn host_dot_serve_answer(
    cert_der: Vec<u8>,
    key_der: Vec<u8>,
    hits: Arc<AtomicUsize>,
    query_out: Option<Arc<Mutex<Vec<u8>>>>,
    addr: [u8; 4],
    bind_ip: &'static str,
    port: u16,
) {
    let config = tls_server(cert_der, key_der);
    let listener = std::net::TcpListener::bind((bind_ip, port)).expect("bind dot");
    listener.set_nonblocking(true).expect("dot nonblocking");
    let deadline = std::time::Instant::now() + Duration::from_secs(400);
    while std::time::Instant::now() < deadline {
        let Ok((mut sock, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        let _ = sock.set_nonblocking(false);
        let _ = sock.set_read_timeout(Some(Duration::from_secs(8)));
        let _ = sock.set_write_timeout(Some(Duration::from_secs(8)));
        let mut conn = rustls::ServerConnection::new(Arc::clone(&config)).expect("tls");
        let mut tls = rustls::Stream::new(&mut conn, &mut sock);
        let mut len_buf = [0u8; 2];
        if tls.read_exact(&mut len_buf).is_err() {
            continue;
        }
        let n = u16::from_be_bytes(len_buf) as usize;
        if n > 512 {
            continue;
        }
        let mut query = vec![0u8; n];
        if tls.read_exact(&mut query).is_err() {
            continue;
        }
        hits.fetch_add(1, Ordering::Relaxed);
        if let Some(slot) = &query_out {
            if let Ok(mut saved) = slot.lock() {
                saved.clear();
                saved.extend_from_slice(&query);
            }
        }
        let answer = dns_a_response(&query, addr);
        let _ = tls.write_all(&answer);
    }
}

fn tls_server(cert_der: Vec<u8>, key_der: Vec<u8>) -> Arc<rustls::ServerConfig> {
    let cert = rustls::pki_types::CertificateDer::from(cert_der);
    let key = rustls::pki_types::PrivateKeyDer::try_from(key_der).expect("key der");
    let provider = rustls::crypto::ring::default_provider();
    Arc::new(
        rustls::ServerConfig::builder_with_provider(provider.into())
            .with_protocol_versions(&[&rustls::version::TLS13])
            .expect("tls 1.3")
            .with_no_client_auth()
            .with_single_cert(vec![cert], key)
            .expect("server config"),
    )
}

fn dns_a_response(query: &[u8], answer: [u8; 4]) -> Vec<u8> {
    let mut msg = Vec::new();
    let id = if query.len() >= 2 {
        [query[0], query[1]]
    } else {
        [0, 1]
    };
    msg.extend_from_slice(&id);
    msg.extend_from_slice(&0x8180u16.to_be_bytes());
    msg.extend_from_slice(&1u16.to_be_bytes());
    msg.extend_from_slice(&1u16.to_be_bytes());
    msg.extend_from_slice(&[0, 0, 0, 0]);
    let qend = query.len().min(if query.len() > 12 {
        query.len() - 4
    } else {
        12
    });
    if query.len() > 12 {
        msg.extend_from_slice(&query[12..]);
    } else {
        msg.extend_from_slice(&[0, 0, 1, 0, 1]);
    }
    let _ = qend;
    msg.extend_from_slice(&[0xc0, 0x0c]);
    msg.extend_from_slice(&1u16.to_be_bytes());
    msg.extend_from_slice(&1u16.to_be_bytes());
    msg.extend_from_slice(&60u32.to_be_bytes());
    msg.extend_from_slice(&4u16.to_be_bytes());
    msg.extend_from_slice(&answer);
    let mut wire = Vec::new();
    wire.extend_from_slice(&(msg.len() as u16).to_be_bytes());
    wire.extend_from_slice(&msg);
    wire
}

/// One session from the host reads a file. The `ssh` name is the
/// listen port. `ssh user@address:port` dials that peer when a `sec`
/// rule names `ssh-open`. The password is the peer account's, which
/// is the seat password. A refused algorithm fails. Init installs the
/// listen rule. The listener does not print `ssh: wait`.
#[test]
fn milestone_117_ssh_reads_a_file() {
    let guest_port = 4598u16;
    let host_port = 14598u16;
    let stop = Arc::new(AtomicBool::new(false));
    let stop_bg = Arc::clone(&stop);
    let file = Arc::new(Mutex::new(Vec::new()));
    let file_bg = Arc::clone(&file);
    let bad = Arc::new(AtomicBool::new(false));
    let bad_bg = Arc::clone(&bad);
    let note = Arc::new(Mutex::new(String::new()));
    let note_bg = Arc::clone(&note);
    let server = std::thread::spawn(move || host_ssh_server(guest_port, stop_bg));
    let client = std::thread::spawn(move || host_ssh_exchange(host_port, file_bg, bad_bg, note_bg));
    let pin = listener_pin();
    let mut pin_hex = String::new();
    for byte in pin {
        pin_hex.push_str(&format!("{byte:02x}"));
    }
    let mut owned: Vec<(String, String)> = with_login(&[])
        .into_iter()
        .map(|(code, echo)| (code.to_string(), echo.to_string()))
        .collect();
    owned.extend(type_line("echo hi > note", "owner@galexy> "));
    owned.extend(type_line("net up", "10.0.2.15/24 via 10.0.2.2"));
    owned.extend(type_line("net allow ssh 10.0.2.2:4598", "ok"));
    owned.extend(type_line("sec net dial 10.0.2.2:4598 ssh-open", "ok"));
    owned.extend(type_line("echo hold", "ssh: file"));
    owned.extend(type_line(
        "ssh owner@10.0.2.2:4598",
        "Are you sure you want to continue connecting (yes/no)? ",
    ));
    owned.extend(type_line("yes", "Password: "));
    owned.extend(masked_word("testpass"));
    owned.push(("ret".into(), "ssh: session".into()));
    owned.extend(type_line("echo done", "ssh: refused"));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial = boot_and_type_ssh(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "ssh: refused",
        Duration::from_millis(30),
        Duration::from_secs(360),
        host_port,
        guest_port,
    );
    stop.store(true, Ordering::Relaxed);
    let _ = client.join();
    let _ = server.join();
    let secret = galexy_ssh::HOST_SECRET;
    let mut secret_hex = String::new();
    for byte in secret {
        secret_hex.push_str(&format!("{byte:02x}"));
    }
    assert!(
        !serial.contains("[PANIC]") && !serial.contains("double fault"),
        "kernel panicked; serial:\n{serial}"
    );
    assert!(
        serial.contains("ssh: attached"),
        "the listen rule did not attach; serial:\n{serial}"
    );
    let got = file.lock().unwrap().clone();
    assert_eq!(
        got,
        b"hi\n",
        "sftp read; note={}; serial:\n{serial}",
        note.lock().unwrap()
    );
    assert!(
        serial.contains("ssh: session"),
        "the local client did not open a session; serial:\n{serial}"
    );
    assert!(
        serial.contains("name=10.0.2.2:4598"),
        "the client dialed a stored name; serial:\n{serial}"
    );
    assert!(
        !serial.contains("ssh: wait"),
        "the listener printed ssh: wait; serial:\n{serial}"
    );
    assert!(
        bad.load(Ordering::Relaxed),
        "a refused algorithm was accepted; note={}; serial:\n{serial}",
        note.lock().unwrap()
    );
    assert!(
        !serial.contains("testpass") && !serial.contains(&secret_hex),
        "serial carried a secret; serial:\n{serial}"
    );
}

fn serial_ssh_contains(needle: &str) -> bool {
    let Ok(rd) = std::fs::read_dir(std::env::temp_dir()) else {
        return false;
    };
    let prefix = format!("galexy-serial-typing_ssh-{}", std::process::id());
    for ent in rd.flatten() {
        let name = ent.file_name().to_string_lossy().into_owned();
        if !name.starts_with(&prefix) || !name.ends_with(".log") {
            continue;
        }
        if std::fs::read_to_string(ent.path())
            .map(|text| text.contains(needle))
            .unwrap_or(false)
        {
            return true;
        }
    }
    false
}

fn host_ssh_server(port: u16, stop: Arc<AtomicBool>) {
    let (cert_der, key_der) = listener_identity();
    let config = tls_server(cert_der, key_der);
    let listener = std::net::TcpListener::bind(("0.0.0.0", port)).expect("ssh peer");
    listener.set_nonblocking(true).expect("ssh peer");
    let host = galexy_ssh::HostKey::shipped();
    while !stop.load(Ordering::Relaxed) {
        let Ok((mut sock, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(40));
            continue;
        };
        let _ = sock.set_nonblocking(false);
        let _ = sock.set_read_timeout(Some(Duration::from_secs(60)));
        let _ = sock.set_write_timeout(Some(Duration::from_secs(60)));
        let mut conn = rustls::ServerConnection::new(Arc::clone(&config)).expect("tls");
        {
            let mut tls = rustls::Stream::new(&mut conn, &mut sock);
            let mut session = match galexy_ssh::Session::server(&mut tls, &host) {
                Ok(session) => session,
                Err(_) => continue,
            };
            let pass = [b't', b'e', b's', b't', b'p', b'a', b's', b's'];
            let _ = session.accept_password(|user, password| user == "owner" && password == pass);
        }
        while conn.wants_write() {
            let _ = conn.write_tls(&mut sock);
        }
    }
}

fn host_ssh_exchange(
    host_port: u16,
    file: Arc<Mutex<Vec<u8>>>,
    bad: Arc<AtomicBool>,
    note: Arc<Mutex<String>>,
) {
    let deadline = std::time::Instant::now() + Duration::from_secs(340);
    while std::time::Instant::now() < deadline && !serial_ssh_contains("\nhold\n") {
        std::thread::sleep(Duration::from_millis(50));
    }
    match host_sftp_read(host_port) {
        Ok(bytes) => *file.lock().unwrap() = bytes,
        Err(err) => *note.lock().unwrap() = err,
    }
    while std::time::Instant::now() < deadline && !serial_ssh_contains("ssh: session") {
        std::thread::sleep(Duration::from_millis(50));
    }
    if host_refused_kex(host_port) {
        bad.store(true, Ordering::Relaxed);
    } else {
        let mut slot = note.lock().unwrap();
        if slot.is_empty() {
            *slot = "refused kex was accepted".into();
        }
    }
}

fn masked_word(word: &str) -> Vec<(String, String)> {
    word.chars()
        .map(|ch| {
            let (code, _) = keystroke(ch);
            (code, "*".to_string())
        })
        .collect()
}

fn host_sftp_read(port: u16) -> Result<Vec<u8>, String> {
    let mut sock = ssh_connect(port)?;
    let mut conn = ssh_tls_conn()?;
    let mut tls = rustls::Stream::new(&mut conn, &mut sock);
    let mut session =
        galexy_ssh::Session::client(&mut tls).map_err(|err| format!("handshake {err:?}"))?;
    let mut password = b"testpass".to_vec();
    session
        .login("owner", &mut password)
        .map_err(|err| format!("login {err:?}"))?;
    session
        .sftp_read("note")
        .map_err(|err| format!("sftp {err:?}"))
}

fn host_refused_kex(port: u16) -> bool {
    let Ok(mut sock) = ssh_connect(port) else {
        return false;
    };
    let Ok(mut conn) = ssh_tls_conn() else {
        return false;
    };
    let mut tls = rustls::Stream::new(&mut conn, &mut sock);
    galexy_ssh::Session::client_offering(&mut tls, "diffie-hellman-group14-sha1").is_err()
}

fn ssh_connect(port: u16) -> Result<std::net::TcpStream, String> {
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        if std::time::Instant::now() > deadline {
            return Err("connect".into());
        }
        match std::net::TcpStream::connect_timeout(
            &std::net::SocketAddr::from(([127, 0, 0, 1], port)),
            Duration::from_secs(2),
        ) {
            Ok(sock) => {
                let _ = sock.set_read_timeout(Some(Duration::from_secs(60)));
                let _ = sock.set_write_timeout(Some(Duration::from_secs(60)));
                return Ok(sock);
            }
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

fn ssh_tls_conn() -> Result<rustls::ClientConnection, String> {
    let provider = std::sync::Arc::new(rustls::crypto::ring::default_provider());
    let verifier = std::sync::Arc::new(HostPin {
        pin: listener_pin(),
        provider: provider.clone(),
    });
    let config = std::sync::Arc::new(
        rustls::ClientConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(|_| "tls".to_string())?
            .dangerous()
            .with_custom_certificate_verifier(verifier)
            .with_no_client_auth(),
    );
    let name = rustls::pki_types::ServerName::try_from("echo").map_err(|_| "name".to_string())?;
    rustls::ClientConnection::new(config, name).map_err(|_| "client".to_string())
}

fn dns_aaaa_response(query: &[u8], answer: [u8; 16]) -> Vec<u8> {
    let mut msg = Vec::new();
    let id = if query.len() >= 2 {
        [query[0], query[1]]
    } else {
        [0, 1]
    };
    msg.extend_from_slice(&id);
    msg.extend_from_slice(&0x8180u16.to_be_bytes());
    msg.extend_from_slice(&1u16.to_be_bytes());
    msg.extend_from_slice(&1u16.to_be_bytes());
    msg.extend_from_slice(&[0, 0, 0, 0]);
    if query.len() > 12 {
        msg.extend_from_slice(&query[12..]);
    } else {
        msg.extend_from_slice(&[0, 0, 28, 0, 1]);
    }
    msg.extend_from_slice(&[0xc0, 0x0c]);
    msg.extend_from_slice(&28u16.to_be_bytes());
    msg.extend_from_slice(&1u16.to_be_bytes());
    msg.extend_from_slice(&60u32.to_be_bytes());
    msg.extend_from_slice(&16u16.to_be_bytes());
    msg.extend_from_slice(&answer);
    let mut wire = Vec::new();
    wire.extend_from_slice(&(msg.len() as u16).to_be_bytes());
    wire.extend_from_slice(&msg);
    wire
}

fn host_dot_choose(
    cert_der: Vec<u8>,
    key_der: Vec<u8>,
    hits: Arc<AtomicUsize>,
    bind_ip: &'static str,
    port: u16,
) {
    let config = tls_server(cert_der, key_der);
    let listener = std::net::TcpListener::bind((bind_ip, port)).expect("bind dot");
    listener.set_nonblocking(true).expect("dot nonblocking");
    let v6 = [0x20, 0x01, 0x0d, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];
    let deadline = std::time::Instant::now() + Duration::from_secs(400);
    while std::time::Instant::now() < deadline {
        let Ok((mut sock, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        let _ = sock.set_nonblocking(false);
        let _ = sock.set_read_timeout(Some(Duration::from_secs(8)));
        let _ = sock.set_write_timeout(Some(Duration::from_secs(8)));
        let mut conn = rustls::ServerConnection::new(Arc::clone(&config)).expect("tls");
        let mut tls = rustls::Stream::new(&mut conn, &mut sock);
        let mut len_buf = [0u8; 2];
        if tls.read_exact(&mut len_buf).is_err() {
            continue;
        }
        let n = u16::from_be_bytes(len_buf) as usize;
        if n > 512 {
            continue;
        }
        let mut query = vec![0u8; n];
        if tls.read_exact(&mut query).is_err() {
            continue;
        }
        hits.fetch_add(1, Ordering::Relaxed);
        let answer = if query.windows(6).any(|w| w == b"v6name") {
            dns_aaaa_response(&query, v6)
        } else {
            dns_a_response(&query, [172, 30, 0, 2])
        };
        let _ = tls.write_all(&answer);
    }
}

fn host_dot_aaaa(cert_der: Vec<u8>, key_der: Vec<u8>, hits: Arc<AtomicUsize>, addr: [u8; 16]) {
    let config = tls_server(cert_der, key_der);
    let listener = std::net::TcpListener::bind(("127.0.0.1", 18854)).expect("bind v6 dot");
    listener.set_nonblocking(true).expect("dot nonblocking");
    let deadline = std::time::Instant::now() + Duration::from_secs(400);
    while std::time::Instant::now() < deadline {
        let Ok((mut sock, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        let _ = sock.set_nonblocking(false);
        let _ = sock.set_read_timeout(Some(Duration::from_secs(8)));
        let _ = sock.set_write_timeout(Some(Duration::from_secs(8)));
        let mut conn = rustls::ServerConnection::new(Arc::clone(&config)).expect("tls");
        let mut tls = rustls::Stream::new(&mut conn, &mut sock);
        let mut len_buf = [0u8; 2];
        if tls.read_exact(&mut len_buf).is_err() {
            continue;
        }
        let n = u16::from_be_bytes(len_buf) as usize;
        if n > 512 {
            continue;
        }
        let mut query = vec![0u8; n];
        if tls.read_exact(&mut query).is_err() {
            continue;
        }
        hits.fetch_add(1, Ordering::Relaxed);
        let _ = tls.write_all(&dns_aaaa_response(&query, addr));
    }
}

fn host_echo_at(
    bind: &'static str,
    port: u16,
    cert_der: Vec<u8>,
    key_der: Vec<u8>,
    hits: Arc<AtomicUsize>,
) {
    let cert = rustls::pki_types::CertificateDer::from(cert_der);
    let key = rustls::pki_types::PrivateKeyDer::try_from(key_der).expect("key der");
    let provider = rustls::crypto::ring::default_provider();
    let config = Arc::new(
        rustls::ServerConfig::builder_with_provider(provider.into())
            .with_protocol_versions(&[&rustls::version::TLS13])
            .expect("tls 1.3")
            .with_no_client_auth()
            .with_single_cert(vec![cert], key)
            .expect("server config"),
    );
    let listener = std::net::TcpListener::bind((bind, port)).expect("bind echo");
    listener.set_nonblocking(true).expect("echo nonblocking");
    let deadline = std::time::Instant::now() + Duration::from_secs(400);
    while std::time::Instant::now() < deadline {
        let Ok((mut sock, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        hits.fetch_add(1, Ordering::Relaxed);
        let _ = sock.set_nonblocking(false);
        let _ = sock.set_read_timeout(Some(Duration::from_secs(8)));
        let _ = sock.set_write_timeout(Some(Duration::from_secs(8)));
        let mut conn = rustls::ServerConnection::new(Arc::clone(&config)).expect("tls");
        {
            let mut tls = rustls::Stream::new(&mut conn, &mut sock);
            let _ = tls.write_all(b"lane ok");
        }
        conn.send_close_notify();
        while conn.wants_write() {
            let _ = conn.write_tls(&mut sock);
        }
        let _ = sock.shutdown(std::net::Shutdown::Both);
    }
}

fn prepare_v6_tap(ifname: &str) {
    let _ = std::process::Command::new("sudo")
        .args(["ip", "link", "del", ifname])
        .status();
    let add = std::process::Command::new("sudo")
        .args(["ip", "tuntap", "add", "mode", "tap", "name", ifname])
        .status()
        .expect("ip tuntap");
    assert!(add.success(), "could not create tap {ifname}");
    let up = std::process::Command::new("sudo")
        .args(["ip", "link", "set", ifname, "up"])
        .status()
        .expect("ip link");
    assert!(up.success(), "tap {ifname} did not come up");
    let _ = std::process::Command::new("sudo")
        .args([
            "sysctl",
            "-w",
            &format!("net.ipv6.conf.{ifname}.accept_dad=0"),
        ])
        .status();
    let addr = std::process::Command::new("sudo")
        .args([
            "ip",
            "-6",
            "addr",
            "replace",
            "fd00::1/64",
            "dev",
            ifname,
            "nodad",
        ])
        .status()
        .expect("ip addr");
    assert!(addr.success(), "fd00::1 was not assigned on {ifname}");
    let _ = std::process::Command::new("sudo")
        .args(["ethtool", "-K", ifname, "tx", "off", "rx", "off"])
        .status();
}

fn login_lines() -> Vec<(String, String)> {
    with_login(&[])
        .into_iter()
        .map(|(code, echo)| (code.to_string(), echo.to_string()))
        .collect()
}

/// A v4 body still comes back, and a v6 address is the same `net up`.
#[test]
fn milestone_120_v4_body_same_type() {
    let (cert_der, key_der, pin) = host_echo_cert();
    let server = std::thread::spawn(move || {
        host_echo_at(
            "0.0.0.0",
            4586,
            cert_der,
            key_der,
            Arc::new(AtomicUsize::new(0)),
        )
    });
    let save_pin = format!("echo {pin} > k");
    let mut owned = login_lines();
    owned.extend(type_line("net up", "10.0.2.15/24 via 10.0.2.2"));
    owned.extend(type_line(save_pin.as_str(), "owner@galexy>"));
    owned.extend(type_line("net allow echo 10.0.2.2:4586 k", "ok"));
    owned.extend(type_line("sec net dial echo:4586 fetch", "ok"));
    owned.extend(type_line("fetch echo", "lane ok"));
    owned.extend(type_line("net up fe80::1/64 via fe80::1", "one gateway"));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "one gateway",
        Duration::from_millis(30),
        Duration::from_secs(240),
    );
    drop(server);
    let visible = strip_host_chrome(&serial);
    assert!(
        !serial.contains("[PANIC]"),
        "kernel panicked; serial:\n{serial}"
    );
    assert!(
        visible.contains("lane ok"),
        "the v4 dial did not return a body; serial:\n{visible}"
    );
    assert!(
        visible.contains("10.0.2.15/24 via 10.0.2.2"),
        "the v4 lease was missing; serial:\n{visible}"
    );
    assert!(
        visible.contains("fe80::5054:ff:fe12:3456/64"),
        "the v6 address was not the same command; serial:\n{visible}"
    );
    assert!(
        visible.contains("one gateway"),
        "a second v6 gateway was installed; serial:\n{visible}"
    );
    std::fs::write("/tmp/milestone-120-seat.txt", &visible).ok();
}

/// A refused form prints `bad` and does not learn an address.
#[test]
fn milestone_121_refused_form_sends_nothing() {
    let mut owned = login_lines();
    owned.extend(type_line("net up 010.0.2.15/24 via 10.0.2.2", "bad"));
    owned.extend(type_line("net up ::ffff:192.0.2.1/64 via fe80::1", "bad"));
    owned.extend(type_line("net up ::/64 via fe80::1", "bad"));
    owned.extend(type_line(
        "net up fe80::1/64 via fe80::1",
        "fe80::1/64 via fe80::1",
    ));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "fe80::1/64 via fe80::1",
        Duration::from_millis(30),
        Duration::from_secs(180),
    );
    let visible = strip_host_chrome(&serial);
    assert!(
        !serial.contains("[PANIC]"),
        "kernel panicked; serial:\n{serial}"
    );
    assert!(
        !visible.contains("\n10.0.2.15"),
        "a refused form learned an address; serial:\n{visible}"
    );
    assert!(
        !serial.contains("[net] udp"),
        "a refused form sent a packet; serial:\n{serial}"
    );
    assert!(
        visible.contains("fe80::1/64 via fe80::1"),
        "an accepted v6 literal was refused; serial:\n{visible}"
    );
    std::fs::write("/tmp/milestone-121-seat.txt", &visible).ok();
}

/// One echo to a neighbor that is not QEMU user networking.
#[test]
fn milestone_122_neighbor_past_qemu() {
    prepare_v6_tap("galexy122");
    let mut owned = login_lines();
    owned.extend(type_line(
        "net up fd00::2/64 via fd00::1",
        "fd00::2/64 via fd00::1",
    ));
    owned.extend(type_line("ping fd00::1", "access denied"));
    owned.extend(type_line("sec net icmp fd00::1 ping", "ok"));
    owned.extend(type_line("ping fd00::1", "reply from fd00::1"));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial = boot_and_type_tap(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "reply from fd00::1",
        Duration::from_millis(30),
        Duration::from_secs(240),
        "galexy122",
    );
    let visible = strip_host_chrome(&serial);
    assert!(
        !serial.contains("[PANIC]"),
        "kernel panicked; serial:\n{serial}"
    );
    assert!(
        visible.contains("access denied"),
        "a missing rule sent the echo; serial:\n{visible}"
    );
    assert!(
        visible.contains("reply from fd00::1"),
        "the neighbor did not answer; serial:\n{visible}"
    );
    assert!(
        !visible.contains("10.0.2.2"),
        "the peer was the QEMU user path; serial:\n{visible}"
    );
    std::fs::write("/tmp/milestone-122-seat.txt", &visible).ok();
}

/// One TLS query can return a v6 address. A v4 answer still works.
#[test]
fn milestone_123_name_returns_v6() {
    let (cert_der, key_der) = listener_identity();
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_bg = Arc::clone(&hits);
    let dot = std::thread::spawn(move || {
        host_dot_choose(cert_der, key_der, hits_bg, "127.0.0.1", 18_853)
    });
    wait_local_port(18_853);
    let _proxy = start_dot_proxy(853, 18_853);
    let mut owned = login_lines();
    owned.extend(type_line("net up", "10.0.2.15/24 via 10.0.2.2"));
    owned.extend(type_line("connect --putkey", "wrote"));
    owned.extend(type_line("net dns 172.30.0.2 /k", "ok"));
    owned.extend(type_line("net resolve google.com", "172.30.0.2"));
    owned.extend(type_line("net resolve v6name", "2001:db8::1"));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial = boot_and_type(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "2001:db8::1",
        Duration::from_millis(30),
        Duration::from_secs(240),
    );
    drop(dot);
    let pin = listener_pin();
    let mut hex = String::new();
    for byte in pin {
        hex.push_str(&format!("{byte:02x}"));
    }
    let visible = strip_host_chrome(&serial);
    assert!(
        !serial.contains("[PANIC]"),
        "kernel panicked; serial:\n{serial}"
    );
    assert!(
        visible.contains("172.30.0.2"),
        "a v4 answer did not come back; serial:\n{visible}"
    );
    assert!(
        visible.contains("2001:db8::1"),
        "the v6 answer was missing; serial:\n{visible}"
    );
    assert!(
        !serial.contains(&hex),
        "serial carried the resolver key; serial:\n{serial}"
    );
    assert!(
        !serial.contains("udp/53") && !serial.contains("port 53"),
        "plaintext DNS showed up; serial:\n{serial}"
    );
    assert!(
        hits.load(Ordering::Relaxed) >= 2,
        "the two lookups were not two TLS queries"
    );
    std::fs::write("/tmp/milestone-123-seat.txt", &visible).ok();
}

/// A dial rule reads a body from a v6 answer, and from a v6 address.
#[test]
fn milestone_124_dial_reads_v6_body() {
    let _ = std::process::Command::new("sudo")
        .args(["ip", "link", "del", "galexy122"])
        .status();
    prepare_v6_tap("galexy124");
    let (cert_der, key_der, pin) = host_echo_cert();
    let hits = Arc::new(AtomicUsize::new(0));
    let echo_hits = Arc::clone(&hits);
    let dot_cert = cert_der.clone();
    let dot_key = key_der.clone();
    let echo =
        std::thread::spawn(move || host_echo_at("fd00::1", 4582, cert_der, key_der, echo_hits));
    let dot = std::thread::spawn(move || {
        host_dot_aaaa(
            dot_cert,
            dot_key,
            Arc::new(AtomicUsize::new(0)),
            [0xfd, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1],
        )
    });
    wait_local_port(18_854);
    let _proxy = start_v6_dot_proxy(18_854);
    let save_pin = format!("echo {pin} > k");
    let mut owned = login_lines();
    owned.extend(type_line(
        "net up fd00::2/64 via fd00::1",
        "fd00::2/64 via fd00::1",
    ));
    owned.extend(type_line(save_pin.as_str(), "owner@galexy>"));
    owned.extend(type_line("net dns fd00::1 k", "ok"));
    owned.extend(type_line("net allow v6name dns:4582 k", "ok"));
    owned.extend(type_line("fetch v6name", "access denied"));
    owned.extend(type_line("sec net dial v6name:4582 fetch", "ok"));
    owned.extend(type_line("fetch v6name", "lane ok"));
    owned.extend(type_line("net allow peer [fd00::1]:4582 k", "ok"));
    owned.extend(type_line("fetch [fd00::1]:4582", "access denied"));
    owned.extend(type_line("sec net dial [fd00::1]:4582 fetch", "ok"));
    owned.extend(type_line("fetch [fd00::1]:4582", "lane ok"));
    owned.extend(type_line("net listen 9", "access denied"));
    let keys: Vec<(&str, &str)> = owned
        .iter()
        .map(|(code, echo)| (code.as_str(), echo.as_str()))
        .collect();
    let serial = boot_and_type_tap(
        &image("galexy-os"),
        &keys,
        "[boot] main loop ready",
        "access denied",
        Duration::from_millis(30),
        Duration::from_secs(300),
        "galexy124",
    );
    drop(echo);
    drop(dot);
    let visible = strip_host_chrome(&serial);
    assert!(
        !serial.contains("[PANIC]"),
        "kernel panicked; serial:\n{serial}"
    );
    assert!(
        visible.contains("lane ok"),
        "the v6 dial did not return a body; serial:\n{visible}"
    );
    assert_eq!(
        hits.load(Ordering::Relaxed),
        2,
        "a refused dial or a listen still handshook; hits {}; serial:\n{visible}",
        hits.load(Ordering::Relaxed)
    );
    std::fs::write("/tmp/milestone-124-seat.txt", &visible).ok();
}

fn serial_uptime_secs(serial: &str) -> u64 {
    let mut best = 0u64;
    for line in serial.lines() {
        let Some((head, _)) = line.split_once("s: ") else {
            continue;
        };
        if let Ok(n) = head.parse::<u64>() {
            best = best.max(n);
        }
    }
    best
}
