# TODO

Tracking document for concrete work items. Big-picture direction lives in
`docs/ROADMAP.md`. Check items off as they land and are verified.

Shipped: Milestones **1–50** (boot through shell demos), Phase 6
init/seats/jobs (**53–55**), Phase 7 scheduling (**56–58**), and Phase 8
gxc hello (**59–61**). **Next focus:** Milestone **51** (docs, CI, soak)
and **52** (`review-rc1`), then Phase 9 — hardened, fast, modern
(**63–67**, `docs/ROADMAP.md` → Where we stand) toward `v1.0`.
Style: `docs/STYLE.md`.

Review snapshot (2026-10, commit `80cc05e`): 26 syscalls, 10 reserved
caps, 68 QEMU test kernels, 87 runner boots + 1 host audit test, host
suites green (abi 7 / core 23 / crypto 11 / galf 2 / gxc 11). Gaps that
block "secure, fast, modern, full-feature, ready" are listed as
Milestones 51–52 and 63–67; nothing below is checked unless it runs in
QEMU.

## Milestone 1 — Boot skeleton ✅

- [x] Workspace + pinned nightly toolchain
- [x] Freestanding kernel target (`x86_64-unknown-none`, bootloader v0.11 flow
      — no custom target JSON needed)
- [x] `#![no_std]`/`#![no_main]` kernel with panic handler (serial-reported)
- [x] Boot to "Hello from galexy.os!" — verified in QEMU (BIOS + UEFI)

## Milestone 2 — Display module ✅ (as `drivers/screen`, framebuffer-based)

- [x] Pixel framebuffer writer + Noto Sans Mono glyphs
- [x] Newline handling + scroll when hitting bottom (verified: 40+ lines)
- [x] `spin::Mutex`-guarded global screen, `_print` hook
- [x] `print!/println!` macros via `core::fmt::Write`
- [x] Serial output alongside (via `uart_16550`)

## Milestone 3 — Interrupts ✅ (BIOS path)

- [x] GDT + TSS, IST stack for double fault, all segment regs reloaded
- [x] IDT: breakpoint, page fault (parks + serial report), double fault
- [x] PIC remapping (`pic8259`), spurious IRQ handling via pic8259
- [x] Timer handler (PIT @ ~1 kHz) with tick counter + 1s serial heartbeat
- [x] Keyboard IRQ handler (raw scancode → `DecodedKey` → `kcore::Ring`)

## Milestone 4 — Echo shell ✅

- [x] Line buffer + Backspace
- [x] Enter echoes the typed line with `echo:` prefix, new prompt after
- [x] Verified interactively in QEMU (monitor `sendkey` + screendump)

## Milestone 5 — Test harness ✅

- [x] `galexy-core` crate lift: `Ring<T, N>` with host unit tests
      (`cargo test -p galexy-core`)
- [x] Kernel lib+bin split: shared init, panic handler, `exit_qemu` via
      `isa-debug-exit` port 0xF4 (Success=0x10 → QEMU exit 33)
- [x] Test kernel binaries (`src/bin/test-basic.rs`, `test-should-panic.rs`)
- [x] Runner-side boot tests: build.rs builds an image per kernel binary;
      `cargo test -p runner` boots each headless, asserts exit codes + serial
      markers, including a liveness check of the interactive kernel
- [x] More test kernels as subsystems land — standing practice: 73
      kernels today, one per subsystem promise; the DESIGN coverage
      table maps each to the milestone it guards

## Milestone 6 — Physical memory (frame allocator) ✅

- [x] `galexy-core::Bitmap` (fixed bitset, `fill`/`set`/`test`/first-clear)
      with host unit tests (10/10 across Bitmap + Ring)
- [x] Shared `BootloaderConfig`: kernel stack 256 KiB, physical memory mapped
      at fixed `0x0000_4000_0000_0000`, recursive page table at canonical
      P4-index-511 address (note: must be sign-extended + 512-GiB aligned!)
- [x] `arch/mm.rs`: first-fit frame allocator over `BootInfo` memory map,
      `.bss`-resident bitmap pair (used/usable), double-free + non-usable
      dealloc panics
- [x] `bin/test-memory.rs`: alloc → write/read roundtrip via phys offset →
      dealloc → first-fit reuse → expected double-free panic; verified
      (31239 free frames, exit 33)
- [x] Extend bitmap coverage beyond 512 MiB — **waived** for the
      review bar, then done in **Milestone 71**: the bitmap covers 4 GiB
      and the runner / `cargo run` pass `-m 2G`

## Milestone 7 — Paging ✅

- [x] `arch/mm/paging.rs`: `OffsetPageTable` over the bootloader's active
      page tables (L4 via CR3 + physical-memory offset; recursive entry
      available at P4 index 511)
- [x] `map_page` / `unmap_page` (TLB flushes) + `translate`; page-table
      frames come from our frame allocator via a trait adapter
- [x] Page-fault handler reports CR2 (faulting address) precisely
- [x] Runtime handler replacement (`arch::set_page_fault_handler`) — used by
      tests, will be used by demand paging
- [x] `bin/test-paging.rs`: map → write/read via virtual page AND physical
      offset (agreement asserted) → translate check → unmap → unmapped
      access faults (handler swapped to success-exit); verified (exit 33)

## Milestone 8 — Heap ✅

- [x] `arch/mm/heap.rs`: `linked_list_allocator` `LockedHeap` as
      `#[global_allocator]`, 400 KiB at fresh P4 entry 43
      (`0x5555_5555_0000`), pages mapped via our mapper + frame allocator
- [x] `extern crate alloc` in the kernel lib; echo line buffer → `String`
- [x] `bin/test-heap.rs`: Box/Vec/String roundtrips + drop-and-reuse;
      verified (exit 33)
- [x] Boot banner (`banner.rs`): feature showcase reading REAL subsystem
      state (framebuffer layout, frames free, paging translate of the heap
      start, heap size); echo shell prompt follows

## Milestone 9 — Cooperative scheduler ✅

- [x] `sched/mod.rs`: round-robin `VecDeque` run queue; `spawn(name, step)`,
      `run_once()` (pop → step → re-queue if Yield), `run()` sweep,
      `active_tasks()`/`spawned_total()` stats
- [x] Task model: `fn(&mut TaskCtx) -> TaskStatus` state machines with
      per-task scratch slots (heap-backed queue — first alloc consumer
      beyond echo)
- [x] Demo tickers (`sched/demo.rs`) interleaving on screen; banner gets
      `[ok] scheduler: N tasks`
- [x] `bin/test-sched.rs`: deterministic trace `ABABAA` (interleaving
      proven), completion, re-spawn after drain; verified (exit 33)

## Milestone 10 — Preemptive kernel threads ✅

- [x] `sched/context.rs`: naked-asm timer handler — full CPU context
      (r15..rax + rip/cs/rflags/rsp/ss) saved on each task's own stack,
      RSP swapped mid-handler, `iretq` straight into the next task;
      FXSAVE/FXRSTOR around switches (auto-vectorization safety);
      initial frames fabricated on fresh stacks (trampoline entry)
- [x] `sched`: round-robin over main + threads (`spawn_thread`), unified
      rotation, per-thread 32 KiB `Box` stacks
- [x] Lock audit applied (only preemptor = timer IRQ → locks must be
      IRQ-gated): `screen::_print`, keyboard queue, heap `GlobalAlloc`
      adapter, thread table; policy documented in `docs/DESIGN.md`
- [x] `ltr` fix: TSS now loaded after `lgdt` (was stale — IST dispatch
      read a stale descriptor!)
- [x] Demo threads interleave on screen purely by preemption; banner:
      `[ok] scheduler: N tasks, N threads`
- [x] `bin/test-preempt.rs`: two never-yielding counter threads, both
      progress + round-robin fairness asserted; verified (exit 33)

## Milestone 11 — Quiet OS demo ✅

- [x] Per-thread CPU tick accounting (charged in the timer switch; main
      loop = slot 0); `thread_stats()`/`main_ticks()`
- [x] Status bar: fixed bottom line, redrawn in place every second
      (uptime ticks, per-thread ticks, frames free) with cursor
      save/restore — IRQ-gated as a whole (lock-audit rule)
- [x] `echo.rs` -> `shell.rs`: `help`, `stats`, `tasks`, `threads`,
      `clear`, `about`; unknown lines still echo; silent demo threads
      (noise removed from boot)
- [x] Live demo verified across 3 screendumps: bar numbers change over
      time, command output legible, heartbeats continue (wedge fixed:
      `thread_stats` was taking the sched table lock ungated!)

## Milestone 12 — Ring-3 readiness ✅

Foundations scrubbed BEFORE any userland lands; every item QEMU-tested.
The galexy-abi ABI decisions (capabilities day one) are locked below and in
`docs/DESIGN.md`.

- [x] Heap grows on demand: `arch/mm/heap.rs` maps 64 KiB chunks past the
      initial 400 KiB (P4 entry 43 spans 512 GiB) via `LockedHeap::extend`;
      OOM in `alloc` triggers one growth + retry. `bin/test-heapgrow.rs`
      pushes 5 MiB through it (~12.8x initial); verified (exit 33)
- [x] Paging hardening: map/unmap/translate IRQ-gated in the API
      (lock-audit rule — callable from any context now, including IRQs);
      `FreshL4` builds a near-verbatim copy of the active L4 with a
      SELF-POINTING recursive entry (a verbatim copy would address the OLD
      tree once loaded in CR3); `with_table` maps through NON-active trees.
      `bin/test-freshl4.rs`: clone + self-recursive + higher-half shared +
      fresh-tree-only mapping invisible to the active tree; verified
- [x] Thread lifecycle: reaper + tombstones + canary guard
      - slots are NEVER removed (`CURRENT`/`LAST_SERVED` indexes must stay
        stable mid-switch) — exited threads stay as `Freed` tombstone
        structs (stable slot = future TID); rotation scans forward past
        dead slots, terminates on main
      - `thread_exit()` tombstones from the thread itself; main-loop
        `sched::reap()` frees stack + FXSAVE area and checks the stack
        canary (deep overflow → loud panic instead of silent heap rot)
      - WEDGE FIX (found by the new test): the zombie's park loop MUST
        keep IF=1 — `hlt` with interrupts off sleeps forever (the dead
        thread is running until the next tick skips it; with IF=0 nothing
        ever preempts it and the whole machine sleeps)
      - `bin/test-threadexit.rs`: 3 threads return from their entry, all
        reaped, 3x32 KiB stacks + fx areas back on the heap free list;
        verified (exit 33)
- [x] Ring-3 plumbing (structure only, no userland yet): GDT gains DPL-3
      user code/data segments (consecutive: `user SS = user CS + 8`, the
      SYSRET quirk); `arch::set_tss_rsp0`/`tss_rsp0` (TSS now behind an
      UnsafeCell — CPU reads it via descriptor while Rust updates RSP0);
      `Context::cpl()` decodes the frame's privilege (identical frame
      shape for both rings). `bin/test-rings.rs`: selectors live + TSS.RSP0
      roundtrip + cpl decode; verified (exit 33)
- [x] `galexy-abi` crate: THE syscall ABI, frozen before any ring-3 code
      - capabilities day one: opaque u64 `Cap` (48-bit index + 16-bit
        rights), rights mask (READ/WRITE/SIGNAL/WAIT/EXEC — bits never
        renumbered), reserved indexes (console=1, self=2) permanent
      - syscall table `SYSCALLS` (index = number): exit=0, yield=1,
        write=2, cap_info=3 (template), slot 4 reserved; host tests assert
        unique/dense/ordered numbering, `exit` stays 0, cap layout
        roundtrips, error codes (BadCap=1, AccessDenied=2, BadBuffer=3,
        Unsupported=4, BadValue=5) roundtrip
      - kernel side: `sched/syscalls.rs` dispatch skeleton consumes the
        ABI (mechanism stays in `arch/` for Step A)
- [x] Docs: layout tree (galexy-abi + userspace contracts), boundary rule
      8 (ABI stability), DESIGN/ROADMAP/README synced

## Milestone 13 — First user task: rings + syscalls ✅

ROADMAP Step A, executed. **Ring 3 code runs, syscalls work, printing
works, exit reaps.** Every commit left the boot suite green.

- [x] **User tasks in the unified rotation** (`sched/`): `spawn_user_task`
      maps a code page (PRESENT\|USER), a 4-page user stack
      (RW\|NX\|USER) and an RW scratch page at a fresh user region
      (free P4 entry scanned top-down, 512 GiB per task; code at +0,
      stack at +1 GiB). Tasks: `is_user` + dedicated kernel-mode stack
      (heap `Vec`, canary-painted) — timer IRQs from ring 3 push onto it
      via TSS.RSP0 (set on every switch-in to a user task; cleared for
      main/kernel threads). Initial ring-3 frame fabricated by
      `context::init_user_frame` (RIP = code vaddr, user selectors,
      RFLAGS IF=1). kstack registry additionally published for the
      syscall entry (`arch::syscall::set_task_kstack`).
      `bin/test-userpreempt.rs`: blob spins in ring 3, timer keeps
      switching through it, both quanta sides accumulate; verified
- [x] **SYSCALL/SYSRET mechanism** (`arch/syscall.rs`): `STAR`
      (`write_raw(user_cs, kernel_cs)` — SYSRET forces RPL 3 on both CS
      and SS; our consecutive GDT layout satisfies `SS = CS + 8`),
      `LSTAR` → naked entry, `FMASK = 0` (full user RFLAGS carried), then
      `EFER.SCE` last. Naked entry: `cli` → switch to the task kernel
      stack (RSP is the user stack at entry) → push the uniform frame
      (SS, RSP, RFLAGS=r11, CS, RIP=rcx, then GPRs — same shape as the
      timer frame) → Rust dispatch (`rdi` = frame, `rsi` = number) → 0 =
      pop+iretq resume, pointer = switch. Frame bug found by the
      cpl-assert on first run: the CS push was missing (0x202's low bits
      decoded as CPL 2). Kernel-origin syscalls (main/kernel threads)
      fail loudly. `bin/test-syscall.rs`: cap_info echoes the console
      cap's bits into the task's scratch page, kernel polls it through
      the shared address space; verified
- [x] **Syscall behaviors** (`sched/syscalls.rs`):
      - `exit(code)` → tombstone + handoff, never resumes; reaper frees
        user stack pages, scratch, code page, kernel stack + fx. Known
        debt (pre-existing): page-table frames consumed by the spawn's
        mapping chain stay allocated (FreshL4 tree walk, Step B).
      - `yield()` → the real rotation from inside the syscall
        (`sched::syscall_handoff`): save context/fx, advance round-robin,
        switch — result stamped into the frame before the handoff.
      - `write(console_cap, addr, len)` → cap authority (index + WRITE
        right), length cap (1 KiB), page-walk validation of the user
        buffer via `translate`, ASCII-printable staging buffer, screen
        output; result `rax = len, rdx = ok`. Bad cap → BadCap,
        missing right → AccessDenied, unmapped page → BadBuffer,
        non-printable/oversized → BadValue.
      - Register/return contract: `RAX = value`, `RDX = 1 ok / 0 err`.
- [x] **First user program** (`bin/test-user.rs`): hand-assembled blob —
      write("Hello from ring 3!", 18) → yield → write again → scratch
      mark → exit. Kernel asserts: scratch marks done, task
      exited-by-syscall serial marker, reaped, 6 data frames returned to
      the allocator; verified (exit 33; 18 QEMU tests now)
- [x] Docs synced (TODO/DESIGN/ROADMAP/README).

## Milestone 14 — Step B: real isolation ✅

ROADMAP Step B, executed. **Every user task owns its address space; CR3
swaps with the rotation; trees are walked back; ring-3 crashes kill only
the crasher.** Suite grew to 19 QEMU boot tests, green per commit.

- [x] **CR3 plumbing (no behavior change)**: kernel table root cached at
      init; `install_cr3()` no-ops when the frame is already active (the
      Redox pattern); `Thread.cr3` (0 = kernel table); switch-in hooks in
      the timer path AND `syscall_handoff` install the incoming CR3 inside
      the IRQ gate — safe by construction: every task table shares the
      kernel half (the FreshL4/M12 contract), so everything the switch
      touches stays mapped across the swap
- [x] **Per-task trees**: `spawn_user_task` builds a FreshL4 at spawn
      (guarded: spawn must run on the kernel tree — a FreshL4 clones the
      ACTIVE table, which must never carry user mappings), then maps the
      task's code page / 4-page user stack / scratch page INTO ITS OWN
      TREE via `with_table` at a scanned top-free P4 entry (< 256). All
      kernel-side staging goes through backing frames (`frame_virt`) —
      the task tree never needs to be active to write it. The initial
      ring-3 frame is fabricated through the phys-map image of the top
      stack page (user-space vaddrs are task-private now).
      `TaskFrameAlloc` made public for out-of-module `map_to` calls.
      Tests poll a task's scratch page via `frame_virt(scratch_phys)`
      (`UserRegion` gained the phys addr). `test-userpreempt` +
      `test-syscall` now headline the CR3-swap crossing; verified
- [x] **Reaper tree walk**: `paging::free_user_tree(root, p4_index)`
      frees the task's whole P4-entry subtree — P3/P2/P1 frames AND data
      frames (the kernel's shared subtrees under other entries are never
      touched). The reaper dropped its unmap-per-page pass; one walk per
      dead task reports `freed task 'X' tree: N frame(s)`. The M12/M13
      table-frame leak debt is CLOSED.
      `bin/test-treechurn.rs`: spawn→exit→reap looped 5×; free-frames
      returns to baseline EXACTLY every cycle (12 frames/cycle: 6 data +
      6 tables); verified (exit 33)
- [x] **Crash isolation**: one GUARD page left unmapped directly below
      each user stack (a fence of absence); the page-fault vector got a
      NAKED handler (same prologue as the timer; the vector carries an
      error-code word, so fields are read by raw offsets and never
      resumed): ring-3 faults tombstone + rotate (the kernel lives),
      ring-0 faults still report + park. The `syscall_handoff` seam took
      a `reason` ("yield"/"syscall"/"page fault" in the serial trace).
      `bin/test-userfault.rs`: blob recurses into the guard page, task
      dies, main keeps rotating, tree fully reclaimed; verified (exit 33)
- [x] Docs synced (TODO/DESIGN/ROADMAP/README).

## Milestone 15 — Real userland: runtime + ELF loader + ramdisk ✅

User programs are REAL RUST CRATES now — no more hand-assembled blobs
(blobs remain as the loader's test-side sibling). Suite: 21 QEMU boot
tests + 16 core host tests, green per commit.

- [x] **Ramdisk**: runner's build.rs packs user-program ELFs (artifact
      bindeps, one package dir per program: `dir == pkg == bin`) plus a
      standing `banner.txt` marker into an uncompressed tar
      (`tar` crate in build-deps; header must be sized+checksummed —
      `append_data` on a bare `new_gnu()` header silently records size 0!).
      `set_ramdisk` for BIOS+UEFI images; the kernel reads
      `BootInfo.ramdisk_addr/len` (a VIRTUAL address the bootloader mapped
      — treat like the framebuffer, NOT physical). Kernel-side test
      (`bin/test-ramdisk.rs`): tar walk via the phys map... via the direct
      mapping; banner.txt roundtrips byte-for-byte
- [x] **Tar cursor** (`galexy-core::TarCursor`): read-only USTAR walk
      (512-byte headers, octal sizes, regular files only, extension
      entries + directories skipped, zero-block end). 16 host tests
- [x] **`galexy-rt`** (`crates/userspace/galexy-rt`): the ring-3 runtime —
      inline-asm syscall wrapper (register contract: rax in/out value,
      rdx in/out ok-flag, rcx/r11 clobbered by the instruction),
      `write_console` (console cap from the ABI), `yield_now`, `exit`,
      the `entry!` macro (no_mangle `_start` → main → exit), user panic
      handler (console report + exit 1). Dependency bottom:
      `galexy-rt → galexy-abi` — never the kernel
- [x] **`hello`** (`crates/userspace/hello`): the first real Rust user
      program — `entry!` + `write_console` + return 0. Built as a STATIC
      NON-PIE ELF (`--image-base=USER_IMAGE_BASE` + `--no-pie` — note:
      plain `-Ttext` anchors only text, leaving the ELF-header segment at
      lld's 2 MiB default, OUTSIDE the program's P4 entry!) linked at the
      ABI's fixed base
- [x] **`USER_IMAGE_BASE`** (`galexy-abi`): the fixed virtual load address
      for every user program (per-task trees make sharing the base safe);
      P4 entry 25 of the user half; append-only ABI addition
- [x] **Kernel ELF loader** (`sched/loader.rs`, `xmas-elf`): static
      ET_EXEC only; every PT_LOAD mapped into the task's own tree with
      per-segment flags (RX/RW + USER + PRESENT, BSS tails zeroed +
      page slack), STRICT same-P4-entry policy (segments outside the
      program's P4 entry would map through kernel-SHARED subtree tables —
      rejected loudly), entry validated inside the image region.
      Task model identical: kernel stack + canary via `register_user_task`
      (the sched-owned seam), CR3 own tree, tree-walk reaping
- [x] **Real-program test** (`bin/test-realprogram.rs`): hello's ELF from
      the tar → spawn_program → runs (print on screen through the
      syscall!) → exits 0 via the shim → tombstone + tree walk + reaped;
      verified (exit 33)
- [x] Bug found + fixed en route: the fabricated frame recorded RSP from
      the frame's WRITE position (a phys-map image!) — split
      `init_user_frame(write_top, user_rsp, ...)`; latent in the blob
      path too (Step A/B blobs just never pushed)
- [x] Docs synced (TODO/DESIGN/ROADMAP/README).

## Milestone 16 — shell `run <program>` ✅

The shell can launch real userland programs by name. Along the way, TWO
latent kernel bugs surfaced and were fixed; the suite grew to 23 QEMU boot
tests (+ a true typed-keystroke E2E) + 16 core host tests, green per commit.

- [x] **Ramdisk service** (`sched/ramdisk.rs`): `init(boot_info)` publishes
      the bootloader-mapped tar (`ramdisk_addr` = VIRTUAL, framebuffer-like
      contract) once; `find(name)` walks it via `TarCursor`. Test kernels
      stop re-walking the raw BootInfo themselves
- [x] **`run <name>`** (shell.rs): arg → `ramdisk::find` →
      `loader::spawn_program`; unknown program → `run: no such program`
      (not a silent echo); the parsed name is `Box::leak`ed for the task
      record (`&'static str`, same tombstone-slot philosophy). Dispatch
      body factored into `shell::exec(line)` — the typing flow and boot
      tests reach the SAME path. Help text lists `run <program>`
- [x] **Console = screen + serial** (`drivers/console.rs`): the console
      POLICY façade — userland's `write` and the shell's typed-key echo
      both print through it, so userland output is observable headless
      and the harness can sync on guest progress. This mirror is what
      exposed the two kernel bugs below
- [x] **FIX — M14 write-validation regression**: since per-task trees, the
      `write` syscall's buffer page-walk used the KERNEL-ROOTED mapper
      (`arch/mm::translate` — rooted at the boot L4 captured at init) and
      reported **BadBuffer for EVERY user buffer** (blob tests ignored the
      result, no test asserted printed text). Closed with
      `arch/mm::translate_active`: a read-only 4-level walk of the
      CR3-ACTIVE tree through the phys map (huge pages included) —
      `test-realprogram` now asserts hello's text on serial
- [x] **FIX — syscall-entry timer window**: `FMASK=0` left IF set at
      SYSCALL entry; a timer tick landing between the `syscall`
      instruction and the entry's `cli` interrupted at CPL=0 with RSP =
      the USER stack (no RSP0 auto-switch below ring 3), pushed its
      context onto the user stack, and the rotation's CR3 swap then
      unmapped it under the timer's own return path → PF → double fault →
      silent reset (TCG-timing flaky; found via `-d int`). `SFMASK` now
      clears IF+TF at entry (user RFLAGS rides in R11 unchanged)
- [x] **Screen lock gate** (`drivers/screen`): `with_lock`/`pos` are
      IRQ-gated in the module's public API (lock-audit rule) — the first
      ever coexistence of user-task screen writes (IF=0) with the main
      loop's shell output had exposed the gap
