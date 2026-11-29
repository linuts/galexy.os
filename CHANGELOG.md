# Changelog

One line per merged milestone PR, newest first, starting at #62
(the first PR of the Phase 5 review push). Earlier history is the git
log and `TODO.md` Milestones 1–42.

Format: `#PR — Milestone — what landed`. PR numbers link to GitHub.

## Unreleased

- [#194](https://github.com/linuts/galexy.os/pull/194) — Milestones 120–124 — One address type through a v6 dial. Bare `net up` printed `10.0.2.15/24 via 10.0.2.2` and `fe80::5054:ff:fe12:3456/64`, `fetch echo` printed `lane ok`, and a second v6 gateway printed `one gateway`. A leading zero, `::ffff:192.0.2.1`, and `::` each printed `bad` and sent nothing; `net up fe80::1/64 via fe80::1` printed that line. On a tap, `ping fd00::1` printed `access denied`, then `reply from fd00::1` three times (`sent 3 received 3`). `net resolve google.com` printed `172.30.0.2` and `net resolve v6name` printed `2001:db8::1`. `fetch v6name` with no rule printed `access denied` and sent nothing; with `sec net dial v6name:4582 fetch` it printed `lane ok` without a rule naming `fd00::1`. `fetch [fd00::1]:4582` printed `lane ok` only after a rule for that address. `net listen 9` printed `access denied`. Milestone 127 is not started.
- [#193](https://github.com/linuts/galexy.os/pull/193) — Net — One address type. Up to four addresses per family and one gateway per family. Bare `net` prints every address. Bare `net up` starts DHCPv4 and DHCPv6 only on an empty list. Static is `net up <ip>/<prefix> via <gateway>` for v4 and v6 and sends nothing. `net dns` and the other address commands take an IPv6 literal. DNS options inside DHCP are ignored. First boot does not run `net up`. Skip sends nothing. `/net` is version 3; version 2 is refused. The seat printed `10.0.2.15/24 via 10.0.2.2` and `fe80::5054:ff:fe12:3456/64` with no `via`. `net up fe80::1/64 via fe80::1` printed `fe80::1/64 via fe80::1`. `net dns fec0::2 /k` printed `ok`. This libslirp answers a DHCPv6 information-request and did not lease a `fec0::` address. Boots `net_v6_print_static_and_dns` and `net_udp_and_tcp_reach_the_host` passed. Milestones 120–124 stay open.
- [#192](https://github.com/linuts/galexy.os/pull/192) — Milestone 128 — A fresh disk prints `This disk is not the system volume.`, `Choose a disk. Formatting it installs the system.`, `Disk:`, the passphrase, the account, and `Resolver address, or skip:`. Skip prints `Lookups stay refused until net dns.` and sends nothing. The first user is the administrator. There is no account named `admin`. Setup runs once. DHCP starts only from `net up`. `net up <ip>/<prefix> via <gateway>` is not built, for v4 or v6. A packet leaves only for a user action or a service they started. A sealed disk asks `Volume passphrase:` and then login. Boots `first_boot_skip_sends_nothing`, `first_boot_is_one_time`, `net_udp_and_tcp_reach_the_host`, `volume_locked_blocks_login_typing_e2e`, and `first_user_is_the_administrator` passed.
- [#191](https://github.com/linuts/galexy.os/pull/191) — Net — The seat command is `net dns`. `net pin` is no longer a command. It connects on port 853, stores the name from the certificate, and later lookups use that resolver only while the certificate still matches. DNS stays DNS-over-TLS. `10.0.2.2` and `10.0.2.3` stay refused. No new opcode. The resolver calls are `dns`. Boot `sealed_volume_date_pin_shutdown` passed: `net dns 1.1.1.1` printed `ok cloudflare-dns.com`, then `shutdown`. No `cargo clean`.
- [#169](https://github.com/linuts/galexy.os/pull/169) — Docs — The outbound-card draft does not land. Milestones 118 and 119 already shipped, and `/policy` replaced those objects. This merge keeps the current docs.
- [#190](https://github.com/linuts/galexy.os/pull/190) — Milestone 127 — The user created at setup is the administrator. A production format does not create an account named `admin` and does not write `admin`/`admin`. The seat types the name and a confirmed password. `is_admin_root` is that root. `useradd` accounts are not. The suite logs in as `owner` / `testpass` on a diskless boot and on test kernels. That account is not on a fresh production disk. No new syscall. SSH, the sec policy table, and file grants stay. Milestone 128 is still the resolver question.
- [#189](https://github.com/linuts/galexy.os/pull/189) — SSH — `ssh user@address` dials that address on port 22. A port other than 22 is `ssh user@address:port`. The password is the peer account's. Yes stores the pin on that address. The listener does not print `ssh: wait`. `milestone_117_ssh_reads_a_file` types that command, reads `note`, and refuses a bad key exchange. Ports stay 4598 and 14598.
- [#188](https://github.com/linuts/galexy.os/pull/188) — Milestone 126 — `net time <ip>` sends one NTP packet to that IPv4 address on UDP port 123 and sets civil UTC from the transmit time in the reply. `net time <name>` resolves that name once over the pinned DNS-over-TLS resolver and sends the same packet. Success, for an address or a name, prints `YYYY-MM-DD HH:MM:SS utc`. A missing rule, the wrong address, a non-admin seat, or a name with no pin prints `access denied` and sends nothing. A `net time` line in `/policy` names the caller and the address or the name. No poll, no NTS, no plaintext DNS. `10.0.2.2` and `10.0.2.3` stay refused as resolvers. No new syscall. Opcode 13 on net cap `0x800A`. The `v1.0` tag stays unapplied.
- [#187](https://github.com/linuts/galexy.os/pull/187) — Docs — Milestones 126–128 are next and do not wait on 120–124. 126 sets civil UTC from one NTP reply (`net time <ip>`, UDP port 123, no NTS). 127 makes the user created at setup the administrator and does not create an account named `admin`. 128 is that first boot: the volume passphrase, that user, then the resolver or skip. The boxes are open. This does not tag `v1.0`.
- [#187](https://github.com/linuts/galexy.os/pull/187) — sec — Dial, listen, ICMP, and USB use are rules in `/policy`. `sec net dial *.google.com:80 /Desktop/myapp`, `sec net listen *:4598 ssh`, `sec net icmp * ping`, and `sec usb use 0627:0001 usb-list`. The kernel stamps the executed file (a script keeps the script, not `python`) and refuses a logged-out seat before `net`. `net` and `usb` match the stamp and send nothing on a miss. No packet filter, no new syscall. `ping`, `fetch <name>`, and `usb list` are programs. `ssh user@address` dials that address. `net allow` still stores a pin. File tokens stay. `/card` and `/usb/N` are gone. `DISK_VERSION` is 18. An empty accept queue replies `idle` and the listener waits outside the RPC.
- [#186](https://github.com/linuts/galexy.os/pull/186) — Net — `net pin` delivers the 3263-byte DNS-over-TLS flight intact. The receive path stops at the IPv4 length, keeps the new tail of an overlap, holds one out-of-order segment, and the SYN advertises MSS 1460. A refused pin prints `rx` and the first received bytes, then `clock not set`, `certificate not yet valid`, `chain refused`, or the other cause. A good pin is still `ok` and the stored domain. DNS stays DNS-over-TLS on port 853. `10.0.2.2` and `10.0.2.3` stay refused. Record version stays 2. The kernel stack stays 64 KiB. No `cargo clean`.
- [#185](https://github.com/linuts/galexy.os/pull/185) — Host build — the login Python build gives rustc a 34 MiB stack and one cargo job.
  `icu_normalizer` SIGSEGV'd in `librustc_driver-f344ad00d19f4329.so` while `icu_casemap` and `rustpython-unicode` were still compiling. The backtrace is rustc's own handler, and the symbols are truncated. The OOM killer would be SIGKILL. The same nightly compiles that crate alone. `RUST_MIN_STACK=35651584` and `CARGO_BUILD_JOBS=1`. Finished crates stay. `target/galexy-rustc/rustc` is reused. No `cargo clean`. The nightly pin stays. The kernel stack stays 64 KiB. DNS, cards, net, and the rustc metadata workaround are unchanged.
- [#184](https://github.com/linuts/galexy.os/pull/184) — Sched — volume unlock no longer wipes init's saved iret frame. PBKDF2-HMAC-SHA256 on the caller's kernel stack is about 36 KiB, and a 32 KiB stack continued into the previous allocation, so the next return to init raised `#GP` and `svc date` and `shutdown` froze. Kernel stacks are 64 KiB. A refused `net pin` prints one short reason (`clock not set`, `certificate not yet valid`, `chain refused`, or the other cause) instead of a bare `access denied`. `10.0.2.2` and `10.0.2.3` stay refused. DNS stays DNS-over-TLS. No `cargo clean`.
- [#183](https://github.com/linuts/galexy.os/pull/183) — Sched — unlocking a sealed volume no longer panics in the disk wait. The volume-key copy was an `if let` scrutinee, so the lock stayed held while the inode map was read back. Truncate drops the table the same way before it can wait on the disk. No `cargo clean`.
- [#181](https://github.com/linuts/galexy.os/pull/181) — Net — `ping` sends three ICMP echoes and prints each round-trip time, then sent, received, and those times. A name is resolved once over the pinned DNS-over-TLS resolver. `nslookup <name>` prints the name and each address from that same ping opcode and ping card. No new card, syscall, or trust rule. No pin, or a refused certificate, still prints `access denied` and sends nothing. `10.0.2.2` and `10.0.2.3` stay refused. DNS stays DNS-over-TLS on port 853. No `cargo clean`.
- [#182](https://github.com/linuts/galexy.os/pull/182) — Sched — no syscall waits on disk, or turns interrupts on, while it holds the thread table or a galfs lock the timer takes. Those locks drop before the device transfer. A volume lock taken first stays held so metadata does not race. Block copies sit on the heap so a 32 KiB kernel stack does not overflow into the next object. `svc date` returns and `shutdown` powers off. The read/write/truncate exception from #179 is the same rule. No new opcode. DNS stays DNS-over-TLS. `10.0.2.2` and `10.0.2.3` stay refused. The resolver domain pin, cards, and the rustc metadata workaround are unchanged. No `cargo clean`.
- [#180](https://github.com/linuts/galexy.os/pull/180) — Net — `net pin <ip>` with no key file reads the domain off the certificate, prints `ok` and that domain, and later requires a certificate that chains to the Mozilla roots, is currently valid, and is valid for that domain. The address you typed stays the address. A key file still wins and the bundle is not consulted. A certificate that chains to neither is refused and no query is sent. Record version stays 2. No new opcode. DNS stays DNS-over-TLS on port 853. `10.0.2.2` and `10.0.2.3` stay refused. Lanes, SSH host keys, and `net allow` stay pinned keys. The nightly pin stays. The `rustc` ELF is not rebuilt. No `cargo clean`.
- [#179](https://github.com/linuts/galexy.os/pull/179) — Net — `net pin` no longer wedges the seat. Rewriting `/net` after the block is sealed reads it back from disk, and that halt used to run while the syscall still held the thread table. The timer takes that lock. The uptime counter stopped. The read, write, and truncate of a galfs file drop the table first. The `rustc` ELF is not rebuilt. No `cargo clean`. The nightly pin stays. DNS trust, cards, and the rustc metadata workaround are unchanged.
- [#178](https://github.com/linuts/galexy.os/pull/178) — Login — attaching the compiler sysroot after unlock no longer freezes the seat. The import holds the filesystem table with interrupts off, and admin's usage is counted once. A second `cargo run` still reuses the packed userspace ramdisk. The `rustc` ELF is not rebuilt. No `cargo clean`. The nightly pin stays. DNS, cards, net, and the rustc metadata workaround are unchanged.
- [#177](https://github.com/linuts/galexy.os/pull/177) — Login — the target JSON stays a ramdisk mapping, so a 0-byte append no longer panics the seat. A console write during a passphrase line is drawn on the next lines and the prompt is reprinted. A second `cargo run` reuses the packed userspace ramdisk. The `rustc` ELF is not rebuilt. No `cargo clean`. The nightly pin stays. DNS, cards, net, and the rustc metadata workaround are unchanged.
- [#176](https://github.com/linuts/galexy.os/pull/176) — Host build — the login Python build passes `-Zembed-metadata=yes` and `CARGO_INCREMENTAL=0`.
  This nightly otherwise leaves a metadata stub in the rlib, and `cargo +galexy` reports `can't find crate` for `parking_lot`, `ascii`, and the rest of the RustPython graph. The flag rebuilds those crates in the existing target directory. `target/galexy-rustc/rustc` is reused. No `cargo clean`. The nightly pin stays. DNS, cards, net, and the rustc metadata workaround are unchanged.
- [#175](https://github.com/linuts/galexy.os/pull/175) — Host build — `cargo run` relinks a dangling `galexy` rustup toolchain before Python.
  `rustup toolchain list` still prints that name after `target/galexy-toolchain` is gone, and `cargo +galexy` then says the toolchain is not installed. A complete directory is relinked. A missing one is `cargo xtask sysroot`. `target/galexy-rustc/rustc` is reused. No `cargo clean`. The nightly pin stays. DNS, cards, net, and the rustc metadata workaround are unchanged.
- [#173](https://github.com/linuts/galexy.os/pull/173) — Milestone 125 — The DNS resolver trusts the Mozilla roots in the image.
  `net pin <ip>` is enough. A key file is optional, and when it is passed that pin wins and the bundle is not consulted. A certificate that chains to neither is refused and no query is sent. `10.0.2.2` and `10.0.2.3` stay refused. DNS stays DNS-over-TLS on port 853. Lanes, SSH host keys, and `net allow` do not use the bundle. No C, no OpenSSL, no new opcode. The `v1.0` tag stays unapplied.
- [#171](https://github.com/linuts/galexy.os/pull/171) — Docs — Milestones 120–124 plan one address type for v4 and v6.
  Cards, dial, the reply, bind, listen, datagrams, and routing use that type. The parse refuses an ambiguous form. A neighbor past the QEMU path, a DNS-over-TLS answer that can be v6, and the same outbound card for a v6 reply come before any other v6 traffic. Listening stays write on the port card. No second stack, no v6 opcode, no raw socket, no plaintext DNS, and no general browser TLS. The boxes stay open. This does not tag `v1.0`. SSH stays 117. Milestones 118 and 119 stay checked.
- [#172](https://github.com/linuts/galexy.os/pull/172) — Milestones 118 and 119 — Read on `/card/out/<program>` lets that program dial any stored name, including a subdomain, and any address. The reply comes back on the same lane. An empty pin on that card is a plaintext HTTP lane. A stored pin, and every dial without the card, stays the one-shot TLS fetch. Listen stays write on the port card. A program without the card still asks. `share r` stores the read in the metadata slot and spawn reloads it after reboot. Login does not install it. `DISK_VERSION` stays 17. No new syscall. DNS-over-TLS stays on port 853. The `v1.0` tag stays unapplied.
- [#170](https://github.com/linuts/galexy.os/pull/170) — Milestone 117 — SSH and SFTP, client and server, in one ring-3 Rust service.
  `/card/ssh` write accepts. Read opens a session. The program passes no address. `net` keeps the TCP bytes.
  Strict key exchange, Curve25519, an Ed25519 host key, and ChaCha20-Poly1305. The MAC is that AEAD.
  SFTP is a subsystem. The file read uses the seat's existing password hash and galfs tokens.
  A `diffie-hellman-group14-sha1` client gets no session. No new syscall. Opcode 14 on net cap `0x800A` is experimental, and so is `read`/`write` `r8` bit 0.
  The `v1.0` tag stays unapplied. The KVM rows stay empty.
  An empty pin asks `yes` or `no` and shows the fingerprint. Yes stores the key and writes `ssh.known`. A different key later is refused.
- [#168](https://github.com/linuts/galexy.os/pull/168) — Docs and USB cards — the `/net` record is version 2, and the wire, net-control, and lane rows are experimental.
  Opcodes 8–13 are in `NET.md`. A stored address or port is a card on `0x800A`. Dial is the read token. A string that is not an address is that name's card, not the cards of a looser parse. Init creates `/usb/1` through `/usb/16` and does not grant them, so a USB list is that card. `DISK_VERSION` is 17. `std::net` is the lane, and Python `socket` is on the allow-list. README and the plans name the card calls, the claimed keyboard, and datagram receive. SSH stays 117.
- [#167](https://github.com/linuts/galexy.os/pull/167) — Net — `ping <name>` resolves over the pinned DNS-over-TLS resolver and prints the ICMP reply.
  A missing ping card and a bad pin send no query. Port 53 stays unused. No new syscall. SSH stays open.
- [#166](https://github.com/linuts/galexy.os/pull/166) — Rust `std::net` and Python `socket` call the existing net cards: bind, listen, datagram send and receive, and an address or a port.
  A missing card asks. No leaves the program up. `setsockopt`, `ssl`, and `asyncio` stay refused. Port 53 stays refused. No new syscall. No second stack.
- [#165](https://github.com/linuts/galexy.os/pull/165) — Milestones 115–116 — write on the port card accepts one forwarded connection, and Milestone 83 hands that lane to one listener.
  Read on a datagram card sends one payload to the stored peer. Write does not capture. Port 53 stays unused.
  No new syscall. SSH stays open.
- [#164](https://github.com/linuts/galexy.os/pull/164) — Milestones 110–114 — `net` resolves a name over DNS-over-TLS and dials that address past `10.0.2.2`.
  An address card, a port card, and write on the stored local address each grant one call.
  The `/net` record is version 2. No new syscall. Listen, datagrams, and SSH stay open.
- [#163](https://github.com/linuts/galexy.os/pull/163) — Milestone 83 — `serve` hands the next inbound TLS lane to the listener that attached the gate.
  A second admin seat receives `held` and no lane. Accept still needs the write bit.
  Logged-out stays denied. Eight gates, four pending lanes. No new syscall.
  Milestones 110–117 stay open. SSH is 117.
- [#162](https://github.com/linuts/galexy.os/pull/162) — Milestones 103, 108, and 109 — `lane.read` dials a granted name and reads the lane to EOF.
  `std::net::TcpStream::connect` and Python `socket.connect` ask,
  then dial that name. The value is a lane. No is `OSError` and
  the program stays up. Yes prints the body. `bind`, UDP,
  `setsockopt`, `ssl`, and `asyncio` stay refused. No new
  syscall. Milestones 110–117 stay open. SSH is 117.
  Milestone 83 and the KVM `v1.0` rows stay open.
- [#160](https://github.com/linuts/galexy.os/pull/160) — Milestones 104–107 — `test-cpus` boots at `-smp 4` and `-smp 8`
  (`online=4`, `online=8`; the suite stays at 2). A network name
  and a listed USB port are galfs cards. Dial, ping, and accept
  with no card do not open TCP. `usb list` without the card is
  `access denied`; the HID arm stays inside `usb`. A foreground
  program prints `<name> wants the network` or `wants storage`.
  Yes is a token for that run. No is `AccessDenied` and the
  program stays up. No new syscall. `DISK_VERSION` stays 17.
  Milestone 103's guest proof, Milestone 83, Milestones 108–110,
  and the KVM `v1.0` rows stay open.
- [#157](https://github.com/linuts/galexy.os/pull/157) — Milestones 101–103 — `galfs-fsck --repair` seals a corrected share
  table into the other metadata slot. A USB boot keyboard
  (`hid_kbd`) types when the driver table claims it. `import lane`
  dials a granted name. `socket` stays off the allow-list. There is
  no new syscall.
- [#156](https://github.com/linuts/galexy.os/pull/156) — Milestones 97, 99, and 100 —
  one virtio request seals the 64 KiB slot, one desk compile names 41
  objects (GALF v17), and the editor lists completions while typing.
- [#155](https://github.com/linuts/galexy.os/pull/155) — Net — ICMP echo.
  A logged-in seat runs `ping <ip>`. The `net` service sends the request
  on the wire it already holds and prints the reply. `ping 10.0.2.2`
  reaches the QEMU gateway. There is no socket syscall.
- [#154](https://github.com/linuts/galexy.os/pull/154) — Milestones 86–88 — Phase 13 lands.
  The kernel moves xHCI transfer rings. A ring-3 service named `usb`
  lists each device. The QEMU keyboard is printed and left unclaimed.
  The driver table ships empty. There is no vendor module and no socket.
- [#153](https://github.com/linuts/galexy.os/pull/153) — Milestones 78–85 — Phase 10 lands.
  The kernel moves Ethernet frames on virtio-net. A ring-3 service named
  `net` speaks DHCP, ARP, UDP, TCP, and TLS 1.3. `fetch <name>` dials a
  granted name and prints the lane. Handshake floods stay inside the
  deadline. Inbound `serve` attaches a listener and does not yet hand
  the next lane back. There is no socket syscall.
- [#151](https://github.com/linuts/galexy.os/pull/151) — Shell — A foreground program reads one
  cooked line from `std::io::stdin` (echo, backspace, arrows, Enter, Ctrl-D).
  The shell grants the keyboard and waits. A pipe stays raw.
- [#149](https://github.com/linuts/galexy.os/pull/149) — Runner — `cargo build` writes the
  `galexy-os` images, not one BIOS and UEFI image per test kernel. Guest
  programs are packed without debug info. A leftover `nano` ELF is removed
  instead of warned about on every build.
- [#150](https://github.com/linuts/galexy.os/pull/150) — Shell — `tasks` lists each live
  program with its tty, why it waits, cpu ticks, and parent. The status
  bar counts those programs. It used to count the cooperative queue, so
  the strip stayed at `tasks 0`.
- [#148](https://github.com/linuts/galexy.os/pull/148) — Shell — `ls Desktop` and `ls -l Desktop`
  list that directory. The shell used to reject every argument except `-l`.
- [#147](https://github.com/linuts/galexy.os/pull/147) — Shell — The headless status strip
  stays on the row under the input line. The cursor stays on the prompt
  instead of being left in the bar.
- [#146](https://github.com/linuts/galexy.os/pull/146) — Shell — The live status strip is drawn
  on the headless terminal's last row. The framebuffer bar was the only
  copy, so `cargo run` never showed it.
- [#145](https://github.com/linuts/galexy.os/pull/145) — Shell — The release root lists commands,
  `Desktop/`, `lib/`, and one target file. Test programs stay on the
  ramdisk `cargo test` boots. The banner is `1.0.0`.
- [#144](https://github.com/linuts/galexy.os/pull/144) — Shell — A new disk asks for the admin password
  before the first seal. The format password `admin` is refused, so the
  image does not keep `admin`/`admin`. A diskless boot still uses that
  password and the must-change gate.
- [#143](https://github.com/linuts/galexy.os/pull/143) — Shell — Login stays closed until the volume passphrase
  opens the disk. An empty line asks again, and `USER_LOGIN` is refused
  while the volume is locked.
- [#142](https://github.com/linuts/galexy.os/pull/142) — Runner — Kernel log lines stay off COM1 unless
  `cargo run -- --debug`. Headless and `--display` share that switch.
  `dmesg` still records them, and a panic still prints.
- [#141](https://github.com/linuts/galexy.os/pull/141) — Shell — Headless Ctrl+Up redraws the shell view on
  COM1. The chord was scrolling the framebuffer only, so the terminal
  stayed on the live tail.
- [#140](https://github.com/linuts/galexy.os/pull/140) — Shell — Ctrl+Up and Ctrl+Down scroll from a
  headless terminal. That chord arrives as `ESC [ 1 ; 5 A` / `B` and
  was being read as history.
- [#139](https://github.com/linuts/galexy.os/pull/139) — Compiler — Cranelift reports `soft-float` on this ABI, so
  `rustc test.rs` is quiet about issue 162235. Rebuild the guest
  compiler with `scripts/build-galexy-rustc.sh`; `cargo run` keeps
  the ELF it already has. That script also refreshes the generated
  syscall table in an existing checkout, so `Date` stays in step
  with `std-pal`.
- [#138](https://github.com/linuts/galexy.os/pull/138) — Shell — `ls` reads the whole files snapshot, so `test.rs` and the
  binary from `rustc test.rs` show up after the sysroot. Typing that
  binary's name runs it when the ramdisk has no program by that name.
- [#134](https://github.com/linuts/galexy.os/pull/134) — Shell — Ctrl+Up and Ctrl+Down scroll the console one line. The next
  typed character returns to the live prompt. Plain arrows still recall
  command history, and Shift+Page still moves half a screen.
- [#137](https://github.com/linuts/galexy.os/pull/137) — Linker — on-OS `gxld` links on a 17 MiB thread. A one-line
  `println!` dropped a symbol map on the 4-page leader and wrote the
  guard under it (`err=0x6`, `cr2=0xc803ffff1f0`).
- [#136](https://github.com/linuts/galexy.os/pull/136) — Shell — `nano <path>` is the screen editor, with the keyboard grant.
  A renamed userspace ELF left in the target directory is not packed
  onto the ramdisk.
- [#135](https://github.com/linuts/galexy.os/pull/135) — Sysroot — `libcore`'s metadata stays a ramdisk mapping, and a stored
  admin quota below the 128 MiB pool is raised before that import. The
  login kernel no longer copies each library into 4 KiB heap blocks.
- [#133](https://github.com/linuts/galexy.os/pull/133) — Shell — sample programs live under `testing/`. `hello`, `linger`, `nap`,
  `stdmin`, `stdtest`, `bigtest`, `thread-test`, and `futex-test` are no
  longer bare commands. Init services (`stamp`, `probe`, `spare`, `bell`,
  `chime`) stay where init starts them.
- [#132](https://github.com/linuts/galexy.os/pull/132) — Shell — the screen editor command is `edit`.
  Tab inserts a tab, drawn to the next column of 8. Lisp, JSON, CSV, TOML, and XML are colored
  in the editor and report one diagnostic. A redraw hides the cursor
  until the final cell, so moving between lines does not drag the mark
  down every row.
- [#131](https://github.com/linuts/galexy.os/pull/131) — Shell — `rustc test.rs` finds `/x86_64-unknown-galexy.json` after a
  sealed volume is unlocked. The boot copy lives in the pre-unlock RAM
  tree, and loading the disk replaces that tree; the main loop imports
  the sysroot again once the volume is open. A bare `rustc` line also
  passes `--edition 2024` when the user did not name an edition.
- [#130](https://github.com/linuts/galexy.os/pull/130) — Shell — nano shows line numbers and the two shortcut rows, with a
  reverse title and status bar. `.rs` and `.py` are colored in the
  editor. The status line shows the first diagnostic, and Ctrl-T
  completes from the language's words and from names already in the
  file.
- [#129](https://github.com/linuts/galexy.os/pull/129) — Shell — backspace no longer panics the line editor, and left/right
  move inside a line. BS and DEL both delete the character before the
  cursor. Login, lock, and password prompts use the same motions.
  Arrow sequences may carry parameters (`ESC [ 1 ; 2 D`) or the SS3
  form (`ESC O D`). Each motion is one console write, so `ESC [` is
  not left open across the budget cut. The screen's horizontal cursor
  and backspace wrap across text rows. nano and the Python REPL follow
  the same keys.
- [#128](https://github.com/linuts/galexy.os/pull/128) — Shell —
  the BIOS disk image stays FAT16. A desk image of 512 MiB
  or more was formatted as FAT32, and stage 2 panics with
  `not implemented` while reading that root directory.
- [#127](https://github.com/linuts/galexy.os/pull/127) — Shell —
  a deleted Cranelift backend is reinstalled by recreating
  the component manifest paths, then `rustup component remove` and
  `component add`. Remove aborts, and add stays "up to date", while
  any manifest path is missing.
- [#126](https://github.com/linuts/galexy.os/pull/126) — Shell —
  stage 0 hardlinks the host Cranelift backend into a real
  `codegen-backends` directory. The directory symlink left by the
  previous wrapper made bootstrap's sysroot copy delete the host
  `.so`. A missing backend file is reinstalled.
- [#125](https://github.com/linuts/galexy.os/pull/125) — Shell —
  stage 0's `rustc` is `scripts/galexy-stage0-rustc.sh`.
  The cargo probe passes `--sysroot` at a stage0 tree that has no
  `codegen-backends` directory yet. The wrapper links the host
  Cranelift backend into that sysroot before the real compiler runs.
- [#124](https://github.com/linuts/galexy.os/pull/124) — Shell —
  `cargo run`'s rustc build follows `rustc --print target-libdir`
  when it checks for the Cranelift backend. A `lib64/rustlib`
  directory hides the component rustup installed under `lib/`,
  which is the probe failure that remained after the component
  was installed.
- [#123](https://github.com/linuts/galexy.os/pull/123) — Shell —
  `cargo run`'s rustc build installs the host
  `rustc-codegen-cranelift` component before `x.py`. This nightly
  has no `codegen-backends` directory without it, so stage 0's
  Cranelift probe failed on a fresh toolchain. Cargo's jobserver
  fds are not passed into that build.
- [#122](https://github.com/linuts/galexy.os/pull/122) — Shell —
  `cargo run` builds `python` and `rustc` when those ELFs are
  missing, then boots the image that contains them. `cargo test`
  does not. `GALEXY_SKIP_COMPILERS=1` still boots the small image.
- [#121](https://github.com/linuts/galexy.os/pull/121) — Phase 15
  plan — sealed commits are Milestones 97–99. A dirty sync becomes
  one virtio request, then a commit of the changed bytes plus one
  metadata seal. The login table stays. The phase can land beside
  the network and USB, and it does not gate `v1.0`.
- [#120](https://github.com/linuts/galexy.os/pull/120) — Shell —
  A login image built without the host ELFs says `python: not in
  this image` and names `scripts/build-galexy-python.sh`. The same
  for `rustc`. `cargo run` says which of the two this boot carries.
- [#119](https://github.com/linuts/galexy.os/pull/119) — Demo —
  The reviewer tour is a real two-seat card (`grant lr /Desktop shell2`,
  path `/admin@Desktop`). A seat parked on its prompt can receive the
  card. Another seat presses Enter after the volume passphrase is chosen.
- [#118](https://github.com/linuts/galexy.os/pull/118) — Auth —
  A fresh disk has no volume passphrase until the operator chooses
  one. The login screen then says to log in as admin and run
  `passwd`. `volpass` re-wraps the volume key. Test kernels still
  auto-unlock with `galfs`.
- [#117](https://github.com/linuts/galexy.os/pull/117) — Entropy —
  Salts and volume keys prefer TPM 2.0 `GetRandom`, then a UEFI
  `EFI_RNG_PROTOCOL` sample taken before `ExitBootServices`, then
  `RDSEED` / `RDRAND`, then a weak ChaCha20 stream. No new syscall.
- [#116](https://github.com/linuts/galexy.os/pull/116) — Python —
  `open` and `io.open` are `_io.open`. The raw file is `_io.FileIO`
  over `std::fs`. The prelude file class is gone. Text mode is UTF-8.
  There is no file descriptor. `fileno` and `opener` raise.
- [#115](https://github.com/linuts/galexy.os/pull/115) — Docs —
  The status pages match the desk image. `cargo run` carries `rustc`
  and `python` when those ELFs were built. `python` with no file is
  the REPL. The wiki is the reading copy of the same contract.
- [#114](https://github.com/linuts/galexy.os/pull/114) — Milestone 96 —
  `cargo run` boots `rustc` and `python` when those ELFs were built.
  No extra flag. `python hello.py` prints `hello from python on galexy`,
  a second program copies a galfs file, and `tasks` shows no child.
  `python` with no file is the REPL. The test ramdisk stays small.
- [#113](https://github.com/linuts/galexy.os/pull/113) — Milestone 95 —
  `galexy-os-python` carries `python`. `cargo run --release --
  --python` boots it. `cargo run` stays the small image. The
  runner skips the image when the ELF was absent at build.
  `python` with no arguments prints a usage line and returns to
  the prompt. There is no REPL.
- [#112](https://github.com/linuts/galexy.os/pull/112) — Milestone 94 —
  `bin/test-python` reads a galfs file the task holds a token for
  and writes a second file. `builtins.open` is `std::fs` because
  `_io.FileIO` needs host_env. A path with no token is `OSError`
  and a non-zero exit. `time.time` raises while `Date` is unset
  and agrees with it after `set_secs`. `time.monotonic` follows
  `Clock`.
- [#111](https://github.com/linuts/galexy.os/pull/111) — Milestone 93 —
  `bin/test-python` prints `hello from python on galexy` and exits 0.
  `import socket` exits non-zero and the kernel stays up. The
  interpreter switches onto a 17 MiB heap stack after the 4-page
  leader wrote its guard page. Guest RAM stays 2 GiB. Hash seeding
  mixes `Clock` because this guest has no `RDRAND`. CI skips the
  boot when the ELF is absent.
- [#110](https://github.com/linuts/galexy.os/pull/110) — Milestone 92 —
  `scripts/python-allow.txt` is the frozen set, starting with
  `builtins`, `sys`, and `io`. Anything else is `ImportError`.
  `time.monotonic` is `Clock`. `time.time` is `Date` and raises
  when the date is unset. `os` is not on the list.
- [#109](https://github.com/linuts/galexy.os/pull/109) — Milestone 91 —
  Pin RustPython `85d5956` (MIT) and link one static ELF with the
  galexy sysroot. Cranelift, no C library, no `std::net`. The target
  JSON is unchanged. The ELF passes the sysroot loader check. It
  does not boot yet.
- [#108](https://github.com/linuts/galexy.os/pull/108) — Phase 14
  plan — RustPython is Milestones 91–96 and is required before the
  `v1.0` tag. The command is `python` on `galexy-os-python`. The
  stdlib is an allow-list. `time.time` is `Date`. There is no new
  syscall, no `pip`, and no socket module.
- [#107](https://github.com/linuts/galexy.os/pull/107) — Session lock —
  `lock`, and 5 min at the prompt, freeze the seat. The password
  opens the same session. `logout` still drops it. File, spawn, and
  power return `Locked` until then. Init and the other services
  keep running.
- [#106](https://github.com/linuts/galexy.os/pull/106) — Milestone 90 —
  Civil UTC. `Date` (syscall 34) is seconds since 1970-01-01 00:00:00,
  or unset. `Clock`, `Sleep`, and `svc every` stay monotonic. `svc date`
  reads or sets. `svc at HH:MM <name>` fires once per UTC day. No
  timezone, no leap second. The CMOS clock keeps the date. The armed
  minute does not. `Lane` is reserved at syscall 35.
- [#105](https://github.com/linuts/galexy.os/pull/105) — Milestone 89 —
  Notices and beats. `svc raise` / `svc drop` are the
  edges of a named bit (`ring` starts `bell` once per rise). `svc every
  <ms> <name>` arms a monotonic interval on a row that has one
  (`chime`). No event bus, no payload, no wall clock, no calendar. A
  beat that is still running is skipped. The armed interval is
  forgotten on reboot. Non-admin mutations stay `access denied`.
- [#104](https://github.com/linuts/galexy.os/pull/104) — Phase 10 and
  Phase 13 plans — networking is Milestones 78–85 and is required
  before the `v1.0` tag. Milestone 80 acquires an address (DHCP or a
  fixed locator in `/net`) and sends one datagram before TCP. The
  application object is a lane: one TLS 1.3 session, granted by name.
  USB is Milestones 86–88, after the network and before the tag: see
  devices, and one driver table. Linux drivers are an index in
  `docs/DEVICES.md`, not source we import. No socket API.
- [#103](https://github.com/linuts/galexy.os/pull/103) — Scorecard —
  Phases 11 and 12 are marked done. Milestones 68–77 were already
  merged. The roadmap counts 124 runner tests and the login command
  `rustc hello.rs -o /hello`. The `v1.0` tag and Phase 10 stay open.
- [#102](https://github.com/linuts/galexy.os/pull/102) — Follow-up to
  Milestones 70–77 — the shell grants the loader only to a ramdisk
  program with arguments. A galfs path with arguments inherits the
  session and the query grant and cannot spawn. Idle logout pauses
  while a shell Cap-waits on a foreground child, until the child exits
  or 15 min pass with no keys. Login compile stays
  `rustc hello.rs -o /hello` then `/hello`. The live disk is GALF v12.
  The release boot suite is 124 passes under TCG.
- [#101](https://github.com/linuts/galexy.os/pull/101) — Milestone 77 —
  `spawn` of a path loads an ELF from galfs under the caller's tokens.
  A bare label stays a ramdisk program. The shell rewrites `./hello`
  at `/` to `/hello`. A spaced command gets the query and loader
  grants, so `rustc` can list the sysroot and spawn `gxld`.
  `rustc hello.rs -o /hello` then `/hello` prints
  `hello from rustc on galexy`. The release boot suite is 124 passes
  under TCG.
- [#100](https://github.com/linuts/galexy.os/pull/100) — Milestone 76 —
  a shell line whose first word is a ramdisk program is split on
  spaces into a NUL-separated argv, spawned with `SPAWN_INHERIT`,
  and waited on. `LINE_MAX` stays 80. A bare name still returns
  once the load finishes. `rustc --print cfg` on `galexy-os-rustc`
  prints `target_os="galexy"` and the prompt returns. The release
  boot suite is 123 passes under TCG.
- [#99](https://github.com/linuts/galexy.os/pull/99) — Milestone 75 —
  the login kernel imports `srlib/*` and the target JSON into the
  RAM store before init when the ramdisk contains `srlib/`. Serial
  line `rustc-sysroot: 33 entries`, then the prompt. Other images
  skip the import. `DISK_VERSION` stays 12. The 128 MiB pool stays.
- [#98](https://github.com/linuts/galexy.os/pull/98) — Milestone 74 —
  `galexy-os-rustc` is the login image with `rustc`, `gxld`, the
  target JSON, and `srlib/*`, built only when the compiler ELF exists.
  `cargo run --rustc` boots it. The shared ramdisk is unchanged.
  Typing `rustc` prints the compiler's usage line.
- [#96](https://github.com/linuts/galexy.os/pull/96) — Milestone 73 —
  `gxc` is removed. On-OS `rustc` links with `gxld` and the program
  runs. Default linker is `gxld` (`linker-flavor` gnu) without
  changing the target JSON. The link line is an `@` response file.
  `std` closes file caps at exit so the linker pipe reaches EOF.
  `rustc_hello_runs` (TCG): host `hello-lld` and `hello-gxld`, then
  `rustc hello.rs -o hello`, then a program that uses `std::fs` and
  `std::thread`. The release boot suite is 121 passes under TCG.
  `wild` was not ported. `panic=unwind` stays a follow-on.
- [#95](https://github.com/linuts/galexy.os/pull/95) — Milestone 72 —
  on-OS Cranelift `rustc`. Stage 1 is one static ELF
  (`scripts/build-galexy-rustc.sh`, `scripts/galexy-rustc.patch`) for
  nightly-2026-10-08. `channel = "nightly"` matches stage 0's `core`
  metadata. `--print cfg` reports `target_os="galexy"` and
  `panic="abort"`. A type error prints `mismatched types` and exits 1
  (`FatalError` calls `process::exit` because this compiler is
  `panic=abort`). `--emit=obj` of a `no_std` hello matches the host
  Cranelift object. The test image carries `libcore` and
  `compiler_builtins` (rlib and rmeta). Compiler threads may ask for
  17 MiB. The RAM store is 80 MiB. SSE is enabled on every CPU.
  `rustc_obj_matches_host` runs under TCG when KVM cannot create a
  vCPU. Linking the object landed in Milestone 73.
- [#94](https://github.com/linuts/galexy.os/pull/94) — Milestone 71 —
  capacity for a compiler process. QEMU `-m 2G` and a
  frame bitmap covering 4 GiB. `Map` budget is 1 GiB per task. A
  spawned thread may ask for an 8 MiB stack (the default stays 16
  pages; the leader stays 4). `MAX_OPEN_FILES` is 64, allocated before
  the IRQ gate; `PROC_CAP_BASE` is `0x80`. `SPAWN_ARG_MAX` is 4 KiB.
  Writes past the v12 32 KiB file promote into a RAM store (4 KiB
  blocks, double indirection, 64 MiB). Host `galexy-galf` v13 seals
  an extent map and a disk-sized pool; `check_image` accepts v12 and
  v13. The kernel still loads and syncs v12 only. Sysroot `.rlib`s
  pack into the ramdisk under `rust/`. `gxldos` links from Caps
  installed at spawn. `test-big` (KVM) and `test-gxld`.
- [#93](https://github.com/linuts/galexy.os/pull/93) — Milestone 70 —
  `std` for `x86_64-unknown-galexy`. `std-pal/` is the
  platform layer; `scripts/galexy-std-sysroot.py` installs it into the
  pinned nightly's `library/`. Kernel: `ThreadSpawn` / `ThreadExit`
  (one address space, join via process-Cap `Wait`), `Futex`, positional
  galfs `Write`. `gxld` links `.tdata`/`.tbss` with `PT_TLS` and
  `TPOFF32` / `TPOFF64` / `GOTTPOFF`. `cargo xtask sysroot` builds
  `library/sysroot` and `rustup toolchain link galexy`. `test-thread`,
  `test-futex`, and `test-std` (75 checks, unpatched `toml`) boot.
  `ThreadSpawn`, `ThreadExit`, `Futex`, and `SysError::TimedOut` are
  stable.
- [#92](https://github.com/linuts/galexy.os/pull/92) — Milestone 68 —
  `targets/x86_64-unknown-galexy.json` replaces
  `x86_64-unknown-none` for userspace. `hello`, `init`, `shell` and
  `util` build with `-Zbuild-std=core,alloc`. `stdmin` builds
  `std` + `panic_abort` on the unsupported PAL (a build-time overlay
  for the four `cfg_select` gaps on nightly-2026-10-08, not a
  rust-lang/rust fork) and writes a `HashMap<String, Vec<u32>>` through
  the console Cap. `shell_stdmin_typing_e2e` types it.
- [#91](https://github.com/linuts/galexy.os/pull/91) — KVM is selected
  only when `KVM_CREATE_VCPU` succeeds. Opening `/dev/kvm` is not
  enough: a snapshot restore can leave `CR4.VMXE` set after VMXON
  state is gone, and the next `VMCLEAR` BUGs the host in
  `kvm_spurious_fault` while QEMU stays up with an empty serial log.
  The probe runs in a child (the fault kills that process).
  `GALEXY_ACCEL=tcg` skips it. `GALEXY_ACCEL=kvm` on a broken host
  fails immediately. The v1.0 KVM suite and `PERF.md` KVM cells still
  wait on a host where the probe exits 0.
- [#89](https://github.com/linuts/galexy.os/pull/89) — scheduler and shell
  split, nano help, console escape cut. The
  preemptive scheduler moves out of `sched/mod.rs` into `thread`
  (table, reap, pin), `spawn` (queued spawn, shells, wait/kill,
  sessions), `task` (file, pipe, and channel syscalls), and `iowait`
  (timer, parked I/O, console budget). The shell moves out of
  `main.rs` into `state`, `edit`, `builtins`, and `jobs`. `nano`
  Ctrl-G opens a help page of keys that are not already on the
  shortcut bar; the next key closes it and is not inserted. A console
  write commits only a prefix that ends outside ESC/CSI, so the
  512-byte budget cannot tear a cursor sequence on the shared COM1
  line and leave the host terminal looking frozen. The shell yields
  when a keyboard read returns nothing. Suite: 114 boots.
- [#90](https://github.com/linuts/galexy.os/pull/90) — Boot suite runs in parallel. Each QEMU has its own serial log, galfs
  image, and QMP socket (pid plus a counter, so two `cargo test`
  processes do not share `/tmp` files). libtest's default thread count
  replaces `--test-threads=1` in CI, the README, and
  `scripts/review-smoke.sh`. Interactive BIOS and UEFI liveness boots
  return when their serial markers are present instead of sitting out
  the rest of the 45s cap. Same 114 boots. On a 4-CPU TCG host the
  release suite went from 1902s one-at-a-time to 476s.
- [#88](https://github.com/linuts/galexy.os/pull/88) — stability and
  security review — fixes
  [#86](https://github.com/linuts/galexy.os/issues/86) (`passwd` hung a
  sealed-disk boot): every kernel spin lock is `sync::Mutex`, whose
  relax step services TLB-shootdown acks so an IF=0 lock waiter cannot
  stall a heap growth on the other CPU; the shootdown initiator
  services other CPUs while it waits; the heap's second grower polls
  instead of re-enabling IF; galfs `sync_to_disk`, `wipe_volume_key`,
  and `seal_and_lock` run IF=0 from the BSP main loop; PBKDF2 runs
  before the `TABLE` lock; `thread_stats`, pipe wake, and orphan
  transfer no longer allocate under `THREADS`. `svc
  start|stop|restart` are admin-only through init (`svc status` stays
  open). The panic handler force-unlocks serial and `dmesg` before it
  prints. virtio-blk DMA follows the buffer's physical pages (one
  descriptor per contiguous run) instead of `translate(buf) + len`,
  which had let a sector straddling a 2 MiB boundary DMA into the
  page table the bootloader placed between two `.bss` frames; galfs
  `DISK_BUF` is page-aligned; requests batch 32 sectors. New
  `test-lockgrow` and `test-dmasplit` kernels and
  `passwd_on_sealed_disk_typing_e2e` (production image, sealed disk,
  passphrase → login → `passwd` → `sync` → reboot → login).
  `THREAT.md` gains a review log. Suite: 114 boots. The `v1.0` tag is
  still a separate gate
- [#87](https://github.com/linuts/galexy.os/pull/87) — M67 — init owns
  shutdown and the service table. `shutdown` / `reboot` ask init over
  one channel; init Cap-kills the other seats, calls `sync`, then
  `Power`. Logged-in seats do not hold Power while init is alive.
  Services are `restart | once | ignore` with backoff (0, then 250,
  500, 1000, cap 2000 ms). `svc status|start|stop|restart` never hands
  out a service Cap. Audit lines carry `id=<debug id>`. `Map`, `Clock`,
  `Channel`, `Send`, `Recv`, `wait`, and `kill` are stable. `spawn`
  stays experimental. No new syscall. `MAX_PROC_CAPS` stays 16. The
  `v1.0` tag is still a separate gate
- [#85](https://github.com/linuts/galexy.os/pull/85) — M66 — per-task
  `Map` heap (32 pages) with a `galexy-rt` bump allocator; `Clock`;
  capability channels (`Channel` / `Send` / `Recv`); NUL-separated argv
  in the 256-byte spawn blob; shell pipelines, `jobs` / `fg`, tab
  completion, `history`, and Shift+PgUp scrollback; `head`, `tail`,
  `wc`, `grep`, `uptime`, and `ls -l`. Syscall spawn keeps the child
  parked until the parent is linked, so `SPAWN_WAIT` cannot miss a
  fast exit on the other CPU. The thread table grows without holding
  its lock across a TLB shootdown. `Map`, `Clock`, `Channel`, `Send`, and
  `Recv` stay experimental until Milestone 67. `Sleep` is unchanged
- [#84](https://github.com/linuts/galexy.os/pull/84) — M65 — `-M q35`
  by default; PCIe ECAM when ACPI publishes `MCFG`; virtio-blk 1.x with
  MSI-X (legacy I/O BAR logs `legacy IO BAR`); virtio-input keyboard
  with a PS/2 fallback; HPET calibration cross-checked against CPUID
  0x15/0x16; TSC-deadline and x2APIC when CPUID reports them; 8259
  remap skipped when the FADT says the pair is absent. The PC speaker
  stays the only audio path
- [#83](https://github.com/linuts/galexy.os/pull/83) — M64 — release
  images (`opt-level = 3`, fat LTO, debug assertions on); KVM when
  `/dev/kvm` is writable; `bin/test-bench` and `docs/PERF.md`; virtio-blk
  completes on INTx (`IO_BLOCK`) instead of a 10 M-spin; `SPAWN_WITH_CAPS`
  (r10 bit 4; bit 3 is the keyboard grant) moves pipe ends before the
  child runs; `show_tty` repaints changed rows. PCID and a new heap
  allocator stay waived
- `nano` — ring-3 screen editor (`nano <path>`): arrows, Ctrl-O save,
  Ctrl-X exit. The shell passes `SPAWN_GRANT_KEYBOARD` (spawn `r10` bit 3)
  and Cap-waits so the editor can read the seat's keys
- [#81](https://github.com/linuts/galexy.os/pull/81) — M63 — SMEP, SMAP,
  and UMIP when the CPU reports them; user copies go through
  `arch::user_copy`; kernel KASLR stays inside P4 indexes 1..=24 (BIOS
  stage 4 switches to a 64 KiB stack before the ASLR RNG); ELF load
  failures return `BadValue`; GALF v12 stores each actor's KDF
  iteration count (100_000 on a release build under KVM, else 10_000;
  old images are refused); a 2 s rotation watchdog dumps once, and a
  wake or a new thread pokes an idle CPU with IPI `0xF7`
- [#79](https://github.com/linuts/galexy.os/pull/79) — `cargo run` is
  headless by default (`-nographic`); COM1 receive (IRQ4) feeds the
  keyboard queue so the terminal is the console. `--display` still opens
  the framebuffer window
- [#78](https://github.com/linuts/galexy.os/pull/78) — M51/M52 — soak and
  fairness evidence: `bin/test-soak` (ten pipe/file/spawn rounds with
  frame, pipe, thread, and galfs-block leak checks), `bin/test-fairness`
  (two-CPU steal fairness), `bin/test-pathological` (console budget
  under a flood of writes), password-paste and no-`crash`-seam shell
  e2e; `pipe::in_use()`; Milestone 52 checklist closed except the
  owner-deferred `review-rc1` tag; intermittent SMP hang tracked for
  Milestone 63
- [#77](https://github.com/linuts/galexy.os/pull/77) — M51 — reviewer
  docs pack: `docs/THREAT.md`, `docs/ABI.md`, `docs/PERF.md`,
  `LICENSE` (MIT), `SECURITY.md`, this changelog, a PR template,
  `scripts/review-smoke.sh`; DESIGN test-seam and coverage tables; AUTH
  and GALFS status refresh; README "For reviewers"
- [#76](https://github.com/linuts/galexy.os/pull/76) — M51 — hardening
  evidence: `loader::validate_elf` + `bin/test-badelf` (hostile ELF
  oracle), `bin/test-negative` (pre-login spawn denied, bare spawn cannot
  touch galfs), `galexy_core::parse_path` with an exhaustive host sweep,
  `galexy_galf::cards` property tests (grant∩ancestor closure, revoke
  exact-object, dual-slot generation monotonicity), ramdisk SHA-256 at
  build and re-measured at boot
- [#75](https://github.com/linuts/galexy.os/pull/75) — M51 — GitHub
  Actions `ci.yml`: `host` job (fmt, host suites, three clippy
  invocations) and `qemu` job (image build, `audit_strings`, full boot
  suite under TCG, serial logs on failure); README "CI" section maps
  each matrix axis to named boot tests
- [#73](https://github.com/linuts/galexy.os/pull/73) — M51 — toolchain
  hygiene: clippy green with `-D warnings` on kernel, host, userspace,
  and runner; one formatting-only rustfmt baseline; nightly pinned to a
  date in `rust-toolchain.toml`
- [#72](https://github.com/linuts/galexy.os/pull/72) — M69 — LINKER.md
  wording: `gxld::validate`, hand-emitted output, stale `gxc::elf`
  references dropped
- [#71](https://github.com/linuts/galexy.os/pull/71) — M69 — `gxld`:
  `no_std` static ELF64 linker library + GNU-ld-compatible CLI;
  `rustc -Clinker=gxld` links every userspace program; the
  `galexy-os-gxld` image passes the same e2e as the `rust-lld` one;
  `gxc` emits a relocatable object and links through `gxld`
- [#70](https://github.com/linuts/galexy.os/pull/70) — docs — `gxc`
  frozen as a fixture; `gxld` planned as Milestone 69; Phase 11
  renumbered
- [#69](https://github.com/linuts/galexy.os/pull/69) — docs — project
  review ("Where we stand" table), Phase 9 Milestones 63–67, Phase 11
  rustc-on-Galexy plan
- [#68](https://github.com/linuts/galexy.os/pull/68) — M50 — shell for
  real demos: `echo hi | cat` pipeline via `pipe` + `give`, one `*`
  glob per word, line editing (arrows, Ctrl-A/E/U), cwd kept across
  login / `su` / failed `cd`
- [#67](https://github.com/linuts/galexy.os/pull/67) — M49 — console,
  audit, and operator UX: blinking cursor, keyboard overflow drop
  counter, auth/grant audit lines without secrets, `dmesg` capability,
  `verbose-sched` steal trace
- [#66](https://github.com/linuts/galexy.os/pull/66) — M48 — memory,
  safety, and concurrency: W^X user maps, stack and secret wipe, fixed
  user maps (demand paging waived), heap policy, FSGSBASE required,
  lock-order table
- [#65](https://github.com/linuts/galexy.os/pull/65) — M45 — galfs crash
  injection (`test-crash`, consistent slot after a torn commit) and ATA
  I/O error propagation (`Unsupported`, never a panic)
- [#64](https://github.com/linuts/galexy.os/pull/64) — M44 — sealed GALF
  finished: interactive volume unlock (`USER_UNLOCK`), key wipe on last
  logout and on power off; wrong passphrase stays RAM-only
- [#63](https://github.com/linuts/galexy.os/pull/63) — M43 — auth
  hardening: PBKDF2-HMAC-SHA256 + CSPRNG salts, no-echo prompts, idle
  logout, kernel-enforced must-change for the default admin password,
  session generation, narrow admin bypass, spawn rights mask
- [#62](https://github.com/linuts/galexy.os/pull/62) — M43 — login
  lockout: five misses lock the actor and the TTY for a cool-down;
  `SysError::Locked` does not check the password