- [x] **PIC determinism** (`arch/pics`): explicit masks after remap
      (master 0b1111_1000 = IRQ0/1/2 + cascade, slave 0xFF — the inherited
      BIOS masks are SeaBIOS's polled-keyboard leftovers) + an
      output-buffer flush (a stale POST byte holds the buffer full and
      the first real keystroke never asserts IRQ1)
- [x] **`bin/test-runshell.rs`**: drives `shell::exec("run hello")`
      directly — ramdisk find (positive + negative), full lifecycle
      (exit-by-syscall + tree walk), hello's text on serial via the
      mirror, frames back to baseline; verified (exit 33)
- [x] **Typing E2E** (`runner/tests`): QMP `send-key` types
      `run hello<Enter>` into the LIVE main kernel (real PS/2 IRQs —
      nothing injected kernel-side). Determinism was earned the hard way:
      - fixed sleeps lose keys (init timing varies under TCG) → the
        harness waits for a serial ready-marker (`[boot] main loop ready`)
      - wall-time PACING still loses keys under host load (the guest
        drains at TCG speed; QEMU's 16-deep PS/2 queue overflows and
        silently drops tail keystrokes — deterministic 16-of-20 under
        load, found via `pckbd*` traces) → EACH key syncs on the guest's
        SERIAL echo of it (the console mirror in the other direction);
        Enter syncs on hello's program output
      - the exit handoff lags the program's output by a scheduling
        quantum under slow TCG → a final-marker wait (`exited
        (syscall)`) precedes the assertions
      - QMP replies read through the SAME buffered reader as the
        handshake (a second reader desynchronizes the command/reply
        stream — keys silently misdelivered)
- [x] **Test-harness hardening**: `test-realprogram`/`test-runshell`/
      `test-user` gain a drain phase after `threads_count()==0` (the exit
      handoff can land between `reap()` and the count check — RUNNING-only
      count — leaving the tree unfreed at assert time); liveness test
      window 20s → 45s (TCG-under-load)
- [x] Docs synced (TODO/DESIGN/ROADMAP/README).

## Milestone 17 — APIC: LAPIC + I/O APIC on every boot path ✅

ROADMAP Phase 4's APIC item, executed. **The timer is LAPIC-delivered
(MADT-discovered, PIT-calibrated), the keyboard routes through the I/O
APIC, and UEFI boots are FULL first-class citizens** (timer liveness + a
typed `run hello` E2E under OVMF). Suite: 26 QEMU boot tests + 16 core
host tests, green per commit.

- [x] **ACPI discovery** (`arch/acpi.rs`): RSDP (physical addr from
      `BootInfo.rsdp_addr`) → XSDT (v2, 8-byte entries) or RSDT (v1,
      4-byte) → first `APIC`-signed table = MADT; every table checksum-
      validated before trust; malformed/missing = loud panic. Parses and
      publishes: LAPIC MMIO base (header + type-5 override), the boot
      I/O APIC (base + GSI base, the record covering GSI 0), enabled
      CPU count + BSP APIC ID, ISA Interrupt Source Overrides (IRQ0→GSI2
      under QEMU; IRQ1 identity). Reads through the phys map — exists
      from boot, so `arch::init` order vs `mm::init` doesn't matter for
      discovery itself
      `arch::init` signature: now takes `&BootInfo` (reads rsdp +
      phys-offset itself); all 17 test kernels updated (mechanically),
      and their init order normalized to mm-before-arch where APIC needs
      the paging mapper (8 bins reordered)
- [x] **LAPIC** (`arch/apic.rs`): mode DETECTED from MSR 0x1B bit 10 —
      xAPIC (MMIO register page mapped at fixed kernel-half P4 entry 200,
      PRESENT|RW|NX|uncached) vs x2APIC (MSRs `0x800 + offset>>4`); every
      access funnels through one read/write pair so both paths share all
      logic. Bring-up: spurious vector 0xFF + an IDT gate for it (an
      unhandled stray spurious would triple-fault), TPR 0, flat DFR/LDR.
      Real hardware frequently ships x2APIC-enabled; QEMU defaults xAPIC
- [x] **LAPIC timer = THE timer**: calibrated ONCE against a PIT
      channel-2 one-shot (~10 ms window, ratio math only — TCG safe,
      interrupts off) → periodic on VECTOR 32 (unchanged: the naked
      handler, `timer_ticks()` accounting, 1s heartbeat, scheduler
      quantum all keep their meaning; only the delivery path swapped).
      EOI rewire: `arch::end_timer_interrupt` → `apic::eoi()` (the LAPIC
      EOI register is the one true EOI now)
- [x] **I/O APIC** (`arch/ioapic.rs`): register page at fixed kernel-half
      P4 entry 201 (LAPIC's sibling mapping); version sanity, ALL
      redirection entries masked first, then ONE wiring — the keyboard:
      ISA IRQ1 → GSI (MADT override or identity) → RTE pin, vector 33,
      edge/active-high/physical-dest = BSP LAPIC id. Keyboard EOI →
      `apic::eoi()` (edge lines need no IOAPIC-side EOI)
- [x] **PIC demoted, not deleted** (`arch/pics.rs`): remap + BOTH 8259s
      fully masked (masked lines never assert — no lost-EOI ghosts, no
      double delivery on BIOS); PS/2 controller enable + stale-buffer
      drain MOVED to `drivers/keyboard::init()` (i8042 work, not
      interrupt-controller work; runs on every boot path — OVMF may
      leave the port disabled). PIC-fallback for IOAPIC-less hardware =
      future work
- [x] **UEFI tests graduated** (`runner/tests/boot.rs`): the smoke test
      became `uefi_image_boots_and_timer_ticks` — asserts MADT + LAPIC +
      uptime-prefixed serial (`1s: …`) under OVMF (3 retries for OVMF
      disk flakiness);
      NEW `shell_run_hello_typing_e2e_uefi` — the full typed `run
      hello` under OVMF via QMP. Harness fix en route: QMP reply reads
      must SKIP async event lines (RTC_CHANGE under OVMF interleaves
      them and desynchronized the reply stream)
- [x] `bin/test-acpi.rs`: MADT parse assertions (bases, gsi 0 coverage,
      IRQ0→GSI2 override, ≥1 CPU) on the BIOS AND UEFI images
- [x] `bin/test-apic.rs`: mode detection (XApic under QEMU), LAPIC page
      mapping, LVT timer state (vector 32, periodic, unmasked), calibrated
      rate sane, ticks accrue LAPIC-side
- [x] Docs synced (TODO/DESIGN/ROADMAP/README).

## Milestone 18 — SMP: two CPUs, one kernel ✅

The multicore hop. **Both CPUs run the full kernel: per-CPU timer switches,
naked switch, ring-3 on either core, pinned-at-spawn rotation with owner-
reaping.** Suite: 28 QEMU boot tests, ALL at `-smp 2` (every existing test
exercises the multicore paths), + 16 core host tests. Green per commit.

- [x] **Per-CPU substrate** (`arch/cpu.rs`): identity via GS base (FSGSBASE
      feature asserted + CR4.FSGSBASE enabled at bring-up — the CPUID bit
      alone is NOT enough; WRGSBASE the slot address, roundtrip-verified).
      Fixed-offset contract for the naked asm: gs:[0] = self ptr,
      gs:[8] = SYSCALL kernel-stack target, gs:[16]/[24] = entry scratch.
      MAX_CPUS = 8; logical index + APIC id stored per slot
- [x] **Per-CPU GDT/TSS** (`arch/gdt.rs`): every CPU builds + loads its
      OWN tables (`bring_up(cpu_index)`); the selector layout is fixed and
      identically REPLICATED (STAR constants stay valid machine-wide, with
      build-time debug_asserts against the appended order). Per-CPU TSS
      gives each CPU its own RSP0 + double-fault IST stack
- [x] **SYSCALL entry via gs:[8]** (`arch/syscall.rs`): the global
      TASK_KSTACK static and the rip-relative scratch statics are GONE —
      the naked entry loads the per-CPU registry (gs:[8]) and stashes
      user RSP/rax in per-CPU scratch (gs:[16]/[24]); USER_CS/USER_SS stay
      global constants (CPU-independent)
      `idt`: the APs' IDTR was never loaded — a first tick hit the
      real-mode zero IDTR and triple-faulted (`GP fault (vector<<3)|2`
      dump was the tell). `idt::ap_load()` commits the shared table per
      AP; the IDT itself stays one shared instance (selector-value
      entries are valid in every replicated GDT)
- [x] **AP bring-up** (commit 2, `arch/cpu.rs` + `apic.rs`): a
      position-independent trampoline page at phys 0x8000 — 16→32→64-bit
      walks with push/`retf` transitions (0xCB byte pinned: the assembler
      resolved `retf` to a 0x66-prefixed 32-bit return!), assemble-time
      layout contracts asserted in Rust next to the copy (balign 256
      sections), micro-GDT + handoff slots (cr3/stack/fn/rank/magic) in
      the page tail. INIT → 10 ms → SIPI ×2 (PIT channel-2 millisecond
      delays), then the BSP spin-waits on an online-magic slot the AP
      writes after ITS per-CPU init completes
      AP page tables: one shared tree — a 1-GiB identity low map (the
      trampoline's continuation) + VERBATIM kernel-half L4 copy (needs
      EFER.NXE alongside LME or every NX PTE #PFs with error 0xA!). APs
      run `gdt::bring_up`, `idt::ap_load`, per-CPU GS, `syscall::init`
      (the MSRs are PER-CPU — the AP's STAR/LSTAR were unset until
      re-programmed!), LAPIC bring-up on its own MMIO (per-CPU by
      hardware orientation), blank-idle park
- [x] **Pinned-at-spawn scheduler** (commit 3, `sched/mod.rs`):
      `Thread.owner` (spawn hands the pin round-robin over MADT-enabled
      CPUs, returned to the caller race-free); the global rotation
      statics (CURRENT/LAST_SERVED/MAIN_CTX/MAIN_FX/MAIN_TICKS) became
      the per-CPU `CPU_SCHED` table; rotation scans + handoffs filter by
      owner (foreign slots are tombstone-like deadweights otherwise);
      `reap()` is OWNER-REAP — a CPU frees only its own dead (the
      cross-CPU zombie race is closed by ownership, not locks)
- [x] **Per-CPU timer machine**: the LAPIC timer is armed PER CPU with a
      SHARE-SPLIT ICR (ticks-per-ms × online count) — N CPUs × 1/N Hz
      each keeps the machine-wide tick rate at ~1 kHz, so TICKS/1000
      seconds, the heartbeat and the tests' tick budgets survive. The APs'
      LVTs stay masked until their `arm_timer`; `boot_aps()` also arms on
      the single-CPU path (the -smp-1 hidden-hang caught by the suite)
- [x] **AP idle loop**: `enable_and_hlt` + own `reap()` — each CPU's
      slot-0 main parks with ITS interrupts enabled, its own naked timer
      switch rotates its own threads back into its own main context
- [x] **SMP exposure suite-wide**: the runner boots EVERYTHING at
      `-smp 2 -cpu max` (FSGSBASE needs -cpu max; QEMU's default model
      lacks it) — the 26 pre-existing tests all exercise the multicore
      paths; the threadexit reaper assertion now sums per-owner reaps
- [x] **`bin/test-smp.rs`**: online==2, MADT AP count, pin-RR
      distribution asserted from the spawn return (t1..t4 = 0,1,0,1),
      preemption accumulation (the four spinning threads' CPU-time ticks
      across both per-CPU rotations ≥ 4), full owner-reap drain to zero
- [x] **`bin/test-smpuser.rs`**: TWO ring-3 blobs — one pinned per CPU —
      each completing write/yield/scratch-mark/exit; per-owner tree walks
      reclaim both task trees; data frames × 2 return to the allocator
- [x] Docs synced (TODO/DESIGN/ROADMAP/README).

## Milestone 19 — SMP act 2: cross-CPU coordination (the clean base) ✅

The multicore base filesystem capabilities build on. **Kernel-half remaps are
mechanized (precise-INVLPG shootdown IPIs), the scheduler self-balances
(idle-CPU work stealing), and a stress kernel proves the machine closes
under concurrent load.** Suite: 30 QEMU boot tests, all `-smp 2`.

- [x] **IPI infrastructure** (`arch/apic.rs` + `arch/idt.rs`): a dedicated
      IPI vector (0xF8) with a lock-free x86-interrupt handler; per-CPU
      ack atomics; `send_ipi` (M18) gets its first real consumer.
      `send_fixed_ipi` (fixed delivery) works from ANY CPU. The handler
      takes NO locks (the deadlock rule: an IF=0 lock holder must still be
      able to ack a broadcast).
      `bin/test-ipi.rs` round-trips 1-VA and full-16-VA broadcasts end to
      end
- [x] **Precise-INVLPG shootdown** (`arch/mm/shootdown.rs`): the ICR carries
      only 8 bits, so the VAs ride in a static mailbox pool (8 request
      slots of 16 VAs — one heap-growth chunk fits one slot; a monotonic
      machine-global sequence counter closes the ABA window; slots are
      only reused after every target consumed their `seq`). Targets'
      `seen` values are per-CPU per-slot atomics the initiator spins on.
      `mm::shootdown_others()` — broadcast + wait, LOCK-FREE initiator
      (the deadlock rule refined: targets' handlers take no locks; all
      lock holds stay short + IPI-free — the caller must hold NO Rust spin
      lock across the broadcast; any IRQ state is fine).
      `map_kernel_page_broadcast` (map + local flush + one-VA broadcast)
      is the single-page primitive. Heap `grow()` batches: gated
      `map_page` of the chunk, one lock-free `shootdown_others` for every
      new VA (a 16-page chunk fills one mailbox slot), then `extend` —
      the "kernel half is map-only" M18 assumption MECHANIZED (naked
      paths never allocate → never reach the broadcast). The GROWING-conflict path now WAITS for
      the in-flight growth (IF=1 spin + watchdog) instead of failing the
      alloc into a null-abort — a stress essential (both CPUs hammering
      the heap otherwise abort randomly).
      Task-tree maps stay local (per-CPU CR3s); only kernel-half runtime
      changes broadcast
- [x] **Work stealing** (`sched/mod.rs`): idle CPUs (no runnable OWNED
      thread — the alternate-with-main pattern is NOT idle) steal under
      the THREADS lock, only slots provably NOT current on their owner
      (`owner_cpu.current != slot` is necessary but not sufficient). Steal
      = owner flip of a slot whose saved context is STABLE. The victim's
      naked tail publishes that flag only AFTER `mov rsp` off the task
      kstack (gs:[40] = the departed slot; timer, syscall, and page-fault
      tails all do it). The lock drops before that tail, so a one-tick
      delay is not the proof — a host-starved victim vCPU can still be
      unwinding the frame when the stealer's next guest tick arrives
      (two CPUs popping one frame; `test-treechurn` under a parallel
      suite). Entry stays deferred to the stealer's next rotation scan,
      which rides the saved context — all per-CPU switch-in machinery
      (kstack slot gs:[8], TSS.RSP0, CR3) is CPU-agnostic and slot-held.
      A `stolen_at` cooldown (~100 ticks) stops idle-CPU ping-pong; one
      steal attempt per idle pass; stealing correctness rides the
      existing THREADS-lock serialization (no new locks)
- [x] **`bin/test-smpstress.rs`**: phase A steal proof (spinner on the
      BSP + flash on the AP → the AP idles → steals; owner flipped + ticks
      accrued there + cooldown stick asserted); phase B two concurrent
      1-MiB growers (real GROWING-conflict waits + shootdown broadcasts
      counted); phase C dual-CPU hammering (alloc/free + full-page touch)
      + ring-3 blob lifecycle + EXACT frame-accounting closure (heap size
      unchanged, free_frames back to baseline exactly)
- [x] **`test-heapgrow` gains the shootdown marker** (it boots `-smp 2`
      and grows the heap — the broadcast path runs for real; asserts
      `broadcast_count() >= 1`)
- [x] **Clippy repo-wide works again** (pre-existing `manual_div_ceil`
      lint breakage in galexy-core/tar.rs — one-liner)
- [x] Docs synced (TODO/DESIGN: shootdown rules + steal protocol +
      concurrency model, ROADMAP, README).

## Milestone 20 — Files as capabilities ✅

The capability model meets a real resource. **A task `open`s a ramdisk
file by exact name and gets a private READ cap; `read` copies the next
bytes; `close` drops the slot.** Suite: 31 QEMU boot tests, all `-smp 2`.

- [x] **ABI** (`galexy-abi`): `open`=4 (the reserved slot), `read`=5,
      `close`=6. Errors `NotFound`=6 and `NoResource`=7. File indexes
      start at `FILE_CAP_BASE` (3), after null / console / self. The
      effective right is kernel grant ∩ handle snapshot
- [x] **Per-task table** (`sched`): 8 slots carved into `Thread` at spawn.
      `open` does not allocate — the syscall runs IF=0, and a heap grow
      there would broadcast a shootdown. Slots die on reap. Two tasks'
      index 3 are different opens
- [x] **`open` / `read` / `close`** (`sched/syscalls.rs`): exact ramdisk
      name (`banner.txt`, `hello`); `read` short-reads at 1 KiB and
      returns 0 at EOF; user buffers must be `USER_ACCESSIBLE` (a
      destination must also be writable) so a kernel address is not a
      buffer
- [x] **`bin/test-open.rs`**: missing name → NotFound, `banner.txt`
      bytes match, a WRITE-only forgery of the same index is
      AccessDenied, EOF returns 0, close then read is BadCap
- [x] **`galexy-rt`**: `open` / `read` / `close` wrappers
- [x] Docs synced (TODO/DESIGN/ROADMAP/README).

## Milestone 21 — A ring-3 shell ✅

The interactive shell is a user program. **It reads the keyboard
capability, writes the console, and `spawn`s ramdisk programs through
the loader capability.** The kernel keeps the status bar and performs
the ELF load on its own page table. Suite: 31 QEMU boot tests, all
`-smp 2`.

- [x] **ABI**: keyboard index `0x8000`, loader index `0x8001` (high
      reserved band, above file caps). `spawn`=7. `read` on the keyboard
      returns 0 when no key is waiting. `spawn` requires EXEC and does
      not return until the program has exited
- [x] **Park, don't clone a user page table** (`sched`): the syscall
      copies the name into one fixed slot and marks the caller
      `WAITING`. The main loop drains that slot with `spawn_program`
      (kernel CR3). Exit, including a ring-3 fault, wakes the waiter
- [x] **BSP-resident** (`no_steal`): the shell is pinned to CPU 0 and
      idle stealing skips it. The keyboard IRQ and the framebuffer stay
      single-consumer
- [x] **`crates/userspace/shell`**: line editing (backspace, form-feed
      clear), `help` / `about` / `run <program>`. The boot path spawns
      it instead of `shell::poll`. `shell::exec` remains for the
      in-kernel `run hello` test
- [x] Docs synced (TODO/DESIGN/ROADMAP/README).

## Milestone 22 — Query capabilities ✅

The ring-3 shell can see the machine again. **`stats`, `tasks`, and
`threads` are reserved caps; `read` copies a fresh text snapshot.**
Suite: 32 QEMU boot tests, all `-smp 2`.

- [x] **ABI**: indexes `0x8002` / `0x8003` / `0x8004`, next to the
      keyboard and the loader. READ required. Each `read` is a new
      snapshot (no cursor, so `0` means the caller asked for no bytes)
- [x] **No allocation on the syscall** (`sched/syscalls.rs`): the text
      is rendered into the staging array. Thread names are walked under
      `THREADS` without building a `Vec`
- [x] **Shell commands**: `stats`, `tasks`, `threads` print that text.
      A typed QMP test runs all three and checks `frames free:`,
      `thread-a:`, and `cooperative tasks:`
- [x] Docs synced (TODO/DESIGN/ROADMAP/README).

## Milestone 23 — Shutdown and reboot ✅

The ring-3 shell can turn the machine off or reset it. **`shutdown`
and `reboot` are a reserved power cap; the syscall programs the
firmware's PM1 / reset registers.** Suite: 34 QEMU boot tests, all
`-smp 2`.

- [x] **ABI**: index `0x8005`, `CapRights::POWER`, `power`=8. Operands
      are shutdown (0) and reboot (1). A return means the platform
      ignored the request (`Unsupported`)
- [x] **FADT + `_S5_`** (`arch/acpi.rs`): PM1 control ports, SMI enable,
      reset register. The DSDT scan accepts only `Name(_S5_, Package)`.
      A missing FADT is logged; the MADT is still required
- [x] **`arch/power`**: S5 write, then the PIIX4 port `0x604` if still
      up. Reset prefers the FADT register, then i8042 `0xFE`. Both run
      with interrupts off and print before the port write
- [x] **Shell**: `shutdown` and `reboot`. If the call returns, the
      shell says the machine stayed up
- [x] **`bin/test-shutdown` / `bin/test-reboot`**: QEMU exits, no panic
- [x] Docs synced (TODO/DESIGN/ROADMAP/README).

## Milestone 24 — Console sequences ✅

The framebuffer speaks a small terminal subset. **Tab, CR, and CSI
render on the screen; serial still gets the raw bytes. Text scrolls
above the status row.** Suite: 34 QEMU boot tests, all `-smp 2`.

- [x] **Charset** (`write`): tab `0x09`, CR `0x0d`, ESC `0x1b`, beside
      the bytes the shell already used. Anything else is still
      `BadValue`
- [x] **Parser** (`drivers/screen.rs`): fixed-size, under the screen
      lock, no heap. SGR 30–37 and 90–97, cursor `H`/`f`/`A`–`D`,
      erase `J` and `K`. A sequence may span two writes
- [x] **Status row**: the last row is not part of the text scroll. The
      bar is drawn with `out_plain`, so a half-read CSI sequence cannot
      swallow it
- [x] **`bin/test-screen`**: tab column, CR, red SGR, cursor place,
      erase leaves the status marker, one text scroll, and the raw
      CSI bytes on COM1
- [x] Docs synced (TODO/DESIGN/ROADMAP/README).

## Milestone 25 — List the ramdisk ✅

The shell can see what it can run. **`ls` reads a reserved files
cap; the snapshot is the archive's regular names, one per line.**
Suite: 34 QEMU boot tests, all `-smp 2`.

- [x] **ABI**: index `0x8006`, READ, same high band as the other query
      caps. No new syscall. Each `read` is a new snapshot
- [x] **No allocation on the syscall**: `TarCursor` walks names into
      the stack buffer. An empty archive is still one newline, so a
      positive `len` does not come back as `0`
- [x] **Shell**: `ls`. The existing query typing test also types `ls`
      and checks `banner.txt` and `hello`
- [x] Docs synced (TODO/DESIGN/ROADMAP/README).

## Milestone 26 — Reuse thread slots ✅

The table still holds 64 records, and a freed one is handed out again.
**Names live in the slot, so `run` no longer leaks a string per spawn.**
Suite: 35 QEMU boot tests, all `-smp 2`.

- [x] **Name buffer**: 64 bytes on the thread, copied at spawn. The
      kernel shell and `drain_spawn` drop their `String` when the call
      returns
- [x] **Reuse in place**: a `Freed` slot is overwritten when no CPU's
      `current` is that index and `CTX_STABLE` is set. Stacks and the
      FXSAVE area are still freed by the owner first. Steal rules are
      unchanged, and live indexes do not move
- [x] **`bin/test-reuse`**: 80 short threads exit, one after another,
      and a thread named `keeper` is still listed
- [x] Docs synced (TODO/DESIGN/ROADMAP/README).

## Milestone 27 — Scratch files ✅

The tar stays immutable. `open` still grants READ on an archive entry.
**`create` adds a name in a fixed table and returns a cap that can be
written.** Suite: 36 QEMU boot tests, all `-smp 2`.

- [x] **`create` = 9**: eight files, 64-byte names, 256-byte buffers.
      No heap on the syscall path. The cap has READ and WRITE. `close`
      drops the task's handle; the bytes stay until reboot
- [x] **`write`** on that cap appends into the buffer (a read still
      starts at the beginning). A tar name, or a second `create` of
      the same scratch name, is `Unsupported`. A full scratch table
      or a full per-task file table is `NoResource`
- [x] **`bin/test-scratch`**: create, write, read back, `banner.txt`
      stays the archive copy, and the ninth scratch file is
      `NoResource`
- [x] Docs synced (TODO/DESIGN/ROADMAP/README).

## Milestone 28 — Clone the kernel page table ✅

A new program gets its own page table, copied from the kernel root
cached at boot. **A child cannot inherit another task's user
mappings.** Suite: 37 QEMU boot tests, all `-smp 2`.

- [x] **`FreshL4`** copies `kernel_cr3()`, the root cached at init.
      The active CR3 is not the source
- [x] **The load stays on the main loop.** The loader allocates, and
      a syscall runs with interrupts off. `spawn` still drains there
- [x] **`bin/test-cloneroot`**: a user page is mapped into one table,
      that table is installed, and the next fresh table does not
      contain the page
- [x] Docs synced (TODO/DESIGN/ROADMAP/README).

## Milestone 29 — Core utilities ✅

The ring-3 shell can print, read, and write scratch files, and walk
directories on the Milestone 27 table. `rm`, pipes, `mv`, `cp`, globs,
and a real disk stay out. Suite: 38 QEMU boot tests, all `-smp 2`.

- [x] **Shell only**: `echo` prints its arguments. `cat <name>` opens,
      reads, and writes the console. Text files work (`banner.txt`).
      A binary such as `hello` still fails the console charset check
- [x] **`touch`, `echo >`, `echo >>`**, then `cat` of that name. A tar
      name cannot be replaced. `create`'s third argument is `1` to
      empty an existing scratch file; any other value still refuses a
      second create
- [x] **Directories on that table**: `mkdir`, `cd`, `cd ..`, and `ls`
      of the current directory. The shell keeps the current path.
      Archive files stay at `/`. `run hello` stays a ramdisk program
      name, not a path
- [x] A boot test covers `cat banner.txt`, `mkdir` / `cd` / `ls`, and
      a create-write-read of a scratch file
- [x] Docs synced (TODO/DESIGN/ROADMAP/README).

## Milestone 30 — Remove scratch names ✅

`rm` frees a scratch file or an empty directory so the eight slots can
be used again. A directory that still has a child stays. A tar name
cannot be removed. Suite: 39 QEMU boot tests, all `-smp 2`.

- [x] **`remove` = 10**: the path names a scratch file or an empty
      directory. The slot is freed. An open cap on that file becomes
      `BadCap`. A ramdisk name, or a directory with a child, is
      `Unsupported`. A missing path is `NotFound`
- [x] **Shell**: `rm <name>` in the current directory. `rm box` while
      `box` still holds a file says the directory is not empty
- [x] **`bin/test-rm`**: remove, a stale cap, a tar name, a missing
      name, a non-empty directory, then eight new files and a ninth
      `NoResource`
- [x] Docs synced (TODO/DESIGN/ROADMAP/README).

## Milestone 31 — Launch by name ✅

Typing a ramdisk program name starts it. The new task is granted the
console only. The shell keeps the keyboard, the loader, the query caps,
and power. Suite: 39 QEMU boot tests, all `-smp 2`.

- [x] **No `run` verb**: a single token that names an ELF is spawned.
      `hello extra` is not a launch. `banner.txt` is `Unsupported`
- [x] **Grants**: recorded on the task at spawn. Console `write`,
      keyboard `read`, `spawn`, query `read`, and `power` require the
      matching grant. The boot shell receives the launcher set. A
      program started from the shell receives the console only
- [x] Typing `hello` on BIOS and UEFI still prints the program's line.
      `shell::exec("hello")` drives the same kernel-shell path
- [x] Docs synced (TODO/DESIGN/ROADMAP/README).

## Milestone 32 — Shell supervisor ✅

A utility runs as its own task. `spawn` returns once that task is
loaded, so the prompt comes back while it runs. A shell fault loads a
new shell; other tasks keep running. Suite: 39 QEMU boot tests, all
`-smp 2`.

- [x] **`spawn` returns at load**: the caller is parked only until the
      main loop has loaded the ELF. The child's exit wakes nobody.
      `r8`/`r9` are an argument of at most 256 bytes. `r10` bit 0 adds
      the query grant. The child always has the console. Keyboard, the
      loader, and power stay with the shell
- [x] **Utilities**: `echo`, `cat`, `touch`, `mkdir`, `rm`, and `ls` are
      ramdisk programs. The shell still owns the current directory and
      composes the path. `cd` and the power and status commands stay in
      the shell
- [x] A shell fault loads `shell` again. The BIOS typing test starts
      `linger`, types `crash`, sees the new prompt, and still sees `beat`
- [x] Docs synced (TODO/DESIGN/ROADMAP/README).

## Milestone 33 — One console per F-key ✅

F1–F12 each show a saved text grid and a shell. The keyboard interrupt
records the switch. The main loop paints it. Suite: 40 QEMU boot tests,
all `-smp 2`.

- [x] **Twelve grids.** A console write records characters on the task's
      TTY. Pixels change only while that TTY is visible. The status bar
      stays on the last row. COM1 mirrors the visible TTY
- [x] **Keys follow the screen.** F1–F12 are not typed characters. Each
      TTY has its own queue. A background shell's `read` does not take
      the foreground's keys
- [x] **One shell per key,** pinned to the BSP with the launcher grants.
      F1 stays named `shell`. A fault loads that shell again. A program
      started on a console keeps writing it
- [x] `bin/test-screen` hides a glyph and restores it, including a write
      that happened while it was hidden. The typing test runs `echo hi`
      on F2, then a key on F1
- [x] Docs synced (TODO/DESIGN/ROADMAP/README).

## Milestone 34 — galfs tokens ✅

Each person has one root. `/Desktop` is yours; `/dan@Desktop` is
dan's. A token names an object and its rights. Suite: 41 QEMU boot
tests, all `-smp 2`.

- [x] **Objects and actors**: 32 fixed objects replace the scratch
      table. Boot creates actor `alex`. Shells and test blobs hold a
      full token on alex's root. Spawn copies the parent's tokens
- [x] **Paths**: optional leading `/`; first component may be
      `owner@name`. Token checks on open, create, write, remove, and
      the files snapshot. No covering token is `AccessDenied`
- [x] The shell accepts `/Desktop` and `/dan@Desktop` for `cd` and the
      utilities. Existing mkdir/echo/rm/ls typing still works on alex
- [x] `bin/test-galfs` denies `/dan@Desktop` until a list+read token is
      installed, then lists and opens it
- [x] Docs synced (TODO/DESIGN/ROADMAP/README).

## Milestone 35 — grant syscall ✅

A task that holds rights on an object can install a token on another
live user task. Suite was 41 QEMU boot tests (`test-galfs` extended).

- [x] **Syscall `grant`=11**: path + rights (`TOKEN_*`) + target task
      name. Caller must hold every bit being granted. Same-object tokens
      merge rights. Missing path or task is `NotFound`
- [x] Shell builtin `grant <rights> <path> <task>` (`r`/`w`/`l`/`c`/`x`)
- [x] `bin/test-galfs`: dan grants `/Desktop` list+read to `reader`;
      reader opens `/dan@Desktop/secret`
- [x] Docs synced (TODO/DESIGN/ROADMAP/README).

## Milestone 36 — revoke, pipes, seek, mv/cp ✅

Complete the share path and a few utilities. Suite: 43 QEMU boots.

- [x] **`revoke`=12**: same layout as grant; clears rights on the
      target's exact-object token. Shell `revoke <rights> <path> <task>`
- [x] **Boot actor `dan`**: Desktop at init; F2's shell (`shell2`) gets
      dan credentials so grant works from the console
- [x] **`pipe`=13 / `give`=14**: anonymous pipe with read+write caps;
      `give` moves an open to another live task. `bin/test-pipe`
- [x] **`seek`=15**: SET/CUR/END on archive and galfs opens. `bin/test-seek`
- [x] **`cp` / `mv`** ramdisk utils (mv is copy then remove)
- [x] `bin/test-galfs` proves grant then revoke
- [x] Docs synced (TODO/DESIGN/ROADMAP/README).

## Milestone 37 — user management ✅

Actors are accounts. Suite: 44 QEMU boots.

- [x] **Syscall `user`=16**: ops whoami / users / add / del / su
- [x] Shell: `whoami`, `users`, `useradd`, `userdel`, `su`
- [x] Add/del require admin's root; su needs admin / born-admin return /
      ALL on the target (Milestone 40 drops kept tokens across su)
- [x] `bin/test-users` covers the happy path and access checks
- [x] Docs synced (TODO/DESIGN/ROADMAP/README).

## Milestone 38 — disk-backed galfs ✅

The table lives on the primary IDE slave when QEMU attaches one.
Suite: 45 QEMU boots.

- [x] **ATA PIO** (`drivers/ata.rs`): LBA28 read/write on primary slave
      (index=1). Absent slave → galfs stays RAM-only (existing suite)
- [x] **GALF image**: 24 sectors at LBA 0; load-or-format in `galfs::init`;
      sync after create/remove/append/useradd/userdel
- [x] `bin/test-galfs-disk` + runner `boot_with_galfs`: write on boot 1,
      verify on boot 2 with the same data image (boot drive still snapshotted)
- [x] Docs synced (TODO/DESIGN/ROADMAP/README).

## Milestone 39 — hardened galfs (crash-safe + capacity) ✅

Make the on-disk table production-shaped for a single-seat console.
Suite: 46 QEMU boots.

- [x] **GALF v2 dual slots**: generation + IEEE CRC-32; sync writes the
      inactive slot then `FLUSH CACHE`. Load picks the newest valid slot;
      structural validation rejects corrupt-but-checksum-ok images
- [x] **Capacity**: 16 actors, 64 objects, 512-byte files; alex and dan
      each get Desktop at format
- [x] **userdel**: refuses open caps on the actor's objects; drops tokens
      that named them
- [x] **Interactive persistence**: `cargo run` attaches `galfs.img` as
      IDE slave (boot drive still snapshotted)
- [x] `galfs_disk_recovers_from_corrupt_slot` host-corrupts the newest
      slot between boots
- [x] `galexy-core::crc32` host-tested
- [x] Docs synced (TODO/DESIGN/ROADMAP/README).

## Milestone 40 — shell and identity cleanup ✅

Default seat is `admin` only. Suite: 46 QEMU boots.

- [x] **Boot actor `admin`**: format creates admin + Desktop; alex/dan
      removed. GALF disk version 3. All shells start as admin
- [x] **`su` isolation**: replace tokens with ALL on the target; born-admin
      seats may return with `su admin`; shell resets cwd on su
- [x] **`SPAWN_WAIT`**: shell utilities park until the child exits (fixes
      `ls` needing an extra Enter). Bare launches (`hello`, `linger`) do not
- [x] **TTY cursor**: console writes save the focused TTY cursor so the
      input line stays visible after status-bar / focus churn
- [x] **Prompt**: `user@galexy>` / `user@galexy:/path> ` (whoami each draw)
- [x] Tests/docs: `test-users`, `test-galfs`, `test-rm`, `test-galfs-disk`

## Milestone 41 — spawn hardening ✅

Stop nested-shell loops and tighten spawn policy. Suite: 47 QEMU boots.

- [x] **Reserved names**: user `spawn` of `shell`…`shell12` is `Unsupported`
      (F-key consoles only). Shell prints `shell: reserved (use F1-F12)`
- [x] **Unique live names**: spawning a name that is already running/waiting
      is `NoResource` (SPAWN_WAIT wakes by name)
- [x] **Keyboard denied exits**: a shell without the keyboard grant exits
      instead of spinning "read: keyboard denied"
- [x] Typing e2e: `shell_nested_spawn_refused_e2e`

## Milestone 42 — password auth + least privilege ✅

Passwords authenticate; tokens authorize. See `docs/AUTH.md`. Suite grows.

- [x] **AUTH.md**: password login + access-card tokens (no disk encryption yet)
- [x] **GALF v4**: actor salt+hash; default admin password `admin`
- [x] **`login` / `passwd` / `useradd <name> <pass>`** syscalls + shell
- [x] **F2–F12 guest** seats (no power); F1 stays admin at boot
      *(superseded: every seat now boots logged out; see login-on-boot)*
- [x] **Spawn**: utilities inherit tokens; bare programs get empty tokens
- [x] **Console budget**: 512 bytes/tick short-write (bounds linger floods)
- [x] **`crash` omitted from `help`** (test seam kept)
- [x] Actor-root path `/eve@/` for granting login cards

Open follow-ups moved into Milestones 43–52 (review readiness).

## Phase — Review readiness (systems-engineer bar)

Milestones below prep galexy.os for an external systems review: auth that
survives a stolen disk image, a filesystem usable beyond demos, and kernel
edges that a reviewer will poke. **Ten milestones (43–52)** — each keeps
the full former checklist as subsections (nothing dropped). Order is
dependency-aware; each milestone must leave the suite green.
Conventions: `docs/STYLE.md`. Process **init / seats** land in Phase 6
(53–55) after `review-rc1`; Milestone 47 ships the **process-Cap**
foundation (not a Unix PID ABI).

---
## Milestone 43 — Auth hardening ✅

Passwords prove identity; seats and spawns stop oversharing. Includes
crypto, no-echo prompts, session hygiene, least privilege, and monotonic
time for lockout/idle.

### Password crypto (KDF + random salts)

Replace demo hashing before any other auth work depends on the on-disk shape.

- [x] **CSPRNG**: `arch::rand` — RDRAND with tick-mixed xorshift fallback
      (documented). Used for salts; later AEAD nonces too
- [x] **Random salts**: `useradd` / `passwd` / format fill 8-byte salts
      from the CSPRNG; `salt_from_seed` test-only in `galexy-crypto`
- [x] **Real KDF**: PBKDF2-HMAC-SHA256 in `galexy-crypto` (10 000
      iters — debug-QEMU budget; raise later); GALF **v5** (same 8+16
      on-disk widths; v4 images refused).
      Argon2id deferred until a dedicated KDF stack (12 fat kstacks
      broke multi-seat boot)
- [x] **Constant-time verify** retained; host unit tests for wrong /
      truncated password and distinct salts for the same password
- [x] **Docs**: `AUTH.md` names the KDF + parameters; CRC mix retired
- [x] **Password policy (minimal)**: reject empty passwords; max 64
      bytes (syscall staging); ASCII graphic + space
- [x] **Wipe**: zero password staging buffers after login/useradd/passwd;
      wipe derived-key scratch after verify; host wipe unit test
- [x] Suite: `test-users` + galfs (+ disk) green on GALF v5
- [x] **Follow-up**: Argon2id waived — PBKDF2-HMAC-SHA256 stays. A
      dedicated KDF stack would need its own arena; 12 fat kstacks broke
      multi-seat boot. Not a layout change.

### Interactive secrets (no-echo prompts)

Passwords must not appear in the shell line, COM1 mirror, or argv.

- [x] **Shell secret read**: `read_line(..., secret)` echoes `*`;
      Backspace works; cleartext never passed to `write_console`
- [x] **`login` / `passwd` / `useradd`**: interactive prompts when args
      omitted (`login eve` → `Password:`). `passwd` always prompts
      masked `Password:` + `Confirm:` (no inline secret). Inline
      `login eve secret` kept for scripts; typing e2e covers masks
- [x] **Serial policy**: secret mode only writes `*` (COM1 mirrors
      `write_console` on the visible TTY — no cleartext path)
- [x] **Abort**: Esc or Ctrl-C cancels a password prompt (`MapLettersToUnicode`)
- [x] **Length cap**: overlong input → `password too long` / `input too long`;
      buffer wiped; no silent truncate
- [x] Typing e2e: login screen + CLI `login admin` mask; serial has no
      cleartext after `Password: `
- [x] **Kernel** (optional follow-up): waived. Interactive prompts
      already keep secrets out of the shell line and COM1. A scratch
      password syscall is not required for the review gate.

### Session hygiene

Make seats behave like accounts, not permanent admin shells.

- [x] **Login on every boot seat**: F1–F12 start logged out (no guest
      account); login screen `Galexy.OS v… (ttyN)` + masked password
- [x] **`logout`**: clear tokens, `fs_root = none`, pre-login grants,
      reset cwd; return to the login screen
- [x] **Pre-login grants**: console + keyboard only (no loader / query /
      power) until `login`; admin login restores power
- [x] **Force admin password change** (shell): login as `admin`/`admin`
      sets a seat flag; only `passwd` / `help` / `whoami` / `logout` until
      `passwd` succeeds. Typing e2e clears the default before other cmds.
- [x] **Kernel must-change**: bit 15 of the actor object quota (masked
      out of quota math). Set while `admin`/`admin` is still the
      password; `passwd` clears it. Create/write/remove/rename/truncate/
      grant/share/`useradd`/`userdel`/`su` return `AccessDenied`.
      `bin/test-mustchange`
- [x] **Login lockout**: after 5 failures per actor and per TTY, further
      `login` attempts return `Locked` for 5 s (`timer_ticks`). Count is
      on the serial audit line (`fails=N`) and `stats` (`lockouts:`).
      Unknown names count only against the TTY. RAM-only (reboot clears).
- [x] **Remove `crash` from production shells**: `crash-seam` feature.
      The `galexy-os` ramdisk omits it. Supervisor e2e boots
      `galexy-os-crashseam` (same kernel, shell rebuilt with the feature)
- [x] **Idle timeout**: 5 min (`IDLE_LOGOUT_MS`) with no keys on a
      logged-in F-key shell locks the seat (the password opens it).
      Other tasks keep running. `bin/test-idle` backdates
      `last_input_tick` and checks a logged-in `probe` still syncs
- [x] **Session id / generation**: `NEXT_SESSION` bumps on login, `su`,
      and logout. Serial: `[auth] session login user=… gen=N tty=K`
- [x] Tests: lockout trips (`bin/test-lockout`, host `LoginLockout`)
- [x] Tests: must-change blocks `touch` until `passwd`
      (`bin/test-mustchange`)

### Least-privilege seats & spawn

Tighten who can run code and what cards they carry.

- [x] **Pre-login without loader** (ships with login-on-boot)
- [x] **Narrow admin operator bypass**: `token_allows` no longer
      succeeds for admin root. `useradd` / `userdel` / `passwd <other>`
      stay admin-only. Foreign trees need a card, or `su` (installs ALL
      on that root and logs a session line). No separate impersonate op
- [x] **Spawn rights attenuation**: `SPAWN_INHERIT` / `SPAWN_WAIT`
      copy the parent tokens. `r10` bits 8..15, when non-zero, AND each
      token's rights (`SPAWN_RIGHTS_BITS`). Mask 0 keeps the full set.
      Bare spawn stays empty-token
- [x] **Ramdisk trust note**: `AUTH.md` — every SPAWN_WAIT / INHERIT
      binary is trusted code with the caller's cards. Milestone 51
      signs/measures later
- [x] **Login cards**: `/eve@/` ALL is a card on eve's root (`AUTH.md`).
      `TOKEN_ONCE` (bit 7) is revoked on the first card-based `su`
      (`[auth] card once … revoked`)
- [x] Update `test-galfs`: admin listing `dan@` without a card fails.
      Share tests push an explicit card before `dan@Desktop`
- [x] Docs: `AUTH.md` operator model matches the card requirement

### Timekeeping for auth and audit

Lockout and idle logout need a trustworthy clock source.

- [x] **Monotonic time**: `timer_ticks()` (1 tick ≈ 1 ms); LAPIC
      one-shot deadlines advance it by the armed window (tickless idle)
- [x] **Wall clock (optional)**: waived. No CMOS/UEFI clock. Audit
      lines use monotonic `timer_ticks` only
- [x] **Lockout cool-down** wired to monotonic `timer_ticks` (absolute
      deadline; `test-lockout` waits it out). Reboot clears RAM state.
- [x] **Idle lock** wired to monotonic `timer_ticks` (5 min, see above)
- [x] **Timeout helpers**: `test_backdate_input` injects ticks on the
      same `timer_ticks` clock (`bin/test-idle`). No QEMU accel flag
      (TCG stays the suite default)
- [x] **Tickless idle (MVP)**: LAPIC one-shot — preempt quantum when
      busy, next-second wake when idle (`arm_timer_for_load`); sleep
      queues / next-sleeper arming → **Milestone 56** ✅
- [x] Docs: time model for reviewers — SCHEDULING.md (M56); policy freeze
      **Milestone 58** ✅

## Milestone 44 — Sealed GALF (disk encryption) ✅

Protect the ATA image at rest (password hashes and file bytes).

- [x] **Threat model paragraph** in `AUTH.md`: stolen `galfs.img` /
      disk; cold boot out of scope initially
- [x] **Wrapping**: KEK = PBKDF2(volume passphrase); wrap a random
      32-byte volume key (ChaCha20-HMAC) into the GALF **v6** header
- [x] **Payload encryption**: ChaCha20-HMAC-SHA256 Encrypt-then-MAC over
      the actor/object blob; CRC of ciphertext kept as a cheap pre-check
- [x] **Header AAD**: magic + version + generation bind the wrap and
      payload tags (slot splice rejected)
- [x] **Boot unlock (bring-up)**: auto-unlock with `VOLUME_PASSPHRASE`
      (`galfs`); sync refused while locked
- [x] **Test**: `test-galfs-disk` round-trip; host asserts `persist-ok`
      is absent from raw `galfs.img` bytes
- [x] **Interactive unlock**: production boot leaves the volume locked
      (`set_auto_unlock(false)`). An empty image asks the operator to
      choose a passphrase and confirm it (`USER_UNLOCK` formats). A
      sealed image prompts `Volume passphrase:` before `Login as:`.
      There is no production passphrase to type on a fresh disk.
      `volpass` (`USER_VOLPASS`, admin) re-wraps the volume key.
      A wrong passphrase logs `[galfs] unlock failed; RAM-only`, does
      not mark the disk corrupt, and `sync` returns `Unsupported`.
      Login is refused while the volume is locked. An empty line
      stays on the passphrase prompt.
      Test kernels and disk harnesses keep auto-unlock with
      `VOLUME_PASSPHRASE` (`galfs`). `bin/test-unlock`
- [x] **Key wipe**: last logout and the power path sync, then zero the
      volume key and stored passphrase (`[galfs] volume key wiped`).
      The next login screen prompts again. Residual cold-boot RAM
      remanence is accepted (`AUTH.md`)
- [x] **Poly1305 follow-up**: waived. The v6 tag is already 16 bytes,
      but the MAC is HMAC-SHA256, not RFC 8439 Poly1305. Swapping the
      MAC without a version bump would fail `open` on every sealed
      image and look like corruption. A later layout bump can cut over
- [x] Explicit non-goal: per-file keys, secure erase, TPM seal
      (documented in `AUTH.md` / `GALFS.md`)

## Milestone 45 — galfs for real usage ✅

Capacity, operations, durability, and multi-user sharing.

### galfs capacity & on-disk layout

GALF **v11**: 32 actors / 128 objects / 256×512 block pool / 8 directs +
single indirect (32 KiB max file) + per-actor quotas + durable shares.

- [x] **Sizing plan** in `DESIGN.md` / `GALFS.md`: 32 actors, 128 objects,
      256 blocks × 512, 8 directs + single indirect/file, depth 8 — still
      no heap on IF=0
- [x] **GALF version bump**: v8 header carries actor/object/block counts;
      refuses older images; **v9** quotas; **v10** shares; **v11**
      single-indirect + 32 KiB max (`len` stays u16)
- [x] **Block store (direct + single indirect)**: shared pool + 8 direct
      pointers + one indirect block of u16 indexes; empty files cost one
      inode; sealed payload includes bitmap+blocks
- [x] **Larger files (to 32 KiB)**: multi-block append/read/truncate across
      direct and indirect; `bin/test-indirect`; double-indirect still open
- [x] **More opens**: keep **8** per-task opens (`MAX_OPEN_FILES`) —
      intentional for the IF=0 syscall path (no heap / shootdown on
      `open`); documented in `DESIGN.md` / `GALFS.md` (raise later with
      a non-blocking growth plan)
- [x] **Stress test (objects + blocks)**: `test-scratch` / `test-rm` /
      `test-blocks` fill to exhaustion and reuse after remove
- [x] **Free-block bitmap**: in-image bitmap; validate_table rejects
      leaks/duplicates (host fsck tool still open)
- [x] **Shared on-disk defs**: `galexy-galf` holds layout constants +
      decode/check; kernel asserts matching magic/version/sizes (explicit
      little-endian encode already); fuller `zerocopy` share still open
- [x] Suite growth: object + block + indirect capacity under QEMU;
      fragmentation / double-indirect still open

### galfs operations for real usage

Fill semantic gaps reviewers expect from a small FS.

- [x] **`rename` / `mv` in-FS**: `Syscall::Rename`; shell `mv` tries rename
      first (copy+remove fallback)
- [x] **`truncate` / set-size**: `Syscall::Truncate` on a file cap; shrink
      frees blocks; grow zero-fills; `create` replace flag unchanged
- [x] **`stat`-shaped query**: `Syscall::Stat` → [`STAT_LEN`] buffer (kind,
      size, owner, held rights); shell `stat` util
- [x] **Directory read**: keep **files snapshot** only (`FILES` cap /
      `ls`); `open` on a directory stays `Unsupported` (documented)
- [x] **Write cursor**: galfs `write` is positional at the cursor
      (Milestone 70); `seek` moves the cursor `read` and `write` share
- [x] **Empty-dir rules / non-empty `userdel`**: refuse non-empty delete
      (unchanged); no recursive `rm -r` — document in `GALFS.md`
- [x] **Hard links / symlinks**: non-goal for review (documented in
      `GALFS.md`; no link syscall)
- [x] **Sparse files**: non-goal — truncate grow allocates zeroed blocks
- [x] **Name charset**: alphanumeric plus `.` `_` `-`; reject `.` / `..`
      (documented; existing `component_ok`)
- [x] Tests: `test-ops`; `DESIGN.md` / `GALFS.md` syscall notes updated

### galfs durability, sync, and recovery

Dual-slot CRC is a start; make failure modes explicit and operable.

- [x] **Sync policy**: every successful mutate that changes the table
      syncs the inactive slot + flush; `Syscall::Sync` is an explicit
      barrier (shell `sync`); RAM-only is a successful no-op
- [x] **Dirty / generation UI**: boot serial names loaded slot + gen;
      `(recovered from bad sibling)` when a newer slot failed; recovery
      counter in `galfs::recoveries()`
- [x] **Live `fsck` smoke**: `bin/test-fsck` runs `validate_table` after
      create / multi-block write / truncate / remove (host offline fsck
      tool still open)
- [x] **Host `fsck` tool**: `crates/galexy-galf` shared layout + unlock;
      `galfs-fsck` CLI reports orphans / bad parents / leaked blocks /
      both-corrupt (repair-into-new-slot still open); runner checks a
      guest-written image
- [x] **Corrupt-slot recovery**: runner breaks the newest slot's AEAD tag;
      verify boot recovers from the older sibling
- [x] **Crash injection**: `boot_with_galfs_crash` kills QEMU after the
      guest prints `[test-crash] mutating` and before that commit
      returns. The next boot loads a consistent slot (`keep` survives,
      the in-flight `drop` does not). `bin/test-crash`
- [x] **Refuse silent format**: both slots fail with GALF magic →
      galfs unavailable (`DISK_CORRUPT`); no RAM invent of admin;
      `bin/test-galfs-corrupt` + runner both-corrupt harness
- [x] ATA errors: status and timeout failures log `[ata] I/O error` /
      `[ata] I/O timeout` and return `Unsupported` (no panic). A missing
      slave takes the same error. `bin/test-ata`
- [x] **Torn-write test**: host zeros newest slot from mid-sector (keeps
      `GALF` magic); guest recovers from older sibling
      (`boot_with_galfs_torn` + `galfs_disk_recovers_from_torn_write`)
- [x] **Idempotent mutate**: `bin/test-galfs-idempotent` + recover harness —
      duplicate create is `Unsupported`, remove+recreate+sync advances
      gen, `fsck_ok` holds

### galfs sharing, quotas, and cards

Multi-user usage beyond one admin and ad-hoc grants.

- [x] **Per-actor quotas**: max objects + max bytes on each actor (GALF
      v9); defaults for new users; admin unlimited; `NoResource` on
      create/append/truncate/cross-actor rename when exceeded;
      `USER_QUOTA` / `USER_SETQUOTA`; shell `quota` / `quota set`;
      `bin/test-quota`
- [x] **Token table UX**: shell `tokens` + `USER_TOKENS` lists the
      current task's cards (path + rights letters)
- [x] **Grant to actor vs task**: live `grant`/`revoke` stay task-scoped;
      durable home shares are GALF v10 (`Share`/`Unshare` syscalls, shell
      `share`/`unshare`, 32 share slots, re-applied in `install_session`);
      `bin/test-shares`
- [x] **Revoke on userdel**: clears durable shares naming the deleted
      actor or its removed objects (open-cap refuse already landed)
- [x] **Path canonicalization**: reject `.` / `..`; overlong components,
      max depth, embedded NUL, non-ASCII, empty/double separators;
      byte names only (`bin/test-paths`; documented in `GALFS.md`)
- [x] Sharing e2e (durable): `bin/test-share-disk` + `boot_with_galfs`
      records a share, reboots, `apply_shares` reinstalls the card; host
      fsck sees a used share slot (live grant/logout still covered by
      `test-galfs` / session clear)
- [x] **Confused-deputy tests**: LIST-only cannot `share` WRITE; cannot
      share a path without a covering card; missing path `NotFound`
      (`bin/test-cards`; same `resolve_and_check` bar as `grant`)
- [x] **Token / share slot exhaustion**: full table → `NoResource`;
      revoke/unshare frees a slot; maxima documented (`TOKEN_SLOTS`=8,
      `SHARE_SLOTS`=32); `bin/test-cards`

## Milestone 46 — Storage stack ✅

Reviewers will ask how storage grows past QEMU's secondary IDE. Every
box below landed; modern virtio (PCI capabilities, MSI-X) landed in
Milestone 65. IRQ completion landed in Milestone 64.

- [x] **Device abstraction**: `BlockDevice` trait (read/write sectors,
      flush, capacity) with ATA PIO `PrimarySlave` as the first impl;
      galfs uses only `disk()` → trait (no raw `ata::` I/O)
- [x] **Primary IDE / virtio-blk**: `drivers/virtio_blk` (legacy PCI) +
      `boot_with_galfs_virtio`; `cargo run` defaults to virtio-blk-pci
      (`GALEXY_GALFS_IDE=1` keeps the IDE slave); galfs prefers virtio
      when present
- [x] **Identify / capacity**: IDENTIFY words 60–61 / 100–103 →
      `capacity_sectors()`; galfs gates on ≥ dual-slot size; out-of-range
      LBA → `BadValue`; `disk_capacity_sectors` + `bin/test-galfs-disk`
- [x] **Flush discipline**: FLUSH CACHE on every slot commit; runner
      `boot_with_galfs_cache` + `galfs_disk_persists_writeback_cache` /
      `_none_cache` (also `writethrough` default)
- [x] **Optional**: simple partition offset — `set_disk_lba_base` /
      `DISK_PART_LBA` (2048); `bin/test-galfs-part` +
      `galfs_disk_persists_partition_offset`
- [x] **Write barriers**: whole sealed slot (data + metadata) then
      flush then publish gen — documented in `GALFS.md`
- [x] **Hot-unplug / missing disk**: boot without slave stays RAM-only;
      too-small disk logged + RAM-only; no panic
- [x] Docs: how `cargo run` attaches storage (`README` + `GALFS.md`)
- [x] Disk backend matrix in runner tests: IDE (writethrough / writeback /
      none) + virtio-blk-pci persistence e2e

## Milestone 47 — Process, ABI & capabilities ✅

What a non-toy program and a forged Cap will hit. This milestone lays the
**clean-slate process foundation**: tasks are kernel objects addressed by
**process Caps** (wait / kill / transfer), not global PIDs. Userspace
**init** and seat supervision are Phase 6 (Milestones 53–55).
Plan: `docs/PROCESS.md`. Style: `docs/STYLE.md` → Process model and init.

### Process identity (Cap foundation)

Today: names + slots. Target: **spawn returns a Cap to the child** —
same discipline as files. Optional debug ids for listings only.

- [x] **Design note** in `DESIGN.md`: why not PIDs as ABI (guessable
      global namespace); spawn-not-fork; process Cap rights; debug id vs
      Cap; parent + Cap transfer on orphaning; zombie until Cap-wait
- [x] **Process Cap rights** in `galexy-abi`: `PROC_WAIT` /
      `PROC_KILL` / `PROC_TRANSFER` / `PROC_INSPECT` / `PROC_PARENT`
      (bits 6–9); attenuation same intersection rule as file Caps
      (`DESIGN.md` + abi docs)
- [x] **`spawn` returns a child Cap** to the caller (`galexy-rt` + shell);
      without the Cap you cannot wait or kill that task
- [x] **Self Cap**: `SELF_INDEX` + `PROC_INSPECT`; `read(self)` →
      `id=… name=… state=…` (`test-selfcap`); no `getpid`
- [x] **Debug id (optional)**: monotonic KOID-style number for `tasks` /
      serial only; **no** `open_process(debug_id)` syscall
- [x] **Parent pointer** on every task; until init exists, kernel-spawned
      roots use parent “kernel”; Milestone 53 makes init the orphan root
- [x] **Exit status**: Cap-wait delivers the child’s exit code; shell
      `echo $?` prints last Cap-wait status
- [x] **Wait by Cap**: `wait(cap)` + shell Cap-wait via `SPAWN_INHERIT`;
      `SPAWN_WAIT` remains a convenience (Cap installed, park until exit);
      **no wait-by-name or wait-by-pid ABI** (STYLE)
- [x] **Wait/reap hygiene** (partial): parent reap reparents children to
      kernel (`parent_slot = 0`); Caps die with the parent until Milestone
      53 transfers wait Caps to init; zombies until Cap-wait or Cap drop
      (`test-orphan`)
- [x] **Kill by Cap (signals-lite)**: stop a runaway only if you hold
      `PROC_KILL` on that Cap — not a name or number (`test-proccap`)
- [x] **Names as labels**: `tasks` / `threads` show debug id + name +
      state (or ticks); unique-live name may remain for UX but is not
      the wait key
- [x] **Name length / charset** for labels: `SPAWN_NAME_MAX` (64),
      alphanumeric + `.` `_` `-`; documented on `Syscall::Spawn`
- [x] **Args & env**: freeze **single arg blob** (`SPAWN_ARG_MAX` 256)
      in abi until a later argv/env bump
- [x] **Ring-3 segment reload**: SYSCALL / timer / page-fault `iretq`
      tails reload DS/ES with user data (RPL 3); FS unused; GS stays
      the per-CPU base (`USER_DS_RPL3`, DESIGN note)
- [x] **More query caps or `sysinfo`**: `stats` reports uptime (~1 kHz
      ticks), free frames, heap, and galfs blocks used/capacity; task
      list remains on the `tasks` Cap (debug ids only) —
      `shell_query_typing_e2e`
- [x] ABI doc section: process Cap wait/kill/spawn marked
      **experimental** until Phase 6 freezes
- [x] Tests: spawn → Cap-wait exit code; forging a Cap word fails;
      kill + Cap-wait status 137 (`test-proccap`); stale Cap after
      reap → BadCap (gen bump); wait without `PROC_WAIT` →
      AccessDenied; orphan reparent (`test-orphan`)

### Capability & resource accounting

Make the object-capability story hold under exhaustion and forgery.

- [x] **Cap forge battery** (process Caps): wait/give without rights →
      AccessDenied; empty/stale Cap → BadCap (`test-orphan`,
      `test-procgive`, `test-proccap`); reserved + file forge battery
      (`test-capforge`: keyboard/loader/stats without grant, WRITE-only
      file Cap → AccessDenied)
- [x] **Per-task budgets** (documented): `MAX_OPEN_FILES` 8,
      `MAX_PROC_CAPS` 16 (M53), `SPAWN_ARG_MAX` 256, `SPAWN_NAME_MAX` 64,
      `TOKEN_SLOTS`; process Cap ceiling in `test-procbudget`
- [x] **Frame/charge limits (soft)**: `SPAWN_FRAME_RESERVE` (64) —
      loader spawn returns `NoResource` when free frames are below the
      floor; kernel `spawn_user_*` asserts the same reserve (per-task
      frame caps deferred)
- [x] **Give/pipe lifecycle** (process Caps): `give` moves a process Cap
      with attenuation (`PROC_TRANSFER`); pipe lifecycle already covered;
      process Cap give covered (`test-procgive`)
- [x] **Query caps**: snapshots use stack `TextBuf` only (IF=0) —
      regression comment on `syscall_read_query` / `TextBuf`
- [x] **Loader EXEC**: only tasks with the Loader grant can `spawn`
      (`Grants::pre_login` has no loader — Milestone 43; forged/ungranted
      loader Cap → AccessDenied in `test-capforge`)

## Milestone 48 — Memory, safety & concurrency ✅

Paging policy, W^X, scrub, and a frozen lock story. Narrative:
`docs/DESIGN.md` → Concurrency model.

### Memory, paging, and SMP review items

Close or formally waive the known memory-model nits.

- [x] **PCID / GLOBAL kernel pages**: waived. Every CR3 swap is a full
      flush. Suite time is PBKDF2 and ATA PIO, not TLB churn
      (`DESIGN.md`)
- [x] **Demand paging policy**: written non-goal. Fixed 4-page user
      stack + guard page; no user heap; user `#PF` kills the task
- [x] **Heap policy**: 400 KiB start, 64 KiB steps, 256 MiB cap. User
      exhaustion is `NoResource`; a missing kernel frame on a path that
      `expect`s one panics (`DESIGN.md`)
- [x] **FSGSBASE fallback**: `-cpu max` on `cargo run` and the runner.
      Panic text names `FSGSBASE` and CPUID 7.0 EBX bit 0. Soft path
      stays out of scope
- [x] **BSP-only devices**: keyboard and framebuffer stay BSP-only;
      concurrency note in `DESIGN.md`
- [x] **Guard / canary audit**: `test-userfault` walks the user stack
      into the guard page and reclaims frames; `test-threadexit` reaps
      with the kstack canary check (a mismatch panics the boot)
- [x] **Frame accounting**: `test-userfault`, `test-treechurn`, and
      `test-smpstress` require `free_frames` back at baseline after
      spawn/exit. Spawn refuses below `SPAWN_FRAME_RESERVE` (64)
- [x] **User map W^X**: blob code RX, stack/scratch RW|NX; `test-wx`
      jumps to scratch (NX #PF) and reclaims frames
- [x] **ASLR-lite (optional)**: waived. `USER_IMAGE_BASE` is the ABI
      load address; a random P4 slot would not hide it. Rationale in
      `DESIGN.md` (cited from `THREAT.md` when Milestone 51 adds it)

### Memory safety hardening pass

Push the easy wins a systems engineer will check in the first hour.

- [x] **Stack wipe on reap**: `deallocate_frame` zeros every freed frame
      (user stack/scratch/code + page tables); reap zeros heap `stack` /
      `kstack` before drop
- [x] **Password / key scrub** audit across login, passwd, unlock
      (cross-check Milestones 43/44): staging buffers and the PBKDF2
      HMAC block are wiped; volume key wipe is Milestone 44
- [x] **NX / W^X audit** (cross-check paging items above): ELF loader
      refuses W|X `PT_LOAD` (`elf_bytes_wx_ok` + assert in `map_segment`);
      `test-wx` covers forged W|X header + live NX fault
- [x] **User pointer TOCTOU**: path, name, password, and write bytes are
      copied into kernel stack buffers after the length check and
      before parse or KDF (`DESIGN.md`)
- [x] **Integer / length checks**: `MAX_NAME`, `MAX_READ` / `MAX_WRITE`,
      `SPAWN_ARG_MAX`, password ≤ 64, before any slice is built from a
      user `len`
- [x] **Panic on debug assertions**: kstack canary mismatch panics in
      every build. GALF validate stays a soft refuse. Encode length
      checks stay `debug_assert`

### Lock order, IRQ gates, and init/shutdown

Freeze concurrency rules so review does not invent races.

- [x] **Lock-order table** in DESIGN (`THREADS` → galfs `TABLE` →
      volume key; `LOCKOUT` never under those; screen/keyboard/ATA
      unnested; shootdown takes none)
- [x] **IRQ-gate audit**: preemptable acquires of those locks run under
      `without_interrupts` or IF=0; table in `DESIGN.md`
- [x] **Init order** documented: serial → screen → ramdisk → mm →
      arch/ACPI → sched → galfs → shells
- [x] **Shutdown order**: `galfs::sync`, `wipe_volume_key`, platform power
- [x] **Steal/reap invariants** restated as five bullets; `test-smpstress`
      remains the hammer
- [x] **No lock in shootdown handler** reaffirmed; new IPI handlers follow
      the same rule

## Milestone 49 — Console, audit & operator UX ✅

Human path plus the evidence trail.

### Console, keyboard, and TTY polish

Human-facing paths reviewers will exercise for an hour.

- [x] **Blinking text cursor** on the active TTY (500 ms underscore;
      cleared before the next glyph; idle wake capped at the blink edge)
- [x] **Keyboard overflow**: `QUEUE_CAPACITY` 64 drops the newest key,
      counts it, and warns on the first drop and every 16th
- [x] **PC speaker BEL**: console `write` of `0x07` beeps (`arch::speaker`);
      shell emits BEL on command-not-found
- [x] **CSI / control policy**: documented in `DESIGN.md` (H/f, A–D, J, K,
      SGR). Other finals are ignored. BEL is a beep, not a CSI
- [x] **Per-TTY scrollback** bound documented (128×200 cell grid; the
      top line is discarded on scroll; no extra history)
- [x] **Password star-prompt** integration with Milestone 43 secret prompts
      (`login`, volume unlock, `passwd`; COM1 sees stars)
- [x] **Ctrl-C / Ctrl-D** semantics documented (prompt cancel or job
      kill vs ignored; Ctrl-D is not EOF)
- [x] **UTF-8**: console remains byte/ASCII-centric for review; full
      Unicode editing is a documented non-goal
- [x] Manual script: “reviewer demo” — `docs/DEMO.md` (create user,
      grant card, dual TTY)

### Audit, logging, and diagnostics

If it is not logged, it did not happen in a review.

- [x] **Auth audit lines** (serial): login ok/fail, logout, passwd,
      useradd/userdel, su, lockout — no password material
- [x] **Token audit**: grant/revoke with actor, path, rights, target task
- [x] **Panic / fault reports**: task-kill path kept; serial line includes
      task name + RIP (`raw+16`) plus err/cr2
- [x] **`dmesg`-lite**: 32×96 ring filled by `serial_println!`, reserved
      cap `0x8007`, shell `dmesg` after login (query grant)
- [x] **Debug vs release**: non-default `verbose-sched` gates the
      idle-steal serial line. The one-line reap count and tree-free
      breadcrumbs stay in every build (`test-threadexit`, `test-treechurn`)
- [x] **Rate-limit audit spam**: consecutive `login fail` lines collapse
      to one dmesg entry
- [x] **No secrets in audits**: `audit_strings` host test rejects
      `password` inside any `serial_println!` invocation

## Milestone 50 — Shell for real demos ✅

Shell is the demo UI; make it less surprising under load.

- [x] **Pipeline wiring**: `echo text | cat` via `pipe` + `give`
      (echo mode 3, `cat -`)
- [x] **Background / foreground**: bare launches share the console;
      no background job (documented in the shell help and DESIGN)
- [x] **Glob** (userspace): one `*` per word, against the files snapshot
      for the current directory
- [x] **Line editing**: `shell.history` + up/down CSI arrows (command
      center); Ctrl-C kills the TTY foreground job Cap (M55)
- [x] **Line editing (more)**: left/right (`CSI C`/`D`), Ctrl-A / Ctrl-E,
      Ctrl-U clears the line
- [x] **Prompt / cwd correctness** across login, logout, su (cwd cleared),
      failed `cd` (cwd unchanged)
- [x] Typing e2e for pipeline + glob smoke (`shell_pipeline_glob_typing_e2e`)

## Milestone 51 — Docs, tests, CI & soak ✅ (no `review-rc1` tag, no ramdisk allowlist — owner's call)

Paperwork, evidence, tooling, and scope freeze.

### Threat model & documentation pack

Paperwork a systems engineer expects before reading code.

- [x] **`docs/THREAT.md`**: assets (disk, console, ramdisk ELFs, caps);
      adversaries (stolen disk, malicious user program, malicious second
      seat); trusts (physical F1, ramdisk publisher); controls table with
      the guarding test per row; absent-but-tracked table (M63/M64);
      non-goals with rationale
- [x] **`docs/FS.md`**: satisfied by `docs/GALFS.md` (layout, versions,
      slots, sync / commit ordering, recovery, quotas, path grammar,
      table limits) — no second file; pre-login row now states the
      kernel rule
- [x] **`AUTH.md` refresh**: end-state after Milestones 43–44 — spawn
      policy rewritten (measured ramdisk, `validate_elf`, kernel
      pre-login rule), new Status table (promise / since / evidence /
      open edge)
- [x] **Reviewer README section**: "For reviewers" — toolchain and
      `rustc -V`, build / BIOS / UEFI (`OVMF_FD`), disk attach and clean
      instructions, default accounts, evidence table (COM1, serial logs,
      ramdisk hash, images, screen dumps), reading order
- [x] **ABI stability table**: `docs/ABI.md` — register convention, 26
      syscall numbers (stable / experimental / template), error codes,
      handle and buffer layouts, what is not ABI; freeze rule stated
- [x] **Known limitations** pruned: every remaining bullet either has a
      milestone id or an explicit waive (loader-panic bullet closed by
      `validate_elf`; repo-files bullet closed)

### Hardening tests & supply chain

Evidence, not assertions.

- [x] **Negative suite**: path fuzz (host, `galexy-core` `path_test`);
      grant/revoke confused-deputy cases (`test-cards` +
      `galexy-galf` `cards_test`); pre-login spawn denied and bare spawn
      cannot create/open/remove in galfs (`test-negative`; the kernel
      now refuses non-seat spawns from a task with no session root)
- [x] **Hostile ELF suite**: `bin/test-badelf` forges `filesz > memsz`,
      `memsz` past the user window, overlapping `PT_LOAD`, truncated
      header and phdr table, W|X, bad entry, ET_DYN/ET_REL/ELFCLASS32
      from the real `hello`; `loader::validate_elf` runs before the
      loader in the `spawn` syscall and returns `BadValue` /
      `Unsupported`, never a panic. Every ramdisk program still
      validates (page-count cap and `SysError` on image contents: Milestone 63)
- [x] **Ramdisk measurement**: `build.rs` prints the SHA-256 of each
      packed tar (`ramdisk`, `-crash`, `-gxld`) and writes `*.sha256`;
      `test-ramdisk` measures the archive at boot and the runner asserts
      the two digests match. The ramdisk is a **trusted input** (the
      publisher is the person who ran the build) — no allowlist; the
      hash is how a reviewer confirms the image carries what they built
- [x] **Feature-gated test seams**: DESIGN → Testing strategy → Test
      seams lists `crash-seam`, `verbose-sched`, `expect_panic`, inline
      `login`, runner env knobs, and every `pub fn test_*` seam
- [x] **CI matrix doc**: README → CI maps BIOS / UEFI (`OVMF_FD`),
      `-smp 2`, disk on/off, transport, cache modes, and linker to the
      named boot tests
- [x] **Coverage list**: DESIGN → Testing strategy → Coverage maps all
      70 test kernels (and the main / `gxld` image boots) to the boot
      test and the milestone they guard
- [x] **Host fuzz**: `parse_path` / `component_ok` moved to
      `galexy_core::path`; `path_test` sweeps every string up to length
      7 over a one-byte-per-class alphabet (~960k inputs) against an
      independent oracle, with round-trip rendering and every
      depth/length boundary
- [x] **Property tests**: `galexy_galf::cards` (pure token algebra the
      kernel re-exports) — grant∩ancestor closure vs an explicit
      ancestry model, revoke exact-object, no summing across cards,
      attenuation never adds bits; `galexy_galf::encode_slot` +
      `slots_test` — newest generation wins in either slot order,
      damaged newer slot falls back, torn alternating writes never move
      the chosen generation backwards

### Build, CI, reproducibility, and tooling

Make “green on my machine” into “green in CI and for the reviewer”.

- [x] **Pinned toolchain** already — `rustc -V` documented in README
      "For reviewers"
- [x] **One-command review boot**: `cargo run` + disk + `OVMF_FD` notes
      in README; `scripts/review-smoke.sh` runs host suites,
      `audit_strings`, and eleven boots across every axis (`--full` for
      the whole suite)
- [x] **GitHub Actions workflow** (`.github/workflows/ci.yml`): `host`
      job — fmt check, host tests (abi / core / crypto / galf / fsck /
      gxc / gxld), clippy on host crates, kernel bins, and userspace;
      `qemu` job — image build, runner clippy, `audit_strings`, full
      boot suite on `ubuntu-latest` with `qemu-system-x86` + `ovmf`,
      `OVMF_FD=/usr/share/ovmf/OVMF.fd`, `--test-threads=1`; serial
      logs uploaded on failure
- [x] **CI matrix** (doc + workflow): README "CI" section maps each axis
      (BIOS/UEFI, `-smp 2`, disk on/off, virtio vs IDE vs partition
      offset, `cache=` modes, rust-lld vs gxld image) to the named boot
      tests that cover it
- [x] **Clippy green**: `cargo clippy -p galexy-os --target
      x86_64-unknown-none --no-deps --bins`, the host crates with
      `--all-targets`, the userspace programs, and the runner tests all
      pass `-D warnings` on the pinned nightly (fixed `manual_div_ceil`,
      `manual_is_multiple_of`, `explicit_auto_deref`,
      `needless_range_loop`, `redundant_closure`, `unreadable_literal`,
      `assertions_on_constants`, `ptr_arg`, `collapsible_if`;
      `too_many_arguments` allowed on the two placed-spawn entry points).
      `#![deny(clippy::all)]` kept
- [x] **rustfmt baseline**: one formatting-only commit on the pinned
      toolchain; `cargo fmt --all -- --check` is clean. Nightly date
      pinned in `rust-toolchain.toml` (`nightly-2026-10-08`, rustc
      1.101.0-nightly 1d81eb4ad) so the baseline holds
- [x] **Host tests** for abi/core (and crypto/galf/fsck/gxc/gxld) on every PR
- [x] **Repro notes**: ramdisk tar hash printed at build (see above);
      image names stable (`galexy-os`, `galexy-os-crashseam`,
      `galexy-os-gxld`, `test-*`). Digests are stable across repeated
      runs of the same cargo invocation, but `cargo build`, `cargo test`
      and `cargo clippy` unify features and flags differently and so
      pack different bytes — compare build-time and boot-time digests
      from the same invocation (the runner does)
- [x] **PR template**: `.github/PULL_REQUEST_TEMPLATE.md` — test plan,
      STYLE secrets / GALF / IF=0 / ABI / docs checklist
- [x] **Repo files**: `LICENSE` (MIT — owner's pick), `SECURITY.md`
      (how to report; scope per `THREAT.md`), `CHANGELOG.md` (one line
      per merged milestone PR, starting at #62)
- [x] **`galfs.img` gitignore** verified (`*.img` in `.gitignore`);
      clean instructions in README "For reviewers" → Disk

### Performance budgets & soak

Solid means it does not fall over when exercised.

- [x] **Budgets doc**: `docs/PERF.md` — latency classes per operation,
      console 512 B/tick, fixed capacities table (64 threads, 8 files,
      16 proc Caps, 8 pipes, galfs limits), what is not budgeted, how
      M64 measures
- [x] **Soak**: `bin/test-soak` + `soak_test_passes` — ten rounds of
      pipe + galfs create/write/remove + `spawn(hello, SPAWN_WAIT)` +
      `sleep`, idle gaps between rounds; free frames, pipe slots, thread
      slots, and galfs blocks return to baseline **exactly** after every
      round (bounded by the 60 s boot budget, not N minutes — the shape
      is the soak; `--full` runs repeat it per suite pass)
- [x] **Steal fairness**: `bin/test-fairness` + `fairness_test_passes`
      — three never-yielding workers; per-(worker, CPU) counters prove
      both CPUs do work, the idle AP steals a BSP worker once its own
      drains (`steal_count` moves), long workers finish within a 4× band
- [x] **Pathological input**: 65-byte paste at the password prompt is
      refused (`password too long`), masked, and the seat logs in
      afterwards (`shell_password_paste_typing_e2e`); a 3 000-call
      ring-3 console flood never exceeds `512 × (ticks + 2)` admitted
      bytes, never errors, and the timer keeps ticking
      (`bin/test-pathological`); deep / overlong path components are
      `bin/test-paths` + the exhaustive `galexy_core::path` sweep
- [x] **Explicit non-goal**: desktop-class throughput — stated in
      `PERF.md` and `THREAT.md`

### Scope freeze & explicit non-goals

What we will tell a reviewer we are *not* doing — written down.

- [x] **No network stack** for review-rc1
- [x] **No GPU / multi-framebuffer**
- [x] **No POSIX compatibility claim** — galexy ABI only (process Caps,
      not a Linux PID/`waitpid` promise)
- [x] **No ambient process namespace** — no kill/wait/open by guessed
      global integer id
- [x] **No MFA / networked IdP / PAM**
- [x] **No demand-paged swap**
- [x] **No multiprocessor device drivers** (keyboard/FB stay BSP)
- [x] **No secure boot / measured boot** (ramdisk hash optional in hardening below)
- [x] **No systemd/dbus** — Phase 6 init is a small supervised table
- [x] Each non-goal listed in `THREAT.md` with one-line rationale
- [x] ROADMAP Phase 5 updated ("Where we stand" Ready row + item 9/10)

## Milestone 52 — Review release candidate ✅ (tag deferred by owner)

The “ready for review” checklist — not a feature dump. `review-rc1`
means a systems engineer can read and poke it. `v1.0` (the "ready OS"
bar) adds Phase 9 (Milestones 63–67) on top; see the gate at the end
of Milestone 67.

- [x] All milestones 43–51 either ✅ or explicitly waived in THREAT/FS
      docs with rationale (51 closed with the docs pack, hardening
      evidence, CI, and soak PRs; waivers live in `THREAT.md`)
- [x] Full suite green BIOS+UEFI; disk persist + corrupt recover + auth
      e2e + galfs capacity smoke — 96 boots (`cargo test -p runner
      --test boot -- --test-threads=1`) on the M51 close; one
      intermittent SMP hang is closed by the Milestone 63 watchdog
      and wake IPI (Known limitations)
- [x] Default build: no `crash` (`default_image_has_no_crash_seam_e2e`
      types it on the main image → `command not found`), KDF live
      (`PBKDF2_ITERS = 10_000`, every login pays it — `users`,
      `lockout`), encryption on if disk present (`galfs_disk_*` assert
      the raw image carries no plaintext; `unlock_test_passes`)
- [x] Fresh format walkthrough: README "For reviewers" (accounts, disk,
      first `passwd`) + `docs/DEMO.md` (two seats, grant / revoke)
- [ ] Tag `review-rc1` — **owner action, deferred by the owner** (the
      changelog is `CHANGELOG.md`; nothing else in this list waits on it)
- [x] Freeze window: ABI changes require `galexy-abi` + `docs/ABI.md`
      table + DESIGN syscall section + wrappers in the same PR — stated
      in `ABI.md` and asked for by the PR template
- [x] **STYLE.md audit**: `.github/PULL_REQUEST_TEMPLATE.md` carries the
      secrets / GALF / IF=0 / ABI / docs checklist
- [x] Phase 6 process/init milestones listed in ROADMAP (53–55 ✅; the
      M47 design notes in `PROCESS.md` are the ones they implemented)
- [x] Phase 7 scheduling-complete milestones listed in ROADMAP (56–58;
      implementation not required for `review-rc1`)

---

## Phase 6 — Process model, init & supervised seats

Goal: a **modern, clean-slate** capability process architecture —
process Caps, real hierarchy via Cap transfer, userspace init as orphan
root, seats/services supervised in userspace — without a Unix PID ABI or
POSIX claim. **Plan: `docs/PROCESS.md`.** Builds on Milestone 47. Style:
`docs/STYLE.md` → Process model and init. Direction: `docs/ROADMAP.md`
Phase 6.

## Milestone 53 — Init (orphan root) ✅ (ordered shutdown → Milestone 67)

Mechanism in the kernel; policy in userspace.

### Kernel mechanism

- [x] **Init is the first ring-3 task**: kernel loads `init` (ramdisk)
      when present (`is_init` role flag — not an ABI “PID 1”)
- [x] **Orphan Cap transfer**: when a parent exits, wait/control Caps for
      live children move to init; children reparent to init’s slot
- [x] **Init is immortal to user kill**: `task_kill` → AccessDenied on
      `is_init`; init exit/fault panics (`init exited — no orphan root`)
- [x] **Retire kernel seat supervisor**: when init is present, kernel
      skips `spawn_all_shells` / `ensure_shell` (Milestone 54)
- Shutdown/reboot path (init holds the power grant; ordered “request
  to init”) is **not an M53 deliverable** — listed under **Milestone 67**
- [x] Tests: `bin/test-init` + `init_test_passes` (orphan Cap transfer to
      init); `test-orphan` covers no-init → kernel root

### Userspace init program

- [x] **`crates/userspace/init`**: Cap-wait/reap + seat spawn (M54)
- [x] **Config surface (v1)**: fixed seat name table in init
- [x] **Restart policy (v1)**: restart on Cap-wait (round-robin)
- [x] **Caps/tokens for children**: `Grants::init`; seats get
      `pre_login` + unauth creds
- [x] **Logging**: init stays **off the console** (shared TTY 0 with F1);
      kernel serial has spawn markers. Earlier `[init] ready` / `seats up`
      raced the login prompt.
- [x] Docs: PROCESS / DESIGN M53–54 cutover

## Milestone 54 — Seats & service supervision ✅

Move F-key consoles and long-runners under init.

### Login seats (getty → shell)

- [x] **Per-TTY seat child**: init spawns `shell`…`shell12` with 1-based
      TTY arg; retains supervise Caps; ELF body is ramdisk `shell`
- [x] **Login screen stays in the seat**: init has no keyboard grant
- [x] **Seat crash → restart**: round-robin Cap-wait replaces
      `ensure_shell` when init is present
- Session id (bind M43 session generation to the seat Cap / debug id)
  — **Milestone 67**
- [x] **F1–F12 switching** remains kernel console selection
- [x] Tests: typing e2e reaches a seat; init console chatter absent (suite)

### Service supervision (lite)

Small and explicit — not a systemd clone.

- Service table and the `svc` operator surface — waived for the seats
  MVP; both are **Milestone 67** boxes
- [x] **No ambient root services**: seats are pre-login; init attenuated
- [x] **Hang detection (optional)**: waived for v1
- [x] Docs: seats under init for boot; `svc`/extra services later
- [x] Explicit non-goals for v1: socket activation, cgroups, timers,
      device manager, user bus

## Milestone 55 — Sessions & job control (lite) ✅

Enough structure for demos and Ctrl-C — still not POSIX.

### Sessions and job Caps

- [x] **Session** = login seat; **job** (v1) = foreground child process
      Cap from seat spawn — not ambient pgids
- [x] **Job Cap rights**: seat spawn installs `PROC_PARENT`; shell holds
      the Cap and Cap-waits (existing path)
- [x] **TTY foreground job**: kernel tracks per-TTY foreground slot;
      Ctrl-C (`^C`) kills that job (exit 137) and is not queued to the seat
- [x] **Shell jobs (v1)**: one foreground child; background waived
- [x] **Wait on job Cap**: shell already Cap-waits the spawned Cap
- [x] Tests: `bin/test-jobcap` + `jobcap_test_passes` (Ctrl-C stops
      foreground `linger`)
- [x] ABI note: process Caps remain experimental until Phase 6 freeze
      table (M51); foreground policy documented in PROCESS/DESIGN
- [x] Explicit non-goals: full job-control tty ioctls, POSIX job specs,
      `SIGTSTP`/`SIGCONT` zoo, kill-by-pgid ambient namespace

---

## Phase 7 — Scheduling complete

Goal: finish the runtime half of scheduling — timed sleep, general
block/wake, and a frozen policy — on top of Phase 2 (coop + preempt),
M18–19 (per-CPU + steal), and the M43/M48 tickless-idle MVP. Process
Caps / init stay Phase 6. Plan: `docs/SCHEDULING.md`. Direction:
`docs/ROADMAP.md` Phase 7. Style: `docs/STYLE.md` → Scheduling.

## Milestone 56 — Time & deadlines ✅

Turn “tickless idle MVP” into a real deadline timer.

### Sleep and monotonic waits

- [x] **`sleep` syscall**: park until monotonic `timer_ticks` deadline;
      wake on timeout with `ok(0)` (no Cap). Kill-interrupt is M57.
- [x] **Sleep queue**: per-thread `sleep_deadline`; timer IRQ
      `wake_due_sleepers` after `tick_by`
- [x] **Userspace**: `galexy_rt::sleep_ms` + util `nap` (no busy-spin)
- [x] Cap / rights: **none** (documented in `galexy-abi` + SCHEDULING)
- [x] Tests: `bin/test-sleep` + `sleep_test_passes` (≥20 ms slack under TCG)

### Program-next-deadline

- [x] **`arm_timer_for_load` → next deadline**: idle arms
      `min(next second, next sleeper)`
- [x] **Busy path unchanged**: IRQ still re-arms a preempt quantum
- [x] **`timer_ticks` honesty**: still advances by armed window; sleepers
      woken against absolute deadlines
- [x] Optional TSC-deadline: waived (PIT-calibrated one-shot remains)
- [x] Docs: SCHEDULING + DESIGN LAPIC note updated

## Milestone 57 — Block & wake ✅

General park/wake beyond spawn/wait-on-child.

### Wait sources

- [x] **Unified blocked state**: `STATE_WAITING` + `clear_wait_fields`
      for sleep (M56), child wait, and I/O (`io_kind` /
      `io_pipe` / buffer addr)
- [x] **Keyboard / console read block**: empty keyboard ring parks;
      `wake_keyboard_waiters` from the IRQ path (BSP consumer)
- [x] **Pipe / channel block**: `try_read` / `try_write` WouldBlock
      parks; peer write/close wakes EOF / Closed
- [x] **File read**: archive + galfs stay non-blocking (DESIGN note);
      no silent spin
- [x] Wake IRQ-safe / steal-safe: park under `THREADS` + IF=0; complete
      via waiter CR3/`with_table`; kill clears I/O parks before EXITED

### Supervisor hygiene

- [x] Kernel wake primitives for Cap-wait / event wake; tests use
      `is_name_live` (WAITING-aware) instead of RUNNING-only
      `threads_count` where joins matter — Phase 6 init Cap-wait remains
      the long-term supervisor
- [x] Tests: `bin/test-pipe` (blocked empty-pipe reader + writer wake);
      Cap-kill of sleep/I/O waiters → `Interrupted` then EXITED /
      Cap-wait `137`; `SysError::Interrupted` in abi

## Milestone 58 — Scheduler policy freeze ✅

Write down what the scheduler *is*, so review does not invent CFS.

### Document and freeze

- [x] **`SCHEDULING.md` + DESIGN policy section**: pin-at-spawn,
      idle-pass steal + cooldown, per-CPU rotation, quantum =
      `online()` ms share-split, tickless idle + deadline sleep (M56),
      block/wake (M57) — SCHEDULING holds frozen policy; DESIGN is wiring
- [x] **Numbers freeze**: `quantum_ms` = `online()`,
      `STEAL_COOLDOWN_TICKS` = 100, `IDLE_MAX_MS` = 1000,
      `MAX_THREADS` = 64, `SPAWN_FRAME_RESERVE` = 64,
      `SLEEP_MS_MAX` = 60_000 — cited in SCHEDULING.md
- [x] **ABI table**: `Syscall::Sleep` + `SysError::Interrupted` marked
      **stable**; Cap-wait/kill remain experimental until Phase 6
- [x] **Lock-order / IRQ-gate** sched rules in SCHEDULING.md (cross-check
      with M48); full kernel lock table stays an M48 checkbox
- [x] Reviewer one-pager: README / ROADMAP point at frozen
      `SCHEDULING.md`

### Explicit non-goals (v1)

- [x] No multi-level feedback / CFS / weighted fair queueing
- [x] No POSIX `nice` / realtime priority classes
- [x] No per-task CPU affinity ABI (pin is kernel policy; steal remains
      idle-only unless a later phase adds Caps)
- [x] No tickless *busy* (CPU-bound work stays quantum-paced)
- [x] Cooperative `run()` sweep fairness nits stay waived unless a bug
      shows up (same as M48 note)

## Phase 8 — Mini Rust compiler (hello world)

Goal: host tool `gxc` compiles a **tiny Rust subset** to a static ELF
the existing Galexy loader runs — hello through the console Cap. Not
full rustc. **Plan: `docs/COMPILER.md`.** Reuse `galexy-abi` /
`galexy-rt` / loader / `hello` tests; Cranelift or hand x64 +
`object`/`iced-x86` for emit; study rustc-lite for subset+Cranelift
shape (MIT/Apache). Direction: `docs/ROADMAP.md` Phase 8.

## Milestone 59 — Language slice + frontend ✅

Freeze what “hello-shaped Rust” means before codegen.

- [x] **`docs/COMPILER.md` language table** checked against
      `crates/gxc/examples/hello.gxr` (byte string + `main -> i32` +
      `write_console`)
- [x] **`crates/gxc`**: library + `gxc` bin scaffold in the workspace
      (host `std` OK)
- [x] **Lex / parse / name-resolve** for gxr v0; reject everything else
      with a clear error (no silent ignore)
- [x] **Type check**: `i32`, byte-string literals, known prelude calls
      only
- [x] **Host unit tests**: parse+check golden cases in `gxc` tests
- [x] Docs: “Rust subset for Galexy” banner; no rustc-compatibility claim
- [x] Decision recorded: **hand-x64** for Milestone 60
      (`gxc::CODEGEN_BACKEND_PLAN`)

## Milestone 60 — Codegen + ELF emit ✅

Produce something the loader already accepts.

- [x] **Prelude**: flat `_start` sequences `write_console` syscalls then
      `exit`; Cap bits from `galexy-abi` (no `galexy-rt` rlib)
- [x] **Codegen**: hand-written x86_64 (`CODEGEN_BACKEND_PLAN =
      "hand-x64"`)
- [x] **ELF64 ET_EXEC** at `USER_IMAGE_BASE`, non-PIE, W^X `PT_LOAD`s
      (R rodata + RX text); no external `ld`
- [x] **Host check**: `gxc::elf::validate_elf` (magic, ET_EXEC, entry
      window, no W|X) + unit tests
- [x] **CLI**: `gxc build [-o out.elf] <file.gxr>`

## Milestone 61 — Hello via gxc ✅

End-to-end proof without regressing rustc-built programs.

- [x] **`crates/gxc/examples/hello.gxr`**; runner `build.rs` compiles it
      with `gxc::compile_elf`
- [x] Ramdisk name **`hello-gxc`** (rustc `hello` untouched)
- [x] QEMU: `bin/test-hellogxc` + `hellogxc_test_passes` (serial line +
      exit + reap)
- [x] rustc-built `hello` suite cases stay green (separate name/test)
- [x] README one-liner for `gxc build` / COMPILER.md
- [x] No vendored cranelift/rustc-lite (hand-x64) — nothing to attribute

## Milestone 62 — On-OS compile — SUPERSEDED by Phase 11

`gxc` is **removed** (Milestone 73). On-OS compilation is upstream
`rustc` on Galexy (Milestones 68–73, `docs/RUSTC.md`). The ELF emitter
moved into `gxld` (Milestone 69); the crate and `test-hellogxc` went
with it.

- [x] ~~no_std `gxc` core on Galexy~~ — dropped; `rustc` is the self-host path
- [x] ~~Read `.gxr` from galfs; write ELF; `spawn` it~~ — dropped
- [x] ~~Cranelift `no_std` path for `gxc`~~ — dropped; Cranelift arrives
      as `rustc`'s backend (Milestone 72)
- [x] `gxc` emits a relocatable object and links through `gxld`
      (Milestone 69); the crate was removed in Milestone 73

---

## Phase 9 — Hardened, fast, modern (v1.0)

Goal: close the gap between `review-rc1` (a reviewable system) and a
**ready OS**: hardware security features on, measured performance under
KVM, modern device paths with legacy as fallback, a userland that can
hold real programs, and init that owns shutdown and services. Direction
and the review scorecard: `docs/ROADMAP.md` → Where we stand. Each
milestone keeps the suite green on BIOS + UEFI; waivers are written
down, not implied. Numbering continues after Milestone 62.

## Milestone 63 — Kernel hardening (CPU features + hostile input) ✅

What the audit found absent, not waived: SMEP, SMAP, UMIP, KASLR, a
Spectre stance, and an ELF loader that panics on a bad image.

### CPU security features

- [x] **SMEP**: set `CR4.SMEP` when CPUID 7.0 EBX bit 7; the kernel
      never executes user pages. `bin/test-smep` calls into a
      user-mapped page from ring 0 and expects the fault
- [x] **SMAP**: set `CR4.SMAP` when CPUID 7.0 EBX bit 20. One
      `arch::user_copy` module owns `stac`/`clac`; every syscall copy
      that reads or writes a user VA (`syscalls.rs` staging after
      `user_buffer`) goes through it. Copies through the physical map
      (`copy_to_user_via` / `copy_from_user_via`) stay as they are.
      `bin/test-smap` touches a user VA without `stac` and expects the
      fault
- [x] **UMIP**: set `CR4.UMIP` when CPUID 7.0 ECX bit 2; `sgdt` /
      `sidt` from ring 3 fault and kill the task (`bin/test-umip`)
- [x] **KASLR**: `BootloaderConfig.mappings.aslr = true`; the runner
      boots twice and asserts the printed kernel base differs.
      `USER_IMAGE_BASE` stays fixed (M48 user-ASLR waiver stands)
- [x] **Spectre v1 on dispatch**: mask the syscall number and Cap index
      after the bounds check (`lfence` or arithmetic mask); documented
      in `THREAT.md`
- [x] **KPTI / Meltdown, IBRS / retpoline, MDS**: written **waiver**
      for v1.0 — single-tenant guest on a hardware-fixed host; the
      kernel half stays mapped in every tree. `THREAT.md` states the
      assumption and what changes it
- [x] **CET shadow stacks**: waived (QEMU TCG coverage is thin); noted

### Hostile input

- [x] **ELF loader returns errors**: every `expect` / `panic!` on image
      contents in `sched/loader.rs` becomes `SysError::BadValue`;
      `filesz <= memsz`; `memsz` capped by `USER_IMAGE_MAX_PAGES`;
      overlapping `PT_LOAD`s rejected; truncated headers rejected.
      `bin/test-badelf` (Milestone 51) is the oracle
- [x] **`user_buffer(len == 0)`**: guard inside the function, not only
      at call sites
- [x] **Waiter CR3 `expect`s** (`sched/mod.rs` keyboard / pipe
      completion): keep the panic (kernel invariant) and say so in
      DESIGN; add a `debug_assert` that the slot is `WAITING`
- [x] **Rotation watchdog**: the intermittent SMP hang recorded under
      Known limitations (M51 close: `test-soak` round 2 after a child
      exit at a whole-second boundary; once the pipeline e2e before a
      heap-grow shootdown). Add a per-CPU "last switch tick" and have
      the other CPU dump both rotations, `ARMED_MS`, and the shootdown
      mailbox to serial when one stalls for > 2 s; then fix the window
      (suspects: idle-AP tickless re-arm racing an exit handoff that
      woke a waiter owned by the sleeping CPU; shootdown ack wait while
      the target is between `arm_oneshot_ms` and `hlt`). Already in
      place since the M51 close: `shootdown_others` prints
      `[shootdown] cpu A waiting on cpu B (seq, slot, seen)` every 2^26
      spins, so a hung serial now says whether the ack wait is the
      stall and which CPU owes it; the heap-grow OOM path no longer
      allocates a `Vec` while holding `GROWING` (it would have waited on
      itself)
- [x] **KDF cost on disk**: PBKDF2 iteration count stored per actor
      (GALF v12); test kernels format at 10 000, production format
      under `--release` + KVM at ≥ 100 000; `passwd` re-derives at the
      current default. Host test: old cost still verifies
- [x] **Audit**: `SAFETY:` comment on every production `unsafe` block
      (13 missing today, 6 in `sched/mod.rs`); test kernels follow in
      Milestone 51's coverage pass
- [x] Docs: `THREAT.md` gains a "CPU features" table (on / waived /
      absent); DESIGN memory policy cites it

## Milestone 64 — Fast path (measured, not assumed) ✅

The suite runs under TCG with `opt-level = 0`; nothing has been
profiled. Make speed a number before changing anything.

### Measure

- [x] **`bin/test-bench`**: syscall round-trip (`yield` ×10 000),
      spawn + exit, 4 KiB through a pipe, 32 KiB galfs append + `sync`,
      one full-screen repaint; prints `[bench] name=… us=…`
- [x] **`docs/PERF.md`**: the Milestone 51 budgets doc holds the
      numbers from `test-bench` on TCG and on KVM, with the commit they
      were taken at; a budget is an upper bound the runner asserts
      only under KVM
- [x] **KVM in the runner and `cargo run`**: `-accel kvm -cpu host`
      when `/dev/kvm` is writable, else `-accel tcg -cpu max`; both
      paths green; CI records which one ran

### Change (only what the numbers justify)

- [x] **Release profile**: `opt-level = 3`, `lto = "fat"`,
      `codegen-units = 1`, `debug = "line-tables-only"` for kernel and
      userspace; the runner builds images with the release profile and
      `debug-assertions = true`; `cargo run --release` is the default
      path in README
- [x] **virtio-blk IRQ completion**: used-ring interrupt (INTx via the
      I/O APIC; MSI-X in Milestone 65) wakes a parked requester
      (`STATE_WAITING` + `IO_BLOCK`) instead of the 10 M-spin poll in
      `drivers/virtio_blk.rs`. ATA PIO stays polled and is marked
      legacy fallback
- [x] **Caps at spawn**: `SPAWN_WITH_CAPS` moves up to two file / pipe
      Caps from the parent into the child before it runs, so `echo` /
      `cat -` start with `FILE_CAP_BASE` populated. Removes the
      `yield_now` poll loops in `util/echo.rs`, `util/cat.rs`
- [x] **Shell keyboard loop**: drop the `got.value == 0 → yield_now`
      branch (reads park since Milestone 57)
- [x] **Framebuffer batching**: `show_tty` and scroll repaint only
      changed cells / rows; measured by the repaint bench
- [x] **PCID / heap allocator**: stay waived unless `test-bench` shows
      CR3 or `alloc` on a hot path; the decision is recorded in
      `PERF.md`

## Milestone 65 — Modern platform (legacy paths become fallbacks) ✅

Today: PIT calibration, remapped 8259, PS/2 i8042, PIO IDE, legacy
virtio over an IO BAR, port-based PCI config. Target: ACPI + x2APIC +
TSC-deadline + PCIe ECAM + virtio 1.x with MSI-X on `-M q35`, and the
legacy paths kept only where the platform has nothing else.

- [x] **q35 default**: runner and `cargo run` boot `-M q35`; the IDE
      slave matrix survives as one `-M pc` legacy regression case
- [x] **PCIe ECAM**: parse ACPI `MCFG`; PCI config through MMIO; the
      0xCF8/0xCFC path only when `MCFG` is absent
- [x] **virtio 1.x (modern)**: PCI capability structures (common /
      notify / ISR / device cfg), MMIO BARs, `VIRTIO_F_VERSION_1`
      negotiation; the runner drops `disable-modern=on`; the legacy
      IO-BAR path remains as a fallback with a serial line naming it
- [x] **MSI-X** for virtio-blk; INTx fallback
- [x] **virtio-input keyboard**: same `keyboard::enqueue` path; PS/2
      i8042 is the fallback when no virtio-input device is present;
      the QMP typing e2e runs on both
- [x] **Timer source**: LAPIC calibration from CPUID 0x15 / 0x16 when
      present, else ACPI `HPET`, else PIT; **TSC-deadline** mode when
      CPUID.1 ECX bit 24; `IDLE_MAX_MS` / quantum numbers unchanged
      (SCHEDULING freeze holds). QEMU TCG does not enumerate bit 24, so
      the suite observes the measured HPET one-shot; `bin/test-apic`
      checks the LVT against the bit
- [x] **8259**: mask only; skip the remap when the FADT boot-arch flags
      report no 8259
- [x] **x2APIC preferred**: enable when CPUID reports it; `bin/test-apic`
      asserts the MSR path under `-cpu max,+x2apic`. QEMU TCG through
      8.2 drops the bit, and the same test then requires the xAPIC path
- [x] **PC speaker**: stays the only audio path (no virtio-sound);
      feature `pc-speaker` default on; documented as the one remaining
      PIT user
- [x] **Stated non-goals for Milestone 65**: 5-level paging, huge
      user pages, GPU beyond the GOP framebuffer. Network is Phase 10
      (Milestones 78–85, `docs/NET.md`). USB is Phase 13 (Milestones
      86–88, `docs/USB.md`). RustPython is Phase 14 (Milestones
      91–96, `docs/PYTHON.md`). All three were required before the
      `v1.0` tag. Phases 10, 13, and 14 have since landed. The tag
      waits on a KVM pass

## Milestone 66 — Userland completeness ✅

Programs today get one 256-byte argument, no heap, pipes only, and
`sleep` as the only clock. Fill the holes a real utility hits.

- [x] **User heap**: `Syscall::Map` grows a per-task NX|RW heap region
      by N pages against a per-task frame budget; `galexy-rt` ships a
      `#[global_allocator]` over it; `alloc::{Vec, String}` usable in
      shell and utils; `bin/test-userheap` (exhaustion is
      `NoResource`, reap returns every frame)
- [x] **argv**: spawn arg v2 — NUL-separated vector inside the 256-byte
      blob; `galexy_rt::args()` iterator; `cat a b`, `ls -l`. No `env`
      (non-goal)
- [x] **Clock**: `Syscall::Clock` → monotonic ms, no Cap; `uptime`
      util; stable beside `Sleep`
- [x] **Channels**: `Syscall::Channel` creates two endpoint Caps;
      `send` / `recv` carry up to 256 bytes plus up to two Caps; `recv`
      parks (Milestone 57 state); design in `PROCESS.md` first;
      `bin/test-channel`
- [x] **Shell pipelines**: N stages of any util that reads `-`; `&`
      background jobs with a job table (`jobs`, `fg`); `Ctrl-Z` waived
- [x] **Shell UX**: tab completion from the files snapshot, `history`
      builtin, Shift+PgUp scrollback over the 128-row grid
- [x] **Utilities**: `head`, `tail`, `wc`, `grep` (fixed string),
      `uptime`, `ls -l` via `stat`; each with the one-line trust note
      STYLE requires
- [x] **Editor**: `nano`, a screen editor over one text file (16 KiB
      buffer in the program image). The shell passes
      `SPAWN_GRANT_KEYBOARD` and Cap-waits. `shell_nano_typing_e2e`
      covers insert, arrows, save, reload, and `cat`
- [x] Docs: ABI table rows for `Map`, `Clock`, `Channel` marked
      experimental until Milestone 67 closes

## Milestone 67 — Init owns shutdown and services ✅ (`v1.0` tag is the owner's gate)

The Milestone 53–54 follow-ons, finished.

- [x] **Ordered shutdown**: `shutdown` / `reboot` ask init over a
      channel; init Cap-kills seats, calls `sync`, then `Power`; the
      Power grant lives only on init
- [x] **Service table**: `restart | once | ignore` with backoff; a
      restart storm on a crashing seat backs off (`bin/test-init`
      asserts the delay)
- [x] **`svc status|start|stop|restart <name>`** over the channel;
      operators never receive raw service Caps
- [x] **Session id**: audit lines carry the seat Cap debug id
- [x] **Config**: fixed table stays v1; `/etc/init` is not read
- [x] **ABI freeze**: process Caps, `Map`, `Clock`, `Channel` (and
      `wait` / `kill` / `send` / `recv`) are stable. `spawn` stays
      experimental. No new syscall number. `MAX_PROC_CAPS` stays 16

## Milestone 89 — Notices and beats ✅

A lightweight substitute for an event bus and for cron. No unit graph,
no payload, no wall clock. Independent of Phases 10 and 13.

- [x] **Notice**: `svc raise <notice>` / `svc drop <notice>` are edges
      of a named bit. `ring` starts `bell` once per rise. A second
      raise while it is up does not start `bell` again. Non-admin is
      `access denied`
- [x] **Beat**: `svc every <ms> <name>` arms a monotonic interval on a
      row with a compiled `every_ms` (`chime`, default 1000). First run
      is one interval later. A still-running program is skipped. `svc
      stop` disarms it. The armed interval is forgotten on reboot.
      Interval bounds are 250 ms through one day. A seat cannot be armed
- [x] **Supervisor**: with no beat armed, init still parks on `wait`.
      An armed beat sleeps in slices of at most one second
- [x] **Test**: `init_test_passes` covers the non-admin raise, the
      single start, the second edge, the beat line, and the skip line

## Milestone 90 — Civil date ✅

Two clocks. `Clock`, `Sleep`, lockout, idle logout, and `svc every`
stay on monotonic `timer_ticks`. Setting the date does not move them.
`Date` is UTC seconds since 1970-01-01 00:00:00. No timezone and no
leap second. Unset is `NoResource`. Set is admin-only. The CMOS clock
seeds the anchor at boot and is written on set. A set accepts
1970..=2099. A boot seed trusts 2000..=2099, so a zeroed chip stays
unset.

- [x] **Syscall**: `Date` is 34 (`DATE_READ` / `DATE_SET`). `Lane`
      moves to 35. `MAX_SYSCALL` is 34. The table stays dense
- [x] **Operator**: `svc date` reads (any logged-in seat). `svc date
      YYYY-MM-DD HH:MM:SS` sets (admin). `svc at HH:MM <name>` fires
      once per civil UTC day on a row with `every_ms != 0`. The
      current minute may fire. A running program is skipped. `svc
      stop` disarms the monotonic beat and the civil beat. The armed
      time is forgotten on reboot
- [x] **Supervisor**: an armed civil beat sleeps in slices of at most
      one second. With no beat armed, init still parks on `wait`. An
      unset date logs `[init] date unset` once and does not fire
- [x] **std**: `Instant` stays `Clock`. `SystemTime::now` uses `Date`
      when anchored, and uptime when unset
- [x] **Test**: `init_test_passes` sets 2026-10-12 15:04:00, checks
      the monotonic counter did not jump, refuses a non-admin set and
      a logged-out set, and `svc at 15:04 chime` logs
      `[init] at name=chime`

### v1.0 gate

- [x] Milestones 51–52 and 63–67 ✅ or waived in `THREAT.md` / `PERF.md`
      (readiness audit after #87: every box under those headers is
      checked or carries a written waiver; the `review-rc1` tag is the
      one owner-deferred item)
- [x] Phase 10 — Milestones 78–85 (`docs/NET.md`). An address via
      DHCP, one datagram the host receives, a granted seat can
      `fetch` a name, and a handshake flood still leaves `svc status
      shell` answering
- [x] Phase 13 — Milestones 86–88 (`docs/USB.md`). The bus lists a
      QEMU USB device, and a driver that is not in the table does
      not run. Vendor rows in `docs/DEVICES.md` stay `unwritten`
- [x] Phase 14 — Milestones 91–96 (`docs/PYTHON.md`). A typed login
      on the image `cargo run` boots runs `python hello.py` and a
      program that reads and writes a galfs file. No new syscall.
      `socket` is on the allow-list and calls the cards. `setsockopt`
      stays off. `python` with no file is the REPL
- [ ] Suite green on BIOS + UEFI, TCG + KVM, `q35` + the `pc` legacy
      case (BIOS + UEFI, TCG, `q35` + `pc` are green at 124 tests. The
      KVM pass needs a host where `KVM_CREATE_VCPU` succeeds. On the
      landing host `/dev/kvm` opens, then `VMCLEAR` faults in
      `alloc_loaded_vmcs`: a snapshot restore dropped VMXON while
      `CR4.VMXE` stayed set. The runner probes and refuses
      `-accel kvm` there instead of waiting on an empty serial log)
- [ ] `PERF.md` numbers within budget under KVM (TCG release cells
      recorded; KVM cells empty for the same host reason)
- [x] Phase 16 — Milestones 104–117 (`docs/ROADMAP.md`). A boot shows
      4 and 8 CPUs online. A dial, a ping, and a USB list without a
      card are denied. Rust and Python connect by name only after the
      seat allows it. A name resolves over TLS and a program reaches a
      host that is not `10.0.2.2`. A raw IP, a port, `bind`, `listen`,
      and one datagram are cards (Milestones 112–116). SSH is last:
      a host client reads one file over SFTP, and a legacy algorithm
      is refused. Milestone 83 and Milestones 110–117 are checked.
      The KVM rows stay open
- [ ] Tag `v1.0` with the changelog. Phase 16 has landed. The tag
      still needs the KVM cells. This plan does not apply it

---

## Phase 11 — Rust on Galexy (upstream `rustc` as a tenant) ✅

Goal: Galexy becomes a real Rust target, then upstream `rustc` compiles
and links `hello.rs` in ring 3. Plan, gap analysis, rejected paths and
risks: `docs/RUSTC.md`. The toolchain side is reused from upstream
(custom target spec, `std` PAL, Cranelift backend, `object` /
`ar_archive_writer`, `wild`, `unwinding`); the work is kernel runtime
surface. Milestones 68 and 69 need no kernel change (host-only, can
run beside Phase 9); 70 follows Milestone 66; 71–73 follow `v1.0` and
run under KVM (Milestone 64).

## Milestone 68 — `x86_64-unknown-galexy` target (no fork) ✅

- [x] `targets/x86_64-unknown-galexy.json`: `os = "galexy"`, no
      `target_family`, `panic-strategy = "abort"`, static relocation
      model, `rust-lld` gnu flavor, `executables = true`
- [x] All userspace crates build with `--target` the JSON +
      `-Zbuild-std=core,alloc`; `galexy-rt` keys on
      `cfg(target_os = "galexy")`; `x86_64-unknown-none` removed from
      userspace build scripts
- [x] `-Zbuild-std=std,panic_abort` on the `unsupported` PAL;
      `#![feature(restricted_std)]` (or `-Zcrate-attr`) on the graph;
      `galexy-rt` `#[global_allocator]` over `Map` (Milestone 66)
- [x] `bin/test-std-min`: `HashMap<String, Vec<u32>>` + `format!` through
      the console Cap; typed E2E
- [x] Docs: `RUSTC.md` Stage 1 ✅; README build line for the target

## Milestone 69 — `gxld`, a static linker (host library first) ✅ (ring-3 program → Milestone 71)

Plan: `docs/LINKER.md`. Static ELF64 linker for the loader's contract,
`no_std + alloc`, host-tested against `rust-lld`. Only Phase 11 item
with zero kernel dependencies; de-risks Milestone 73.

- [x] `crates/gxld` library: ELF64 relocatable input via `object`
      (`read_core` + `elf` + `archive`, no `std`); `ar` archives with
      on-demand member pull (strong undefined references pull; weak do
      not; `--whole-archive` loads all); `lib.rmeta` skipped
- [x] Symbol resolution: global / weak / local / COMMON, COMDAT groups
      (first claimer wins), duplicate strong definitions are an error,
      undefined symbol error names the referencing object and section
- [x] `--gc-sections` (rustc always passes it): liveness from `_start`
      plus `SHF_GNU_RETAIN`; undefined symbols are only an error when a
      live section references them (same rule as `lld`)
- [x] Layout: `SHF_EXECINSTR` → RX, `SHF_WRITE` → RW (`NOBITS` as
      bss tail, COMMON after it), else R; three page-aligned disjoint
      `PT_LOAD`s at `galexy_abi::USER_IMAGE_BASE`, headers inside the R
      segment; `.eh_frame`, `.gcc_except_table`, `.debug_*`,
      `.comment`, `.note*`, `.llvm_addrsig` discarded in v0
- [x] Relocations: `R_X86_64_64`, `32`, `32S`, `PC32`, `PC64`, `PLT32`
      (direct, no PLT), `GOTPCREL` / `GOTPCRELX` / `REX_GOTPCRELX` /
      `CODE_4_GOTPCRELX` with a synthesized GOT in the R segment,
      `GOTPC32`, `SIZE32` / `SIZE64`; every 32-bit field range-checked;
      undefined weak PC-relative resolves to the location itself;
      `REL` / `.init_array` are `Unsupported` errors.
      `TPOFF32` / `TPOFF64` / `GOTTPOFF` and `.tdata`/`.tbss` link
      (Milestone 70): one TLS block in the RW segment, `PT_TLS` after
      the three `PT_LOAD`s. The loader still maps only `PT_LOAD`s
- [x] Output: `ET_EXEC`, entry `_start`, `gxld::validate` mirrors the
      loader's rules (W^X, page-aligned disjoint segments, entry inside
      the window); layout constants come from `galexy-abi`, never retyped
- [x] `gxld` binary: the GNU-ld argument subset `rustc
      -Clinker-flavor=ld` emits, `@argfile`, `-l` search; dynamic-only
      flags accepted and ignored so `rustc` drives it unchanged
- [x] `gxc` emits a relocatable object (`gxc build -c`); `gxc::elf`
      deleted; `gxc build` links through the `gxld` library;
      `test-hellogxc` green; `gxc build -c` + `gxld` CLI is
      byte-identical to `gxc build`
- [x] **Differential test (hard requirement)**: `runner/build.rs`
      builds `gxld` and re-links `hello`, `init`, `shell` and every
      `util` binary with `-Clinker=gxld` (the exact objects and rlibs
      rustc hands `rust-lld`), packs `ramdisk-gxld.tar` and the
      `galexy-os-gxld` BIOS + UEFI image; `gxld_image_run_hello_typing_e2e`
      and `gxld_image_util_typing_e2e` type the same keys as the
      `rust-lld` image and assert the same output and no ring-3 fault
- [x] Hostile input: host tests over hand-built relocatables and
      archives (truncated at every header boundary, garbage, relocation
      past its section, unknown relocation type, bad archive member)
      return `Err`, never panic
- [x] Non-goals written in `LINKER.md`: dynamic linking, `PT_INTERP`,
      `PT_DYNAMIC`, PLT, linker scripts, LTO, relaxation, string
      merging, non-x86_64
- Ring-3 `gxld` program is **not** this milestone (needs user heap +
      large files → Milestone 71); the crate is `no_std + alloc` so it
      is a thin `main` later

## Milestone 70 — `std` PAL ✅

The "fork" is in-tree. `std-pal/` is the platform layer;
`scripts/galexy-std-sysroot.py` installs it into a copy of the pinned
nightly's `library/` and teaches the `cfg_select` dispatchers about
`target_os = "galexy"`. `cargo xtask sysroot` builds that tree and
`rustup toolchain link`s it. See `docs/RUSTC.md` Stage 3.

- [x] `std-pal/` + overlay script (the in-tree galexy-rust): `build.rs`
      lists `galexy`; `sys/pal/mod.rs` selects `pal/galexy`
- [x] PAL modules over `galexy-abi`: `alloc` (dlmalloc over `Map`),
      `stdio`, `time` (`Clock`), `args`, `os` (env empty, cwd
      in-process, `SysError` → `io::Error`), `fs` (file syscalls;
      `read_dir` from the files snapshot), `process` (`spawn_with` +
      `pipe` + `Wait`), `random` (`rdrand`)
- [x] Kernel: `Syscall::ThreadSpawn` / `ThreadExit` — new slot, same
      CR3, fresh user + kernel stack, join via process Cap `Wait`;
      design in `PROCESS.md` beside `Channel`; `bin/test-thread`
- [x] Kernel: `Syscall::Futex` — `wait(addr, expected)` / `wake(addr,
      n)` on the Milestone 57 park / wake state; `bin/test-futex`
- [x] PAL `thread` + `thread_local_key` with the per-thread pointer in
      FS base via user-mode `wrfsbase` (kernel never touches FS in ring
      3); `sync` from `std`'s generic futex implementations
- [x] Positional galfs `Write`: bytes land at the cursor, `seek` moves
      that cursor for `read` and `write`
- [x] Sysroot shipped the Xous way: `cargo xtask sysroot` builds
      `library/sysroot`, copies `.rlib`s and sibling `.rmeta`s into
      `lib/rustlib/x86_64-unknown-galexy/lib`, and `rustup toolchain
      link galexy`. `--check` compiles a std program with `rustc` and
      with `cargo`
- [x] `bin/test-std`: threads + `Mutex<Vec<_>>`, `std::fs` round-trip,
      `Command::new("echo").output()`, monotonic `Instant`
- [x] `toml` 1.x parsed from a ramdisk file with zero patches
- [x] Milestone 67 ABI freeze extended to `ThreadSpawn` / `ThreadExit`
      / `Futex` and `SysError::TimedOut` (`docs/ABI.md`)
- [x] Every `galexy-rt` / PAL syscall stub is `#[inline(never)]
      extern "C"` (cg_clif on-OS must never meet `asm!`)
- [x] `gxld` grows `TPOFF32` / `TPOFF64` / `GOTTPOFF` and lays
      `.tdata`/`.tbss` out as one block with `PT_TLS`. The loader still
      skips non-`PT_LOAD` headers; `has-thread-local` stays false

## Milestone 71 — Capacity for a compiler process ✅

- [x] `-m 2G` in the runner and `cargo run`; frame bitmap past 512 MiB
      (the Milestone 6 open box; 4 GiB of frames); `Map` budget per
      task up to 1 GiB (`USER_HEAP_PAGES = 262_144`)
- [x] Spawn-time user stack size (the leader stays 4 pages; a spawned
      thread defaults to 16 pages and may ask for 8 MiB,
      `THREAD_STACK_PAGES_MAX = 2048`). Milestone 72 raised that
      ceiling to 17 MiB (`4352` pages) for compiler threads
- [x] galfs large files: 4 KiB blocks, 32-bit lengths, double
      indirection, files of 64 MiB, behind the same file body. The
      live volume is the RAM fallback (writes past the v12 32 KiB
      file promote; they are not sealed into a v12 disk). Host
      `galexy-galf` v13 is the on-disk large format: extent map, pool
      sized to the disk, `check_image` accepts it, v12 images still
      check. The kernel still loads and syncs v12 only
- [x] `MAX_OPEN_FILES` 8 → 64 (heap table at spawn, before the IRQ
      gate); `SPAWN_ARG_MAX` 256 → 4 KiB via `user_copy`.
      `PROC_CAP_BASE` moves to `0x80` so 64 file caps do not overlap.
      `SPAWN_WITH_CAPS` nibbles still name slots 0–14
- [x] Sysroot `.rlib`s packed into the ramdisk tar under `rust/`
- [x] `bin/test-big`: allocate 300 MiB, write and re-read a 20 MiB
      file, hash check (KVM only); `test-fsck` checks the live v12
      table and a promoted large file; host tests check a sealed v13
      image, including a 64 MiB file
- [x] Ring-3 `gxld` program (`gxldos`): thin `main` over the Milestone
      69 crate; input Caps and the output Cap are installed at spawn,
      no path opens; `bin/test-gxld` links two objects into a program
      that exits `0x71`
- [x] KVM-only marker for Phase 11 tests in the runner
      (`phase11_kvm_only`; `test-big` skips without KVM)

## Milestone 72 — `rustc` cross-built for Galexy (Cranelift only) ✅

- [x] Stage 1 Cranelift `rustc` for the Galexy host
      (`scripts/build-galexy-rustc.sh`, `scripts/galexy-rustc.patch`,
      nightly-2026-10-08 / `1d81eb4ad`). `channel = "nightly"` so the
      guest version matches stage 0's `core` metadata.
      `download-ci-llvm = false`: this build never compiles LLVM.
      `./x.py build --stage 1 compiler/rustc --host` the JSON (stage 2
      is not run). One static ELF
- [x] Builtin `x86_64_unknown_galexy`. On-OS `--print cfg` uses that
      name. `--emit=obj` passes `/x86_64-unknown-galexy.json` so the
      spec hash matches the stage 0 rlibs
- [x] Patches, cfg-gated on `target_os = "galexy"`: memmap reads into
      a `Vec`; `jobserver` already picks its non-unix dummy (no
      crates.io patch); `getrandom_backend="rdrand"`; `stacker` and
      `psm` are outside the rustc link closure; `ctrlc` is cfg'd off;
      `compiler-builtins-mem` supplies `memcpy`. `target-lexicon`
      maps the triple to none+elf
- [x] `panic=abort`. `FatalError::raise` calls `process::exit(1)`:
      `resume_unwind` cannot be caught, so a diagnostic would otherwise
      abort the process (code 134). `unwinding` stays a follow-on
- [x] `test-rustc` ramdisk: the ELF, the JSON, and `libcore` plus
      `compiler_builtins` (rlib and rmeta). `rustc_obj_matches_host`
      (TCG when KVM cannot create a vCPU): `--print cfg`
      (`target_os="galexy"`, `panic="abort"`), `mismatched types`
      exits 1, and `--emit=obj` section and symbol sizes match the
      host Cranelift object. Compiler threads are 17 MiB, including
      the codegen coordinator. SSE is on for every CPU. The RAM store
      is 80 MiB so `core`'s metadata fits. On-OS linking is Milestone 73

## Milestone 73 — Link on Galexy, run the result (Phase 11 gate) ✅

- [x] `gxld` (Milestone 69 / 71) links cg_clif output: rlib archives
      with the `lib.rmeta` member skipped, `TPOFF32` for TLS (landed in
      Milestone 70), `.eh_frame`
      kept once `unwinding` lands; host differential test against
      `rust-lld` on the galexy-target sysroot + `hello.rs`.
      `hello-lld` and `hello-gxld` both boot and print the line.
      `.eh_frame` waits on `panic=unwind`
- [x] Fallback only if `gxld` cannot cope: port `wild` (`fork` and
      `mimalloc` off, `--threads=1`, `memmap2` → read-into-memory).
      Not taken: host and on-OS `gxld` both linked the sysroot hello
- [x] `rustc_session`: galexy default `-Clinker=gxld`,
      `linker-flavor = gnu`; spawned over `spawn_with` with stdio pipes.
      The target JSON is unchanged. The linker, `--image-base`, and
      `--no-pie` are injected after the spec loads, and the link line
      is an `@` response file. `std` closes every file cap in
      `rt::cleanup` so the linker's stdout pipe reaches EOF before `Wait`
- [x] `test-rustc-hello`: in ring 3, `rustc hello.rs -o hello` on galfs,
      `./hello` prints `hello from rustc on galexy`; a second on-OS
      program using `std::fs` + `std::thread` runs.
      `rustc_hello_runs` under TCG
- [x] Docs: `RUSTC.md` stages ✅; README "Rust on Galexy" section;
      `COMPILER.md` notes `gxc` was removed and `rustc` is the compiler
- [x] Stated non-goals: `cargo` on-OS, proc macros on-OS, rebuilding
      `rustc` / `std` on Galexy, LLVM / `lld` / `mrustc` / libc

## Milestone 74 — A login image that carries `rustc` ✅

The compiler is a ramdisk label, and the shell already starts a
ramdisk program whose name is the whole line (`launch`). It is not a
login command because only `test-rustc` and `test-rustc-hello` embed
that ramdisk. The shared ramdisk stays the ~24 MiB userspace set.
Putting the compiler in it would add ~214 MiB of ELF plus ~90 MiB of
sysroot to every BIOS and UEFI image the runner builds. CI does not
run `x.py`.

- [x] `galexy-os-rustc`: the normal kernel with the Milestone 73
      ramdisk (`rustc`, `gxld`, the target JSON, `srlib/*`). Built
      only when `target/galexy-rustc/rustc` exists. Every other image,
      including `cargo run`, keeps the small ramdisk
- [x] `cargo run --rustc` boots that image. When the ELF is absent the
      runner says so and does not pretend the small image has a
      compiler. Milestone 96 later boots `galexy-os-desk` from a
      plain `cargo run` when the ELF exists. These boxes record
      what Milestone 74 itself shipped
- [x] The new boot test skips when `GALEXY_HAVE_RUSTC` is not `1`,
      same rule as `rustc_hello_runs`. It reaches the login prompt,
      and typing `rustc` with no arguments runs the compiler (a
      diagnostic, not `command not found`).
      `rustc_image_login_typing_e2e` under TCG

## Milestone 75 — Install the sysroot on that boot ✅

`rustc` reads `/x86_64-unknown-galexy.json` and
`/lib/rustlib/x86_64-unknown-galexy/lib/` (no spec-hash suffix). The test kernels copy
those files in `install_sysroot`. The login kernel does not, so a
ramdisk label is not enough. `core`'s `.rmeta` is ~66 MiB and a v12
disk file is capped at 64 MiB, so the copy goes through
`import_promoted` into the RAM store (80 MiB per file, 128 MiB pool)
and is repeated every boot. It is not sealed to disk. Do not bump
`DISK_VERSION`.

- [x] On the normal kernel, when the ramdisk contains `srlib/`, import
      the JSON and every `srlib/*` entry before init, the same paths
      `test-rustc-hello` uses. The small ramdisk has no `srlib/`, so
      every other image pays nothing
- [x] One import per file, not a userspace loop through the 1 KiB
      `read`/`write` staging buffer
- [x] Serial line `rustc-sysroot: N entries`, then the login prompt.
      The 128 MiB pool stays. The hello compile already fit beside the
      ~90 MiB sysroot; raise the pool only if this image's compile
      fails for lack of space.
      `rustc_image_login_typing_e2e` under TCG (`rustc-sysroot: 33 entries`)

A later boot of a sealed disk loads that image over the RAM table, so
the pre-unlock copy is gone and `rustc test.rs` reports
`target file "/x86_64-unknown-galexy.json" does not exist`. The import
runs again after unlock, from the main loop. The shell also passes
`--edition 2024` when the line did not, so a bare `rustc file.rs` does
not stay on edition 2015.

## Milestone 76 — Pass arguments to a ramdisk program ✅

A line with a space that is not a builtin prints `command not found`.
`launch` starts the program with an empty argv and returns the prompt
without waiting. `rustc hello.rs -o hello` is that shape. Pipelines
already split stages and pass argv; a single command does not. The
shell line is 80 bytes (`LINE_MAX`). The gate command fits. Spawn's
argv blob is 4096 bytes. The shell does not rewrite the program's
own arguments except a missing `--edition`, which becomes `2024`:
`-o hello` is the bare name `hello`, which is the
ramdisk program, so create refuses it. The login compile uses
`-o /hello` (Milestone 77).

- [x] If the first word is a ramdisk program, split the rest on spaces
      into a NUL-separated argv, spawn with `SPAWN_INHERIT`, and wait
      for exit the way `launch_util` does. No new quoting. A missing
      name is still `command not found`
- [x] `LINE_MAX` stays 80. A longer `rustc` line is a follow-on
- [x] On `galexy-os-rustc`, after Milestone 75: `rustc --print cfg`
      prints `target_os="galexy"` and returns the prompt.
      `rustc_print_cfg_typing_e2e` under TCG

## Milestone 77 — Run the program the compiler wrote (Phase 12 gate) ✅

`spawn` loads a ramdisk label. `file_name_ok` rejects `/`. The sample
program `hello` is already a ramdisk label, so the file `rustc` writes
cannot reuse that name. The login directory is `/`. `echo` redirection
(`echo … > name`) can write the one-line source; that line fits in 80
bytes. A longer source is `edit`.

- [x] A spawn name that is a path (`/hello`, `./hello` from the login
      directory) loads an ELF from galfs, including a RAM-store file.
      A label with no `/` stays a ramdisk program. `spawn` stays
      experimental: `galexy-abi`, `docs/ABI.md`, and `DESIGN.md` record
      the path form in the same PR
- [x] Session tokens apply. A path outside the caller's tokens fails
      with the existing galfs error, not a loader panic
- [x] Typed E2E on `galexy-os-rustc` (skipped when the ELF was absent
      at image build): log in, write `hello.rs` with `echo`, run
      `rustc hello.rs -o /hello`, run `/hello`, and see
      `hello from rustc on galexy`. The prompt returns after each
      command. `-o hello` is `Unsupported`: that bare label is the
      ramdisk program
- [x] Non-goals stay non-goals: `cargo`, proc macros, rebuilding
      `rustc` or `std` on Galexy, `panic=unwind`, incremental
      compilation, and the compiler on the shared ramdisk

## Phase 10 — Network (before `v1.0`)

Plan: `docs/NET.md`. A lane is the application object. The kernel
moves frames. `net` speaks the protocols. Milestone 80 gets an
address and sends one datagram before any TCP. No `socket`.

## Milestone 78 — Wire

virtio-net on the modern PCI path. No IP in the kernel.

- [x] **Device**: virtio-net 1.x + MSI-X, driver beside `virtio_blk`,
      q35. The runner attaches `virtio-net-pci` to QEMU user
      networking. Link comes up. The MAC is read from the device
      config and logged
- [x] **Cap `0x8009`**: the test kernel holds it. Transmit is consumed
      and the interrupt fires. A second task that reads the Cap is
      `AccessDenied`
- [x] **DMA**: one descriptor per physically contiguous run. A buffer
      that straddles two non-adjacent frames leaves a sentinel in the
      next frame untouched (`dmasplit` shape)
- [x] No IP header parse. A peer's reply waits for Milestone 80
- [x] Row in `docs/DEVICES.md` stays `planned` until this box is
      checked, then `landed`

## Milestone 79 — Service

- [x] Ramdisk `net`, init row `restart` + autostart. It is the only
      holder of `0x8009`. `MAX_PROC_CAPS` stays 16
- [x] The service counts frames and drops them. Serial logs link up
      and the MAC
- [x] `svc status net` answers `net running`
- [x] The kernel still has no IP. The record waits for Milestone 80

## Milestone 80 — Address

- [x] `crates/galexy-netcfg`: the record is version 2. Version 1 is
      refused. Host tests round-trip it. A different version is an
      error. `DISK_VERSION` is 17
- [x] Init creates `/net` in the admin tree when missing (mode `ask`,
      no names) and gives `net` one token, `READ|WRITE` on that file
      only
- [x] DHCP client: discover, offer, request, ack. QEMU user networking
      acks `10.0.2.15/24`, gateway `10.0.2.2`. No DHCP server in
      Galexy
- [x] ARP for the gateway (8-entry cache). Then one UDP datagram,
      payload `galexy`, which the host receives
- [x] `link` answers `up` and that locator to any logged-in seat
- [x] Mode `fixed` skips DHCP. The lease is written back with its
      expiry. IPv6 and neighbor solicitation are host tests
- [x] No application Cap yet

## Milestone 81 — Carriers

TCP on the address from Milestone 80.

- [x] Host tests for the TCP machine. Software checksums
- [x] Guest smoke: `net` completes a TCP handshake with a host
      listener through QEMU user networking
- [x] No application Cap yet

## Milestone 82 — Lane

- [x] TLS 1.3 in `net`, rustls-class, pure-Rust crypto, pinned 32-byte
      key. Suites `TLS_AES_128_GCM_SHA256` and
      `TLS_CHACHA20_POLY1305_SHA256`. No TLS 1.2, no compression, no
      renegotiation, no 0-RTT, no WebPKI bundle
- [x] `Syscall::Lane` is number 35. Only the task named `net` may call
      it. Everyone else is `AccessDenied`. `read` / `write` move
      plaintext. 32 lanes, 16 KiB each direction
- [x] Host fixture: a known key finishes, a different key is rejected
- [x] Guest: a test task reads `lane ok` from the lane Cap. Session
      keys do not appear on serial or `dmesg`
- [x] `docs/ABI.md`: syscall 35 and control index `0x800A` experimental

## Milestone 83 — Names and gates

- [x] Directory: name → locator + pinned key + the token that may
      dial. The actor list is not that right. Name charset matches a
      galfs component, ≤ 64 bytes. `allow`, `grant`, and `revoke`
      rewrite `/net`, and a restart of `net` keeps them
- [x] Opcodes on `0x800A`: `link`, `dial`, `allow`, `grant`, `revoke`,
      `serve`. Header matches the init stamp. Logged-out is
      `AccessDenied`. Admin bit is the kernel's
- [x] Dial of a name this seat was not granted does not open TCP.
      Reply is `access denied`
- [x] After `grant`, dial's reply carries the app end of a lane
- [x] `serve` attaches a gate (8 gates, 4 pending lanes). The next
      lane is delivered to that listener and to nobody else
- [x] Locators and ports are not a general `galexy-abi` argument.
      A name with no literal locator and no pinned resolver fails
      closed

## Milestone 84 — Fetch

- [x] Shell `fetch <name>` dials, reads the lane to EOF, prints the
      body, returns the prompt
- [x] Typed e2e: a granted seat prints the host peer's body. A seat
      without the grant sees `access denied` and the host sees no
      handshake
- [x] `std::net` stays `unsupported`

## Milestone 85 — Solid (Phase 10 gate)

- [x] A peer that opens handshakes and never finishes them is capped
      by the 5 s deadline and the lane budget. `svc status shell`
      still answers
- [x] Audit line: actor, name, first eight hex bytes of the key
      fingerprint, result. No key, no session secret, no plaintext
- [x] `THREAT.md` A6 moves from planned to defended, with these tests
      named
- [x] ABI note: syscall 35 and the net opcodes do not change shape
      after this milestone without an ABI entry

## Phase 13 — USB (before `v1.0`) ✅

Plan: `docs/USB.md`. Inventory: `docs/DEVICES.md`. See devices. Lock
the driver table. No vendor modules in this phase.

## Milestone 86 — Controller

- [x] xHCI on q35, QEMU `qemu-xhci`. Cap `0x800B`. A second task that
      reads it is `AccessDenied`
- [x] DMA splits at a physical discontinuity; a sentinel stays
      untouched
- [x] The interrupt fires. No descriptor walk yet

## Milestone 87 — Devices

- [x] Ramdisk `usb` under init is the only holder of `0x800B`.
      `svc status usb` answers `usb running`. `MAX_PROC_CAPS` stays 16
- [x] Device and configuration descriptors, inside the budgets in
      `USB.md`. A hostile length is `BadValue` and the bus stays up
- [x] The runner attaches one QEMU USB device with a known ID. `list`
      on `0x800C` prints it. The device does not become the keyboard
- [x] Any logged-in seat may list. A logged-out send is `AccessDenied`

## Milestone 88 — Contract (Phase 13 gate)

- [x] Driver table at `crates/userspace/usb/src/drivers/mod.rs` names
      no vendor module. An unmatched device is listed and not claimed
- [x] A test row claims a fake device; removing the row means the
      module is not called
- [x] `docs/DEVICES.md` matches the code. The e1000e and CDC-NCM rows
      stay `unwritten`
- [x] A driver outside the table is not reachable

---

## Phase 14 — RustPython (before `v1.0`)

Plan: `docs/PYTHON.md`. Upstream RustPython, command `python`, on
`galexy-os-python`. No new syscall. The allow-list is the stdlib.
This phase can land beside Phase 10 and Phase 13.

## Milestone 91 — Pin and link

- [x] `scripts/rustpython.rev` pins one RustPython commit. The
      checkout is not committed. Its license notices stay with it
- [x] One static ELF for `x86_64-unknown-galexy`, nightly from
      `rust-toolchain.toml`, existing sysroot. No `std::net`, no C,
      no libc. The target JSON is unchanged
- [x] The ELF passes the same loader check as
      `cargo xtask sysroot --check`. It does not have to boot
- [x] Host build does not pass `--sysroot` of this repository

## Milestone 92 — Allow-list

- [x] `scripts/python-allow.txt` is the frozen set, starting with
      `builtins`, `sys`, and `io`. A host test fails when the build
      freezes a name that is not listed
- [x] An import outside the list is `ImportError`. The process stays
      up
- [x] `socket`, `ssl`, `pip`, `venv`, `subprocess`, `ctypes`,
      `sqlite3`, `os.fork`, `os.exec`, `os.system`, and `os.environ`
      are not on the list
- [x] `time.monotonic` is `Clock`. `time.time` is `Date` and raises
      when the date is unset. The PAL's uptime fallback is not what
      Python reports
- [x] If `open` needs `os`, that module is only the path and flag
      surface `std::fs` already has. Every other `os` function raises

## Milestone 93 — Ring 3

- [x] `bin/test-python` prints `hello from python on galexy` and
      exits 0
- [x] A failed import does not panic the kernel
- [x] A stack or heap fault updates the budget table in `PYTHON.md`
      and `PERF.md` before the runner changes. `DISK_VERSION` stays
      12. Guest RAM stays 2 GiB unless that table says otherwise

## Milestone 94 — Files

- [x] The test kernel reads a galfs file the task has a token for
      and writes a second file
- [x] A path with no token is a Python exception and a non-zero
      exit. The kernel does not panic
- [x] `time.time` raises while `Date` is unset, and agrees with
      `Date` after it is set. `time.monotonic` still follows `Clock`

## Milestone 95 — Image

- [x] `galexy-os-python` carries `python`. `cargo run --release --
      --python` boots it. `cargo run` stays the small image.
      Milestone 96 replaced the flag: `cargo run` boots
      `galexy-os-desk` with no flag. This box records what
      Milestone 95 itself shipped
- [x] The runner skips the image when the ELF was absent at build.
      CI does not download RustPython
- [x] `python` with no arguments is the REPL. `exit()` returns to
      the prompt

## Milestone 96 — Run it (Phase 14 gate)

- [x] `python_hello_typing_e2e` on `galexy-os-desk` (TCG, skipped
      when the ELF was absent): log in, `echo` a `hello.py`, run
      `python hello.py`, see `hello from python on galexy`
- [x] The same login runs a program that reads one galfs file and
      writes another. The prompt returns after each command
- [x] That run leaves no child task
- [x] Non-goals stay non-goals: CPython, `pip`, sockets, a Python
      service, and a copy of the RustPython tree in this repository.
      `python` with no file is the REPL (`>>>`, `exit()`)

---

## Phase 15 — Sealed commits

A commit should cost the bytes that changed, plus one metadata seal
and one flush. That is the small-fsync class. It is not ext4, APFS,
NTFS, or ZFS on NVMe. Plan: `docs/GALFS.md` → Scheduled commits.
This phase can land beside Phase 10 and Phase 13. It does not move
the `v1.0` tag. Desktop-class throughput stays the non-goal in
`THREAT.md`.

## Milestone 97 — One request for the slot

No format change. The volume stays the large-slot layout from
Milestone 98 (64 KiB, `DISK_VERSION` 17 after Milestone 99). The
128-entry virtio queue is the descriptor chain for one command,
not 128 commands.

- [x] **One chain**: a dirty sync is one virtio data request for the
      64 KiB metadata slot (128 sectors), then one flush, then the
      generation publish. The 32-sector batch cap is not what limits
      this transfer. The chain allows 126 data descriptors
- [x] **Still one command**: one request header, one status byte,
      the device lock held across the wait, and the CPU that holds
      the buffer stays pinned. A second in-flight command is not
      added. galfs still has one disk buffer
- [x] **Measure**: `PERF.md` records one sync under TCG. On a host
      where `KVM_CREATE_VCPU` fails, the KVM cell stays empty with
      the same note the other KVM cells use. The number is not a
      gigabyte-per-second budget
- [x] **ATA**: PIO stays the legacy fallback. This milestone does
      not make it the fast path

## Milestone 98 — Kernel large volume

The kernel formats and loads the large-volume image. File bytes
leave the sealed slot. Host `galexy-galf` v13 is that shape for
file bytes: two 64 KiB metadata slots, then a 4 KiB pool
(`MIN_DISK_BYTES` = 8 MiB, files up to 64 MiB, eight extents per
file). Its payload names 32 files and does not carry actors,
shares, or quotas.

- [x] **Layout**: two 64 KiB sealed metadata slots, then a 4 KiB
      data pool sized to the disk. A commit writes the changed
      blocks, seals the inactive metadata slot, flushes, then
      publishes. Unchanged blocks stay where they are
- [x] **The login volume stays galfs**: actors, objects, shares,
      and quotas are in that metadata. Do not mount the 32-file
      map as the volume `cargo run` uses. If the live table plus
      extents does not fit the current v13 payload, the version
      moves past 13 in this same change, with `galexy-galf`
- [x] **Version**: `DISK_VERSION` moves in the kernel and in
      `galexy-galf` together. A v12 image is refused with the
      existing foreign-version line. The operator deletes
      `galfs.img`. There is no silent migrate
- [x] **Survive**: a 1 MiB file is still there after reboot. The
      commit's data is that file's blocks plus one 64 KiB metadata
      slot, not the other actors' bytes
- [x] **Still RAM**: `core`'s metadata is about 66 MiB. The 8 MiB
      test image cannot seal it, so it stays in the RAM store.
      `GALFS.md` and `RUSTC.md` say so. v16's format ceiling is
      1,048,576 names and 64 GiB per file; that ceiling is not the
      counted desk-compile file count in Milestone 99
- [x] **Extents**: eight per file, as in host v13. A file that
      needs a ninth is `NoResource` unless this milestone raises
      that cap in the same version bump

## Milestone 99 — Object table for a desk tree (Phase 15 gate)

128 objects, and host v13's 32 files, do not hold a source tree
plus a sysroot. `rustc` outputs already live in the RAM store for
that reason.

- [x] **Count**: after Milestone 98 is the volume `cargo run`
      mounts, count the files one desk compile needs (the imported
      sysroot plus the objects `rustc hello.rs` writes). Write
      that count in `GALFS.md` and `PERF.md`. The count is 41
- [x] **Size the table** to that count. The count is a format
      change: `DISK_VERSION` moves to 17 with `galexy-galf`, the
      previous image is refused, and the operator deletes
      `galfs.img`. The 1,048,576 ceiling stays; an 8 MiB image
      holds a few thousand names, which covers 41
- [x] **Dual slot**: write the inactive metadata, AEAD, flush,
      publish. A crash recovers the previous metadata slot. The
      new objects are absent. There is no journal
- [x] **Non-goals stay out**: `async` / `await`, several virtio
      commands in flight, POSIX, mmap, sparse files, hard links

## Milestone 100 — Sense in the editor

`edit` already colors Rust, Python, Lisp, JSON, CSV, TOML, and XML,
reports one diagnostic, and completes a word on Ctrl-T. This milestone
is the next step for Rust and Python: suggestions while typing, from
the buffer, still inside the editor. rust-analyzer and a Python
language server stay off the image.

- [x] **As you type**: after a letter or `_`, the status line lists up
      to eight completions for the prefix under the cursor. Ctrl-T
      still cycles them. Esc or a non-word key clears the list. The
      list is the same words Ctrl-T already knows: language keywords,
      then identifiers already in the file
- [x] **Rust names**: a `fn`, `struct`, `enum`, `trait`, `const`,
      `static`, or `let` binding in the buffer is a completion, with
      the line number on the status line when that name is the one
      shown. A name that is not in the buffer is not invented
- [x] **Python names**: a `def` or `class` in the buffer is a
      completion the same way. Indent and `:` diagnostics stay as
      they are
- [x] **One row**: the list does not cover the text. It replaces the
      diagnostic on the status line while it is open, and the
      diagnostic returns when the list closes
- [x] **Proof**: `edit t.rs` typing `pri` shows `println` before
      Ctrl-T. `edit h.py` typing `pri` shows `print`. A boot test
      covers both
- [x] **Out of this milestone**: type-aware completion, signature
      help, go to definition across files, and running an external
      language server

## Milestone 101 — Repair a bad share into the other slot

Host `galfs-fsck` already reports a share that names a missing
actor, an empty object, or no rights. Recovery was "keep the other
slot." This milestone writes a corrected copy into the inactive
slot. The previous slot stays, so a torn write of the new one still
decodes as the older generation.

- [x] **Only bad shares**: `repair_image` clears those rows and
      seals generation+1 into the other slot. A cycle, a bad kind,
      a missing block, a missing admin, or two corrupt slots is
      `RepairStop::Unrepairable` and the file is not written.
      `Ok(None)` means the newest slot was already clean
- [x] **The tool**: `galfs-fsck <img> --repair` rewrites the image
      and prints `repaired slot {} generation {} cleared {}`. The
      volume key is wiped after the seal. Nonces for the new slot
      are public; the existing key stays wrapped under the
      passphrase
- [x] **Proof**: `repair_writes_a_new_slot_and_leaves_the_old_one`
      plants a share on an empty object, checks the new slot, then
      tears that slot and sees the old generation win.
      `repair_refuses_a_broken_tree` leaves the image unchanged
- [x] **Out of this milestone**: rewriting inode blocks, orphan
      files, or a second indirect block. Object `len` is already
      `u64`

## Milestone 102 — USB boot keyboard

The bus already lists the QEMU keyboard (`0627:0001`). The driver
table was empty, so keys stayed on virtio-input and PS/2. This
milestone is one boot-protocol driver. A different device is listed
and not claimed.

- [x] **One row**: class 3, subclass 1, protocol 1.
      `crates/userspace/usb/src/drivers/hid_kbd.rs` is the only
      module. `docs/DEVICES.md` names it. The tablet
      (`0627:0001`, protocol 0) stays unclaimed
- [x] **Arm**: the service writes one byte, the port, on Cap
      `0x800B` before it prints the list line. The kernel checks
      the stored configuration again. `SET_CONFIGURATION` and
      Configure Endpoint must succeed. `SET_PROTOCOL` and
      `SET_IDLE` are attempted and ignored if the device refuses
- [x] **Keys**: an interrupt IN on endpoint 1. Newly pressed
      usages become keystrokes, including Ctrl-C. The report is
      compared with the previous one so a held key is not repeated
      every poll
- [x] **Proof**: `usb_list_shows_the_keyboard` attaches the
      keyboard and a tablet, with virtio-input and the i8042 off,
      so the login keystrokes after `0627:0001` come from usb-kbd.
      The serial has `claimed hid-kbd`, `unclaimed`, and
      `[xhci] hid armed`. `usb_test_passes` still exits success
      with the tablet on the bus
- [x] **Out of this milestone**: a USB mouse, a hub, and any NIC.
      The e1000e and CDC-NCM rows stay unwritten

## Milestone 103 — Python reads a lane

`fetch` already dials a granted name. A Python program can do the
same call. `socket` stays off the allow-list. There is no new
syscall.

- [x] **`import lane`**: `lane.read(name)` is dial opcode 2 on Cap
      `0x800A`. The reply's first eight bytes are the lane. The
      function reads that lane to EOF and closes it. The actor is
      `whoami`. A missing grant is `OSError`
- [x] **Allow-list**: `lane` is a line in `scripts/python-allow.txt`.
      `socket` was absent for this proof. The host test
      `python_allow::allow_list_covers_frozen_and_blocks_the_rest`
      checked both. Milestone 109 adds `socket` after this run
- [x] **Proof**: `python_lane_typing_e2e` grants `echo`, runs
      `print(lane.read("echo"))`, and expects `lane ok`. That boot
      printed `lane ok` and `ImportError` for `import socket`, with
      one handshake. The `ImportError` line moves to Milestone 109

## Phase 16 — Cards, then a reachable machine

Milestones 103–119 have landed. Milestone 83 and Milestones 110–119
are checked. A passed address, a port, bind, listen, and one
datagram are cards. Milestone 117 is SSH. Milestone 118 is one
outbound card. Milestone 119 stores that card in the share slot.
The KVM rows under the `v1.0` gate stay open. Do not tag `v1.0`.
`docs/ROADMAP.md` is the phase.

Milestones 120–124 are one address type for v4 and v6. Those
boxes stay open. This plan does not check them and does not tag
`v1.0`.

## Milestone 104 — Prove four and eight CPUs

`boot_aps` (`arch/cpu.rs`) already starts every enabled MADT
local-APIC id after the BSP. `MAX_CPUS` is 8. The runner, the
suite, and `cargo run` pass `-smp 2`, and `test-smp` asserts
`online == 2`. Nothing in the start loop stops at two.

- [x] **Four and eight**: one test kernel, not the whole suite,
      boots at `-smp 4` and at `-smp 8`. Serial shows
      `online=4` and `online=8`, and each AP rank prints
      `online`. The shell stays on the BSP
- [x] **The ceiling, written where the code stops**: a ninth
      enabled type-0 record panics. `enabled_ids` is `[u8; 8]` and
      `cpus` is not capped, so `enabled_ids()` slices off the end.
      MADT types `0xA` and `0xB` are ignored. `send_init` /
      `send_sipi` take a `u8`. This milestone does not raise
      `MAX_CPUS`, does not parse x2APIC processor records, and
      does not widen the IPI destination
- [x] **Out of this milestone**: moving the framebuffer, the
      keyboard IRQ, or the shell off the BSP

## Milestone 105 — The network card is the firewall

A dial is allowed when the caller's name is a string in
`Name.actors`. Ping is any logged-in seat. The `net` service holds
one token, on `/net` only. That is not how storage gates an object.

- [x] **One object per name**: the locator and the pinned key stay
      in the service record. Who may use the name is a galfs token.
      Read is dial. Write is accept. `may_dial` becomes
      `resolve_and_check`. The actor strings are not an authority
      once the token exists
- [x] **Default deny**: a dial, a ping, or an accept with no token
      does not open TCP. Logged-out stays `AccessDenied`. The check
      is in `net`. The kernel still only moves frames
- [x] **No second language**: no chains, no interface match, no
      packet filter. Admin mints the token with the `grant` the
      tree already has
- [x] **Proof**: a seat without the card sees `access denied` and
      the peer sees no handshake. A seat with the card still
      fetches. A ping without a card is denied
- [x] **Out of this milestone**: iptables, nftables, eBPF, NAT,
      raw frames, promiscuous capture, and a port in the syscall ABI

## Milestone 106 — A USB device is a card

Cap `0x800B` is the task named `usb`. Cap `0x800C` is any task
with `fs_root` set. Init does not grant a USB object. A claim is
the driver row plus the port byte.

- [x] **One object per listed device**: `usb list` and a claim
      require a token on that object. The controller cap stays
      with the task named `usb`
- [x] **A seat without the card**: logged in, `usb list` returns
      `access denied`. A seat with the card sees the list line
- [x] **The keyboard stays in the service**: arm still types.
      Holding the card does not hand HID reports to another program
- [x] **Out of this milestone**: a new controller, a vendor driver,
      and a `DISK_VERSION` bump. If a device will not fit an
      existing object, stop and name the layout. Do not guess one

## Milestone 107 — The program asks

Access is a grant. A program that wants the network or storage,
and does not hold the card, does not fail inside the library
with no one watching.

- [x] **One line**: the foreground seat prints `<name> wants the
      network` or `<name> wants storage`. Yes installs a token for
      this run of that task. No is `AccessDenied` and the program
      stays up. A second ask for the same right in the same run
      does not print
- [x] **The seat answers**: the shell reads yes or no. The kernel
      does not draw a dialog. No new syscall number unless `grant`
      cannot carry the ask. If it cannot, stop and say why before
      adding a number
- [x] **Already held**: a task that has the token does not ask
- [x] **Out of this milestone**: a system-wide "always" that
      survives reboot, a prompt on every packet, and a grant the
      program can mint for itself

## Milestone 108 — Rust connects

A compatibility layer keeps the name programs already call.
`std::net::TcpStream::connect` on the galexy target asks (Milestone
107), then dials a granted name through `net`. The value the caller
holds is still a lane. There is no socket syscall and no second
stack. rustls stays in the service. The PAL does not parse TCP.
This is not a Berkeley socket: the call does not take an address,
a port, or a socket option. Reaching a host past `10.0.2.2` is
Milestone 111, not this one.

- [x] **`TcpStream::connect`**: the name stays. It asks, then dials
      a granted name. The value is a lane
- [x] **Still refused here**: `bind`, `listen`, UDP, `setsockopt`, and
      any call that passes an IP or a port. This milestone does not
      grant them. They stay refused until the milestone that names
      that card (112 address, 113 port, 114 bind, 115 listen, 116
      UDP). Those later cards are not a quieter spelling of `connect`
- [x] **Proof**: a program on the login image connects to a granted
      name after the seat answers yes, and is denied before that
      answer. The peer sees no handshake on the denial
- [x] **Out of this milestone**: a socket syscall, a second stack,
      a C shim, and enabling `std::net` for the host target

## Milestone 109 — Python connects

Milestone 103's boxes were checked by a run of
`python_lane_typing_e2e` (`lane ok`, and `ImportError` for
`import socket`). This milestone then moved that assertion.
The same test, rebuilt with `socket` on the allow-list, printed
`OSError: access denied` on no and `lane ok` on yes.

A compatibility layer keeps the name programs already call.
`socket.connect` asks (Milestone 107), then dials a granted name
through `net`. The value is still a lane. There is no socket
syscall and no second stack. This is not a Berkeley socket: the
call does not take an address, a port, or a socket option.
Reaching a host past `10.0.2.2` is Milestone 111, not this one.

- [x] **After 103**: `import socket` succeeds so the name exists.
      `socket.connect` without a card is `OSError`. After the seat
      says yes, `socket.connect` dials a granted name and the
      value is a lane, the same body `lane.read` returns
- [x] **The allow-list**: `socket` is a line in
      `scripts/python-allow.txt` in the same change, for that
      `connect` only. `bind`, `listen`, UDP, `setsockopt`, and any
      call that passes an IP or a port stay refused until the
      milestone that names that card (112–116). Milestones 112–116
      have since granted them. `ssl` and `asyncio` networks stay
      refused. The host
      allow-list test matches the file
- [x] **Proof**: `python_lane_typing_e2e`'s `ImportError` line moved
      here, to a `socket.connect` that is denied, plus one
      `socket.connect` that prints the body after yes. The boot
      showed both. The test still skips when
      `target/galexy-python/python` was not built
- [x] **Out of this milestone**: a Berkeley socket, a socket
      syscall, a second stack, CPython, and `pip`

## Milestone 110 — Resolve a name

A name with no literal locator fails closed. This milestone is the
lookup, not the dial. `net` resolves the name. The program still
passes only the name. DNS is DNS-over-TLS to a resolver the admin
pinned, the lookup `NET.md` already prefers. Plaintext UDP/53 is
refused.

- [x] **One lookup**: TLS to port 853. The resolver is pinned, and
      it is not `10.0.2.2` and not QEMU's DNS at `10.0.2.3`. The
      answer is an address other than `10.0.2.2`. The program does
      not pass that address
- [x] **The card**: no read card, no query. Logged-out is
      `AccessDenied`. A program without the card asks (Milestone
      107). Yes lasts for that run. It is not an always that
      survives reboot
- [x] **Fail closed**: no pin, a bad pin, or a timeout does not
      fall through to UDP/53. QUIC stays the later lane carrier.
      It is not this lookup
- [x] **Proof**: a run shows one TLS query and an answer that is
      not `10.0.2.2`. A seat without the card sends no query.
      Serial does not carry the resolver key. A UDP datagram to
      port 53 is absent
- [x] **Out of this milestone**: the dial (Milestone 111), a
      program-supplied resolver, raw sockets, a second stack, a C
      resolver, plaintext DNS, the `v1.0` tag, and the KVM rows

## Milestone 111 — Reach past the gateway

A program can reach a host beyond the QEMU user gateway
`10.0.2.2`, not only a pre-granted name that points at that
gateway. virtio-net stays the device. `net` stays the only packet
stack. The program passes a name. `net` resolves (Milestone 110)
and dials. Outbound TCP to the resolved address is inside `net`.
TLS stays inside `net`. The PAL does not parse TCP.

- [x] **By name**: the TCP destination is the resolved address.
      The gateway may be the next hop. It is not the destination.
      A literal locator on `10.0.2.2` does not check this box
- [x] **The card**: read dials. No card, no handshake. Logged-out
      is denied. The ask is Milestone 107, for that run only. An
      address is not authority
- [x] **One stack**: no second stack, no C stack, no raw socket,
      no promiscuous mode. The kernel still only moves frames.
      There is no new syscall
- [x] **Proof**: a granted seat reads a body from that peer. The
      peer sees one TLS 1.3 handshake. The destination is not
      `10.0.2.2`. A seat without the card opens no TCP
- [x] **Out of this milestone**: a passed IP, a passed port,
      `bind`, `listen`, and UDP. Those stay refused until 112–116.
      Also out: a public CA bundle, TLS before 1.3, `setsockopt`,
      plaintext DNS, raw sockets, the `v1.0` tag, and the KVM rows

## Milestone 112 — An address is a card

A program that passes a raw IP is still refused. This milestone
grants that exact address with a card, and no other address. The
name path in Milestone 111 does not start taking IPs. Read dials.
The path is a label. The address lives in the record, the way a
locator already does. `net` trusts the card, not the bytes the
program passed.

- [x] **One address**: admin stores it the way `allow` stores a
      locator. Read on that card lets the program pass the stored
      address. A different address does not open TCP. Holding a
      name card is not this right. No new syscall, and no new
      right bit. A new record field bumps the `galexy-netcfg`
      version. An old version is refused, not guessed
- [x] **Proof**: the seat that holds the card reads a body from
      that address. The same program with a second address, or
      without the card, is denied, and the peer sees no handshake
- [x] **Out of this milestone**: a port the program picks, `bind`,
      `listen`, UDP, `setsockopt`, raw sockets, promiscuous mode,
      a second stack, plaintext DNS, the `v1.0` tag, and the KVM
      rows. IPv6 stays a locator inside `net`. The path charset
      does not change

## Milestone 113 — A port is a card

A program that passes a port is still refused. This milestone
grants that exact destination port with a card. Source ports stay
inside `net`.

- [x] **One port**: read lets the program pass the stored port and
      no other. `0.0.0.0` is not a program argument. An address
      card from Milestone 112 does not imply a port. No new
      syscall
- [x] **Proof**: the granted port completes one handshake. A
      second port is denied. Logged-out is `AccessDenied`
- [x] **Out of this milestone**: `bind`, `listen`, UDP,
      `setsockopt`, a well-known port raced without the card, raw
      sockets, a second stack, plaintext DNS, the `v1.0` tag, and
      the KVM rows

## Milestone 114 — Bind is a card

`bind` does not exist yet. This milestone grants it for one local
address, and only with write on the address card from Milestone
112. Read does not bind.

- [x] **Write binds**: write binds the stored local address. No
      write, `bind` is denied. `0.0.0.0`, or any address the card
      does not store, is denied. No new syscall. The PAL does not
      parse TCP
- [x] **Proof**: a seat with write binds that address, and the run
      shows it. A seat with only read, or with no card, is denied
      and sends no packet
- [x] **Out of this milestone**: `listen`, the inbound handoff,
      UDP, `setsockopt`, raw sockets, promiscuous mode, a second
      stack, plaintext DNS, the `v1.0` tag, and the KVM rows

## Milestone 115 — Listen is a card

Inbound connections from outside stay closed until a card with
write is held and Milestone 83 hands the lane to that one
listener. `listen` does not exist before this run.

- [x] **Write listens**: write on the port card is the only
      accept. Without it, no gate opens. virtio-net stays the
      device. `net` stays the only stack. No new syscall
- [x] **One listener**: Milestone 83 hands the next inbound lane
      to that listener and to nobody else. That box is checked
      (`serve_hands_the_lane_to_its_listener`). The listen card
      uses that handoff. `milestones_115_and_116` is the run
- [x] **From outside**: the peer is not `10.0.2.2` answering the
      guest. The runner forwards one host TCP connection on the
      same user network. Until the write card is held, that
      connection is not accepted
- [x] **Proof**: with the write card, one program reads the
      inbound body. Without the card, the peer's handshake does
      not complete. A second listener receives nothing
- [x] **Out of this milestone**: SSH, a packet filter, raw
      sockets, promiscuous mode, a second stack, plaintext DNS,
      `setsockopt`, the `v1.0` tag, and the KVM rows

## Milestone 116 — A datagram is a card

A UDP call does not exist yet. This milestone grants one exact
peer with a card. It is not DNS, and it is not a raw socket.

- [x] **One peer**: read sends to the peer stored on that card.
      No card, nothing is sent. Write does not capture. Port 53
      stays unused. Milestone 80's datagram to the gateway stays
      inside `net`. No new syscall
- [x] **Proof**: a granted seat sends one payload and the peer
      receives it. A seat without the card sends nothing. The
      run shows no UDP/53 query
- [x] **Out of this milestone**: SSH, raw sockets, promiscuous
      mode, a second stack, plaintext DNS, `setsockopt`, the
      `v1.0` tag, and the KVM rows

## Milestone 117 — SSH and SFTP

It waits until Milestone 111 has reached a host past `10.0.2.2`,
and until Milestone 115 has shown Milestone 83's handoff. One
ring-3 Rust service. No new syscall. Milestones 118 and 119
follow it. The `v1.0` tag is still not applied.

- [x] **One service**: an init row, the same shape as `net`. The
      SSH protocol is in-tree Rust. No OpenSSH, no libssh, no C,
      and no crates.io SSH library. It does not hold the wire
- [x] **The card**: `/card/ssh`. Init creates it the way it
      creates `/card/ping`, and does not grant it. Write accepts
      an inbound session. Read lets a local program open a
      session. The program passes no address. Both use `net`. A
      missing card asks (Milestone 107), for that run only
- [x] **What it speaks**: strict key exchange, then
      `curve25519-sha256`. Host keys are Ed25519. The cipher is
      `chacha20-poly1305` or `aes256-gcm`. The MAC is the AEAD
- [x] **What it refuses**: SHA-1, CBC, `ssh-rsa`, SSHv1, FTP,
      telnet, rsh, `ssh-dss`, `hmac-sha1`,
      `diffie-hellman-group1-sha1`,
      `diffie-hellman-group14-sha1`, and a cleartext transfer. A
      client that offers only a refused algorithm gets no
      session. There is no fallback to a legacy group
- [x] **Auth and files**: the existing PBKDF2 password hash. SFTP
      is a subsystem of that session, not a second port and not a
      second daemon. The files it can touch are the galfs tokens
      the seat already holds
- [x] **Proof**: the host opens one session and reads one file.
      A local program with read on `/card/ssh` opens one session.
      Serial does not contain the host-key private bytes or the
      password. A refused algorithm fails the handshake. A seat
      without the card accepts nothing
- [x] **Out of this milestone**: a new syscall, a root shell that
      bypasses cards, a second stack, raw sockets, old
      algorithms, plaintext DNS, the `v1.0` tag, and the KVM rows

## Milestone 118 — One outbound card

Read on the exact object `/card/out/<program>` lets that program
dial. Init creates `/card/out/` and does not grant it. The
program object starts ungranted. Admin's root does not satisfy
it. An ancestor token does not. The check is an exact read
token, and the task name is the last component.

- [x] **What it dials**: any stored name, including a subdomain.
      A script host, an image host, and an API host are that one
      card. An address the program passes is that same card. The
      lookup inside a dial by name does not ask for the resolved
      address. `outbound_card_dials_two_names` reads a body from
      two names, from `img.alpha`, and from one passed address,
      and the seat is not asked
- [x] **What it does not dial**: it does not bind, listen, or
      accept. Inbound stays write on the port card. The same test
      refuses `connect --listen` and does not print `attached`.
      Datagram stays that peer's card. Ping stays `/card/ping`
- [x] **The seat**: a program with the card dials the next host
      with no line. A program without it, and without that name's
      card, still prints `<task> wants the network`. Yes is that
      name for this run. No is `AccessDenied` and the program
      stays up. Yes on a name does not install
      `/card/out/<program>`. Logged-out is `AccessDenied` and
      does not ask
- [x] **This run**: `grant r /card/out/<program> <task>` is the
      existing grant syscall. The token dies when the task exits.
      Another program asks for its own names. Per-name cards stay
      for a program that was not given this one
- [x] **The lane**: the reply on a connection that program opened
      comes back on the same lane. No second card. An empty pin
      on this card is plaintext, so an HTTP client writes the
      request and reads the response. A stored pin stays the
      one-shot TLS fetch. A dial without this card keeps that
      TLS fetch, including an empty pin
- [x] **Out of this milestone**: a suffix rule, a packet filter,
      a second stack, a raw socket, `setsockopt`, plaintext DNS,
      a new syscall, HTTPS, a general TLS stack, the `v1.0` tag,
      and the KVM rows. DNS-over-TLS on port 853 stays

## Milestone 119 — The outbound card survives reboot

`share r /card/out/<program> <actor>` records the grant. The row
is the existing 6-byte share: actor, object, read. `DISK_VERSION`
stays 17. The `/net` record stays version 2. No new syscall.

- [x] **Who receives it**: spawn installs read on that task when
      the share's actor is the one starting it. Init starts its
      rows as admin, so an admin share is on that row at boot,
      before a seat logs in, and the row dials with no ask. A
      seat-started program takes the logged-in actor's share.
      Login does not put this object on the shell. A child does
      not inherit it. A second program of the same actor does not
      hold it
- [x] **What it does not store**: the listen card is write on the
      port. This share does not store that write. A yes for that
      write still dies with the task. `unshare` drops the row
- [x] **Proof**: `test-share-disk` shares `/card/out/dial` to eve,
      reboots on the suite's sealed-slot path, and the named
      program holds the read. Login's token table does not. A
      second program does not. The host decode of the sealed slot
      shows the share, the file `dial`, and the `out` directory
      under `card`

## sec — `/policy` replaces the card objects

The checks Milestones 105–119 named as `/card` and `/usb/N` are
lines in `/policy`. Init creates that file. `sec` appends a line.
`net` and `usb` match the kernel stamp. A miss sends nothing.
There is no ask. An ancestor token does not cover the file.
`DISK_VERSION` is 18. The boxes above stay the record of what
those milestones checked. The objects they name are not created.

## Milestone 120 — One address type

The stored address, the dial, the reply, bind, listen, the
datagram, and the route are one type. A v4 value and a v6 value
are that type. Opcodes stay 1–14. There is no v6 opcode.
Listening stays a `net listen` rule. `/net` is version 3.
Versions 1 and 2 are refused. The stack does send v6. This row
keeps that, and a v4 body still comes back on the same type.

- [x] **One type**: the stored address, the dial, the reply, bind,
      listen, the datagram, and the next hop are one type. v4 and
      v6 are values of it. A dial rule stays one rule
- [x] **The same calls**: a v4 dial, bind, listen, datagram, and
      datagram receive keep opcodes 2, 8, 9, 10, and 11. Opcode 12
      stays the SSH stream. Ping stays opcode 5, and it carries
      this type. The reply is still read on that connection.
      Logged-out stays denied. A `net dial` rule takes this type
- [x] **The record**: version 3. Version 2 is refused, not guessed.
      No new syscall and no new opcode
- [x] **Proof**: `milestone_120_v4_body_same_type` reads `lane ok`
      from a v4 dial. Bare `net up` prints
      `10.0.2.15/24 via 10.0.2.2` and
      `fe80::5054:ff:fe12:3456/64`. A later
      `net up fe80::1/64 via fe80::1` prints `one gateway`:
      the router advertisement already set the one v6 gateway.
      The empty-list static line is Milestone 121
- [x] **Out of this milestone**: the parse (121), a neighbor past
      the QEMU path (122), a v6 answer from DNS (123), a v6 reply
      on the dial rule (124), a second stack, a raw socket,
      plaintext DNS, general browser TLS, a new syscall, the
      `v1.0` tag, and the KVM rows

## Milestone 121 — The parse rejects an ambiguous form

One parser for that type. The shell and `net` call it. A form
that can be read two ways is refused. A rule stores the value,
not the text. A refused form matches no rule and opens nothing.
An accepted v6 literal stays on the stack this row already has.

- [x] **Refused**: a v4 octet with a leading zero. A zone id. A
      second `::`. An IPv4-mapped form (`::ffff:192.0.2.1` and
      `::ffff:c000:201`). A dotted tail inside v6 text
      (`::192.0.2.1`). `0.0.0.0` and `::`
- [x] **One value**: two spellings of one unambiguous address are
      the same value. The parser does not guess a name into an
      address, or an address into a name. Ping stays opcode 5.
      Four payload bytes stay the v4 value. A v6 literal is text
      this parser accepts, on that same opcode
- [x] **Proof**: `galexy-core` `v4_and_v6_spellings` refuses each
      form above and accepts one v4 value and one v6 value.
      `milestone_121_refused_form_sends_nothing` types the leading
      zero, the mapped form, and `::`, each prints `bad`, and the
      seat has no `10.0.2.15`. `net up fe80::1/64 via fe80::1`
      then prints that line
- [x] **Out of this milestone**: a neighbor past the QEMU path
      (122), a v6 answer from DNS (123), a v6 reply on the dial
      rule (124), a second parser, a second stack, a raw socket,
      plaintext DNS, general browser TLS, a new opcode, the
      `v1.0` tag, and the KVM rows

## Milestone 122 — A neighbor past the QEMU path

QEMU user networking is `10.0.2.2`. ARP finds that gateway.
Neighbor solicitation is a host test. Before a program sends v6,
the service reaches one v6 neighbor or one v6 gateway that is
not that path. The next hop is the one address type. The cache
stays 8 entries. The kernel still only moves frames.

- [x] **The reach**: neighbor discovery for that next hop, the
      way ARP is for v4. One echo to that neighbor or gateway.
      The peer is not `10.0.2.2`. No lane
- [x] **The same call**: opcode 5 and a `net icmp` rule. No new
      opcode. No rule, no packet. Logged-out is denied
- [x] **Proof**: `milestone_122_neighbor_past_qemu` uses a tap,
      not QEMU user networking. `ping fd00::1` with no rule
      prints `access denied`. After `sec net icmp fd00::1 ping`,
      the seat prints `reply from fd00::1`. The address is not
      `10.0.2.2`
- [x] **Out of this milestone**: a name lookup (123), an
      application lane, listen, a second stack, a raw socket,
      plaintext DNS, general browser TLS, a new syscall, the
      `v1.0` tag, and the KVM rows

## Milestone 123 — A name can return a v6 address

Milestone 110 resolves over DNS-over-TLS. The answer today is
v4. This row lets that same lookup return a v6 value of the one
type. The program passes the name. The reply is the address.
No lane.

- [x] **The same path**: opcode 6, port 853, the pinned resolver.
      `nslookup` stays opcode 5. Not UDP/53. Not `10.0.2.3`. No
      second resolver and no v6 opcode. A v4 answer still works.
      One reply is one address. An A record wins when the
      response has one. An AAAA record is the address when that
      is the only answer. The lookup does not open a second
      connection
- [x] **The rule**: no dial rule, no query. Logged-out is denied.
      A missing pin sends nothing
- [x] **Proof**: `milestone_123_name_returns_v6` runs one TLS
      query whose answer is `2001:db8::1`, and one whose answer
      is `172.30.0.2`. `net resolve` prints each address. Serial
      does not carry the resolver key. A UDP datagram to port 53
      is absent. This row does not dial
- [x] **Out of this milestone**: the dial (124), a
      program-supplied resolver, happy eyeballs, raw sockets, a
      second stack, plaintext DNS, general browser TLS, a new
      syscall, the `v1.0` tag, and the KVM rows

## Milestone 124 — The dial rule covers a v6 reply

A `net dial` rule dials and receives the reply on that connection.
When the answer is v6, that same rule is the right. There is no
second rule for the address family. Listening stays a
`net listen` rule. This rule does not accept.

- [x] **The same rule**: a `net dial` rule dials a name whose
      answer is v6, and a v6 address the program passes. The
      reply is read on that connection. A dial by name does not
      also need a rule for the resolved address. The lane is the
      one a dial already uses
- [x] **What it does not do**: it does not bind, listen, or
      accept. Inbound stays a `net listen` rule. A datagram stays
      a `net dial` rule for that peer. Ping stays `net icmp`. A
      program with no rule sends nothing and stays up. Logged-out
      is denied
- [x] **Proof**: `milestone_124_dial_reads_v6_body`. `fetch v6name`
      with no rule prints `access denied` and the peer sees no
      handshake. With `sec net dial v6name:4582 fetch`, `fetch`
      prints `lane ok`. The rule does not name `fd00::1`.
      `fetch [fd00::1]:4582` prints `lane ok` only after a rule
      for that address. `net listen 9` prints `access denied`
- [x] **Out of this milestone**: a second stack, a raw socket,
      plaintext DNS, general browser TLS,
      a public CA bundle, TLS before 1.3, a new opcode, a new
      syscall, the `v1.0` tag, and the KVM rows. Milestones 118
      and 119 are not this row

## Milestone 125 — The resolver trusts the bundle

`net dns <ip>` is enough. The image carries the Mozilla roots.
The pin reads the domain off the certificate and the seat prints
it. The certificate must chain to that bundle, be currently
valid, and be valid for that domain. A key file is optional.
When it is passed, that raw key is the pin and the bundle is not
consulted. A certificate that chains to neither is refused, and
no query is sent.
`10.0.2.2` and `10.0.2.3` stay refused. DNS stays DNS-over-TLS
on port 853. This is the resolver only. A lane, an SSH host key,
and `net allow` do not use the bundle.

- [x] **The bundle**: pure Rust (`webpki-roots`). No C and no
      OpenSSL. The handshake checks the chain, the dates, and
      the domain taken from the certificate. The seat prints
      that domain. No key file is required
- [x] **The key file still wins**: that 32-byte key is the only
      certificate accepted. The bundle is not consulted. A
      different key sends no query
- [x] **Fail closed**: a certificate that chains to neither is
      refused. No query is sent. `10.0.2.2` and `10.0.2.3` stay
      refused, with or without a key file. Plaintext DNS and
      UDP/53 stay refused
- [x] **Proof**: `resolver_trusts_the_bundle` accepts a chain
      with no key file and refuses a certificate that does not
      chain. `resolver_pin_still_wins` sends no query for that
      certificate, accepts only the key in the file, and still
      refuses the two gateway addresses
- [x] **Out of this milestone**: WebPKI on a lane, an SSH host
      key, or `net allow`. RSA stays refused. No second stack,
      no raw socket, no plaintext DNS, no general browser TLS,
      no new opcode, the `v1.0` tag, and the KVM rows. Milestones
      120–124 have landed

## Milestone 126 — Network time

The date is unset until someone sets it, and a certificate check
refuses a pin when the clock is unset. This row sets civil UTC from
one Network Time Protocol server. It does not wait on Milestones
120–124. `Clock` stays milliseconds since boot. `Date` stays the
civil clock from Milestone 90. There is no timezone and no leap
smear.

- [x] **One query**: `net` sends one NTP packet to one address on
      UDP port 123 and reads one reply from that address. The
      transmit time in the reply sets `Date` and the CMOS chip.
      A reply from any other address is ignored. The wire must be
      up. A DNS name is one lookup on the pinned DNS-over-TLS
      resolver, then that same packet. No pin prints `access denied`
      and sends nothing. Plaintext DNS stays unused. The address is
      four bytes until Milestone 120
- [x] **Who asks**: the administrative seat. The command is
      `net time <ip>` or `net time <name>`. No new syscall. Opcode 13 on net cap
      `0x800A` appends. A logged-out seat is `AccessDenied`. A
      program that is not the administrative user is refused.
      Port 53 stays unused
- [x] **What it does not do**: no second stack, no pool, no
      background poll, no NTS. NTS needs a clock to check a
      certificate, and this row is the clock. One shot, then
      elapsed monotonic time carries `Date` the way a manual set
      does. A chip that already holds a year in 2000..=2099 still
      seeds the anchor at boot. This query replaces it
- [x] **Proof**: an unset date becomes `svc date` in UTC after one
      reply, and a certificate pin that was `clock not set` then
      proceeds. A reply from a different address does not move the
      clock. Serial does not carry a key. The `v1.0` tag stays
      unapplied
- [x] **Out of this milestone**: NTS, a server pool, a timezone,
      a leap second, a poll loop, a v6 address, a new syscall,
      the first-boot screen (128), and the KVM rows

## Milestone 127 — The first user is the administrator

A production disk has an account named `admin` and a password the
operator types at format. This row removes that account. The user
created at setup is the administrative actor. `is_admin_root` is
that actor's root. Further users from `useradd` are not.

- [x] **No `admin` actor**: format does not create a user named
      `admin`. The name and the password come from the seat. The
      name `admin` is refused. An empty name is refused. The
      password is confirmed. The format default `admin`/`admin`
      is not written. Must-change of that default has nothing to
      change on this disk
- [x] **The same rights**: the stamp's admin byte is this actor.
      `svc`, `net dns`, `net time`, `volpass`, and `sec` stay
      that user's. Another login does not get them by name.
      `su` to this user is the existing card, and the card names
      this root, not the string `admin`
- [x] **The suite**: test kernels and the disk harness may still
      format a known account so the boots keep logging in. That
      account is not created on the production image. The
      production path is Milestone 128
- [x] **Proof**: a production format has one actor, the name the
      seat typed, and `is_admin_root` is that root. A second
      `useradd` logs in and `sec` answers `access denied`. Serial
      does not carry the password
- [x] **Out of this milestone**: the setup screen (128), deleting
      the harness account from the suite, a second administrator,
      a new syscall, and the `v1.0` tag

## Milestone 128 — First boot

An empty disk does not open a login named `admin`. One seat walks
the setup, then the login prompt is the user from Milestone 127.
The disk question comes first. Formatting that disk is the install.
DHCP does not start on boot. `net up` starts DHCPv4. First boot
does not run it. Skip sends nothing.

- [x] **The disk**: the first question chooses the disk. Formatting
      it installs the system. Then the volume passphrase, confirmed.
      A mismatch asks again. No default passphrase is stored. A
      disk that is already sealed asks for the existing passphrase
      and skips the rest
- [x] **The user**: the next question is the name and the password,
      confirmed. This is the actor from Milestone 127. There is no
      account named `admin`
- [x] **The network**: the seat types a resolver address or `skip`.
      An address runs `net dns` (port 853, certificate name stored).
      No plaintext DNS. `10.0.2.2` and `10.0.2.3` stay refused.
      Skip leaves lookups refused until a later `net dns` and sends
      nothing. There is no `net time` and no `net up` on this screen.
      `net up` starts DHCPv4. `net up <ip>/<prefix> via <gateway>`
      is not built, for v4 or v6. The login prompt is still that user
- [x] **Proof**: a blank production image reaches login only after
      those answers, including skip. The actor name is the one typed.
      Serial has no `[net] addr` and neither secret. A second boot
      asks for the passphrase and then login. It does not ask for a
      disk, a user, or a resolver. Typing those answers does not
      create an account. A non-admin `useradd` is refused
      (`first_boot_is_one_time`). Skip still sends nothing
      (`first_boot_skip_sends_nothing`)
- [x] **Out of this milestone**: a static address, IPv6 address
      configuration, a second user during setup, a timezone, NTS,
      a new syscall, Milestones 120–124, the `v1.0` tag, and the
      KVM rows


---

## Known limitations / follow-ups

Open bullets below are tracked by milestone id where planned. Waived
items stay here with rationale.

- [x] ~~`rustc` can take arguments at the login shell (Milestones 74–76).
      `spawn` still cannot load the ELF it writes. Milestone **77**~~ —
      CLOSED by Milestone 77. `rustc hello.rs -o /hello` then `/hello`
      prints `hello from rustc on galexy`. A ramdisk program with
      arguments receives the query and loader grants so `rustc` can
      list the sysroot and spawn `gxld`. A galfs path does not receive
      the loader. The bare label `hello` stays the ramdisk program

- [x] ~~UEFI: timer + keyboard dead under UEFI~~ — CLOSED by Milestone 17
      (APIC family: LAPIC timer + I/O APIC keyboard route on every boot
      path; UEFI liveness + typed E2E asserted). The door to SMP is open:
      MADT CPU records are already parsed
- [x] ~~SMP~~ — CLOSED by Milestone 18 (two CPUs running the full kernel;
      pinned-at-spawn rotation, owner-reaping, per-CPU timers/E2E under
      the existing suite). The SMP-era follow-ups:
      - [x] ~~TLB shootdown IPIs~~ — CLOSED by Milestone 19 (vector 0xF8,
            lock-free handler, mailbox pool; heap growth broadcasts for
            real). Demand paging, if it remaps kernel-half pages, must
            use the same `shootdown_others` path
      - [x] ~~Load balancing~~ — CLOSED by Milestone 19 (idle-pass work
            stealing: owner flip under THREADS, entry deferred one tick,
            stolen_at cooldown). Pin-at-spawn is still the initial
            placement; only idle CPUs migrate
      - [x] `-cpu max` asserts FSGSBASE on real hardware too; a soft
            fallback is **waived** (Milestone 48 — the panic names the
            CPUID bit; KVM `-cpu host` has it on every supported host)
      - [x] Everything still single-consumer by DESIGN stays that way:
            cooperative tasks + shell + framebuffer + keyboard all live
            on the BSP (waived in the Milestone 48 concurrency note)
      - [ ] More than two CPUs is Milestone **104**. `boot_aps` already
            walks the MADT, and `MAX_CPUS` is 8. The suite still boots
            `-smp 2`. Above 8 panics (`enabled_ids` is eight long and
            the count is not capped; x2APIC processor records are
            ignored)
- [x] ~~SYSCALL leaves DS/ES/FS/GS as kernel bootstrap selectors when
      the task resumes in ring 3~~ — CLOSED by Milestone 47
      (`USER_DS_RPL3` reload on every ring-3 return tail)
- [x] ~~CPU security features (SMEP, SMAP, UMIP, KASLR) are **absent**,
      not waived; Spectre / KPTI stance unwritten~~ — CLOSED by
      Milestone 63. SMEP / SMAP / UMIP follow CPUID; KASLR randomizes
      dynamic mappings inside P4 indexes 1..=24; Spectre v1 is masked
      on the syscall number and Cap indexes. KPTI, IBRS, MDS, and CET
      are waived for v1.0 (`docs/THREAT.md` → CPU features)
- [x] ~~ELF loader panics on a hostile image instead of returning
      `SysError`~~ — CLOSED by Milestone 51 (`loader::validate_elf`
      before any map; `bin/test-badelf` is the oracle). Milestone 63
      routes every user-VA syscall copy through `arch::user_copy`
      (`stac` / `clac` when SMAP is on) and caps image page counts
- [x] ~~PBKDF2 at 10 000 iterations is a debug-QEMU budget, not a
      production cost~~ — CLOSED by Milestone 63 for actor passwords
      (GALF v12 stores `kdf_iters`; `passwd` / format write 100 000
      under `--release` + KVM, 10 000 otherwise; verify uses the stored
      count). The volume KEK stays at 10 000 (not a per-actor field)
- [x] ~~Nothing is profiled; the suite runs TCG at `opt-level = 0`; no
      release profile, no LTO, no KVM path~~ — CLOSED by Milestone 64.
      `bin/test-bench` prints microseconds; `docs/PERF.md` records TCG
      and KVM; the runner uses KVM when `/dev/kvm` is writable; release
      images are `opt-level = 3` with fat LTO and debug assertions on
- [x] ~~virtio-blk completion is a 10 M-spin poll; ATA is PIO; `echo` /
      `cat -` poll with `yield_now` until `give` lands~~ — CLOSED by
      Milestone 64. virtio-blk parks `IO_BLOCK` and completes on INTx
      (timer tick if the line is missed). ATA PIO stays the legacy
      fallback. `echo` / `cat -` receive the pipe at spawn
      (`SPAWN_WITH_CAPS`)
- [x] ~~Legacy platform paths are the only paths: PIT calibration,
      remapped 8259, PS/2 i8042, PIO IDE, legacy virtio IO BAR,
      port-based PCI config, `-M pc`~~ — CLOSED by Milestone 65.
      Default is `-M q35`, ECAM, virtio 1.x + MSI-X, virtio-input.
      PS/2, PIO IDE on `-M pc`, the legacy virtio I/O BAR, and port
      PCI config stay as named fallbacks with one regression boot each
- [x] ~~No user heap, no argv, no clock read, IPC is pipes only, one
      pipeline shape, no background jobs~~ — CLOSED by Milestone 66.
      `Map` plus a `galexy-rt` bump allocator, NUL-separated argv,
      `Clock`, capability channels, N-stage pipelines, and background
      jobs (`jobs` / `fg`)
- [x] ~~Shutdown bypasses init; no service table or `svc`; session id is
      not bound to the seat Cap~~ — CLOSED by Milestone 67. `shutdown`
      / `reboot` ask init; the service table is `restart | once |
      ignore` with backoff; audit lines carry `id=<debug id>`
- [x] ~~No `LICENSE` / `SECURITY.md` / `CHANGELOG.md`~~ — CLOSED by
      Milestone 51 (MIT; reporting + scope; one line per milestone PR)
- [x] ~~Intermittent SMP hang under host load~~ — CLOSED by Milestone
      63. A wake that lands while an idle CPU is arming its tickless
      deadline re-arms a quantum, and the owner is kicked with IPI
      `0xF7` so it leaves `hlt` (including when spawn publishes a new
      `RUNNING` thread onto an idle CPU). If a CPU with runnable threads still
      goes 2 s without entering the scheduler, the observer dumps that
      CPU's rotation, `armed_ms`, and the shootdown mailbox once
      (`[watchdog]`). The M51 symptom (soak round 2 after a child exit
      at a whole-second boundary) is the window this closes. The
      stale-serial-log harness bug from that close stays fixed
      (`serial_log_path` removes the file before QEMU starts)
- [x] ~~No network stack~~ — **Phase 10**, Milestones 78–85, landed
      (`docs/NET.md`). The `v1.0` tag waits on a KVM pass
- [x] ~~No USB stack~~ — **Phase 13**, Milestones 86–88, landed
      (`docs/USB.md`). The bus lists a device. Milestone 102 claims
      the QEMU keyboard. Other vendor drivers stay unwritten. The
      `v1.0` tag waits on a KVM pass
- [x] ~~No Python interpreter~~ — **Phase 14**, Milestones 91–96.
      `cargo run` boots `python` and, when the compiler ELF was
      built, `rustc` with its sysroot. `python hello.py` and a file
      copy are `python_hello_typing_e2e`. No new syscall. `socket`
      is on the allow-list and calls the cards. `setsockopt` stays
      off. `python` with no file is the REPL
- [x] ~~`passwd` on a sealed-disk boot hung the machine
      (galexy.os#86)~~ — CLOSED by PR #88. Two IF=0 deadlocks: a lock
      holder's heap growth waited on a shootdown ack from a CPU spinning
      IF=0 on that lock, and the BSP main loop committed galfs with IF=1
      while holding `TABLE`. Every kernel spin lock now services
      shootdowns in its relax step (`sync::Mutex`), the main-loop galfs
      entries gate IF themselves, and PBKDF2 runs before `TABLE`.
      `bin/test-lockgrow` and `passwd_on_sealed_disk_typing_e2e` are the
      regressions. `svc start|stop|restart` became admin-only in the
      same review (`docs/THREAT.md` → Review log)
- [x] ~~virtio-blk handed the device `translate(buf) + len`, so a sector
      straddling two non-adjacent frames DMA'd into whatever was
      physically next (the page table the bootloader placed between two
      `.bss` frames at a 2 MiB boundary: a ring-0 page fault inside
      galfs `DISK_BUF` on the boots where KASLR crossed it)~~ — CLOSED
      by PR #88. One descriptor per physically contiguous run
      (`push_data_descs`), page-aligned `DISK_BUF`, 32-sector batches;
      `bin/test-dmasplit` plants a sentinel in the physically adjacent
      frame and checks straddling reads and writes on both transports
- [x] `write` still rejects controls outside the console subset
      (printable ASCII, space, newline, backspace, tab, form feed, CR,
      ESC, BEL). CSI policy and the blinking cursor are Milestone 49
      (`DESIGN.md`). The reject set stays intentional
- [x] ~~There is no glob or disk-backed store yet~~ — disk-backed store
      CLOSED by Milestone 38; glob CLOSED by Milestone 50 (`*` in the
      current directory)
- [x] ~~`run` leaks the task name, and freed slots panic the table at
      64~~ — CLOSED by Milestone 26 (name copied into the slot; a
      `Freed` record is reused once no CPU is current on it)
- [x] ~~Status bar can overwrite the typing line when the screen is full~~
      — CLOSED by Milestone 24 (text scrolls above the status row)
- [ ] Framebuffer is used as the bootloader mapped it (deliberate — BootInfo
      exposes no physical framebuffer address) — **waive** unless isolation
      work needs a physical FB remap
- [x] Screen: text-mode cursor (blinking) — **Milestone 49**
- [x] Keyboard queue overflow drops the newest key, counts it, and
      warns — **Milestone 49**
- [x] Cooperative-scheduler nits: `run()` sweep fairness mid-sweep;
      TaskCtx's 8 fixed u64 slots — waived in the Milestone 48
      concurrency note (preemptive threads run user code)
- [x] TLB efficiency: every CR3 swap is a full flush (no PCID/GLOBAL
      kernel pages) — waived in Milestone 48 (suite time is KDF and PIO)
- [x] Auth hardening (crypto, prompts, sessions, least privilege) —
      **Milestone 43**
- [x] Sealed GALF — **Milestone 44**
- [x] galfs for real usage — **Milestone 45**
- [x] Storage stack — **Milestone 46**
- [x] Process/ABI/caps (process-Cap foundation) — **Milestone 47**
- [x] Memory/safety/concurrency — **Milestone 48**
- [x] Console/audit — **Milestone 49**
- [x] Shell demos — **Milestone 50**
- [x] Docs/tests/CI/soak — **Milestone 51** (no ramdisk allowlist —
      owner's call)
- [x] Review RC — **Milestone 52** (`review-rc1` tag deferred by the
      owner; every other checklist line is closed)
- [x] Init (orphan root) — **Milestone 53** (Phase 6)
- [x] Seats & service supervision — **Milestone 54**
- [x] Sessions & job Caps lite — **Milestone 55**
- [x] Time & deadlines (sleep / next-deadline arming) — **Milestone 56**
      (Phase 7)
- [x] Block & wake — **Milestone 57**
- [x] Scheduler policy freeze — **Milestone 58**
- [x] Mini Rust compiler frontend (gxr) — **Milestone 59** (Phase 8)
- [x] gxc codegen + ELF emit — **Milestone 60**
- [x] Hello via gxc in QEMU — **Milestone 61**
- [x] ~~On-OS gxc~~ — **Milestone 62** superseded by Phase 11; the
      crate was removed in **Milestone 73**
- [x] Host `gxld` — **Milestone 69**; ring-3 `gxldos` — **Milestone 71**.
      On-OS `rustc` linking — **Milestone 73**
- [x] Kernel hardening (SMEP/SMAP/UMIP/KASLR, hostile ELF, KDF cost) —
      **Milestone 63** (Phase 9)
- [x] Fast path (bench, KVM, release profile, IRQ completion) —
      **Milestone 64**
- [x] Modern platform (q35, ECAM, virtio 1.x, MSI-X, TSC-deadline) —
      **Milestone 65**
- [x] Userland completeness (heap, argv, clock, channels, jobs) —
      **Milestone 66**
- [x] Init owns shutdown and services; ABI freeze — **Milestone 67**
      (`v1.0` tag stays a separate gate)
