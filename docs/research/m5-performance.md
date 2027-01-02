# The tunnel data path on an Apple M5: costs, baseline and optimisations

Summary:
1. On this Mac, one CPU thread carries about 1.8 Gbit/s up and 1.5 Gbit/s down in Stealth mode with padding (lab, loopback, no utun, no `pf`). A 500 Mbit/s transfer needs about half of one P core up and a third down. The CPU is not the limit for a home link. The gain of more work is battery life.
2. The kernel UDP send is about 70 % of the client CPU of an upload. The two ciphers together are about 15 %. Our own Rust code is about 10 %.
3. The best optimisation is `connect()` on the QUIC socket. It needs only public calls. Measured in the lab: 40 % less CPU for each GB up, 9 % less down. The private batch calls add only about 2.5 % more. Do not use them.
4. A connected socket has three traps: socket errors can stop the QUIC endpoint (PF-26), an address change stops the socket (PF-27), and a full interface queue gives `ENOBUFS` (PF-25). The code must handle all three.
5. `-C target-cpu=apple-m5` gives no gain and makes a binary that is not safe on other Macs. A LaunchDaemon without `ProcessType` runs with a utility clamp (priority 20, not 31): set `ProcessType` to `Interactive`. Hardware memory tagging costs about 0 to 4 % CPU: turn it on (PF-29).
6. During an upload, all packets wait in one line behind the queues of the kernel: up to 87 ms at 10 Mbit/s. A limit of the utun socket that follows the rate, and core patch P63, make the ping during an upload shorter on uplinks below about 100 Mbit/s. In the lab model it is 81 ms in place of 160 ms at 10 Mbit/s, and 133 ms in place of 465 ms at 3 Mbit/s, with the same rate. From 300 Mbit/s nothing changes (PF-34, PF-35).
7. The limit of the window by delay goes off after each short dip of the rate of the link, and Wi-Fi has such dips all the time. No link of the lab had one, so no run showed it. A new lab case shows it, and core patch P64 corrects it: 30 ms in place of 41 to 185 ms of ping during an upload with dips. But it costs 24 % of the rate on a link with much jitter, so it is behind a cargo feature and off (PF-36). On a real interface the connected socket needs 21 to 43 % less CPU at daily rates with the same ping, but the test did not reach the fault that turned it off (PF-37).

8. Most of the gain that PF-4 gave to `connect()` on a real interface comes from the local address of the socket alone. With the address of the interface and no peer (core patch P74, in build 12), the client thread needs 17 to 45 % fewer instructions for each byte on Wi-Fi, with none of the three traps of point 4 (PF-40). The CPU time is not a measure at a fixed rate on this Mac: the instructions are.

Date: 2026-12-23. Machine: Apple M5 (4 P + 6 E cores), 16 GB, macOS 27.3.1, on AC power.
All numbers are ESTIMATES for this one Mac. Other agents and an Android emulator ran at the same time (load average 2 to 5), so the numbers are noisy.
A second review checked each finding again ("Verified" lines). It built the lab a second time and ran it 55 more times with the same method.

Source keys:
- `O:` = `~/Documents/Github/android/Ombra/rust/obscura-core/src/` (Ombra core)
- `U:` = `/private/tmp/ombra-mac-scratch/obscuravpn-client/` (upstream v1.189)
- `R:` = `~/.cargo/registry/src/index.crates.io-*/`
- `XNU:` = `github.com/apple-oss-distributions/xnu`, branch `main`, read on 2026-12-23. Its newest tag is xnu-12377.121.6 (macOS 26). This Mac runs xnu-13432.61.2. So each `XNU:` claim is about the kernel of one major version before.

Method, short:
- Lab: `lab::bench::bench_padding` of the Ombra core, `LAB_SECS=6`, builds in turn, `--locked --offline`, target dir in `/private/tmp`. The Ombra repo was not changed.
- The lab has no utun. On the Mac it uses queues in place of the TUN (`O:lab/bench.rs:264-318`). The cost of utun reads and writes is NOT in the numbers.
- Client, test relay and apps talk on the loopback interface. The client has one worker thread, and its CPU time is counted alone.
- "clear" = 5 or more runs for each side and ranges that do not overlap (the rule of `scripts/lab.zsh`).
- Two small programs measured the ciphers and the UDP system calls. They, the raw lab output and the patch of PF-4 are in `/private/tmp/ombra-mac-scratch/target-lab/` (temporary).
- All 94 lab cases ended with a tunnel that worked.
- The programs, patches and raw output of the second review are in `/private/tmp/ombra-mac-scratch/verify-m5-performance/` (temporary).
- The official Obscura VPN was connected during the runs of the second review. Lab traffic stayed on the loopback interface.

---

## 1. Baseline

### PF-1: One P core carries about 1.8 Gbit/s up and 1.5 Gbit/s down.
Evidence, default flags (`rustc` 1.100.1, release profile of the core), median [range]:

| Case | Runs | Rate, Mbit/s | Client CPU | Client CPU-s for each GB |
|---|---|---|---|---|
| Upload max | 6 | 1809 [1781..1814] | 100 % | 4.41 [4.39..4.47] |
| Download max | 6 | 1517 [1490..1525] | 79 % | 4.18 [4.15..4.21] |
| Upload 10 Mbit/s | 2 | 10 | 6.4 % | 50.9 |
| Download 25 Mbit/s | 2 | 25 | 8.7 % | 27.8 |
| Download 100 Mbit/s | 2 | 100 | 13.1 % | 10.5 |

- Download max is limited by the test relay, not by the client (79 % busy). The ping under download max is 10 to 28 ms. This is the queue of the test relay and the apps, not a property of the client.
- At a low rate each packet causes a wakeup, so the cost for each GB is much higher.
- The core builds on this Mac without a change: 117 s, one deprecation warning.

- Corrected: 500 Mbit/s was not measured at first. The first text used the cost at full load (0.3 of a core). At a fixed rate the cost for each GB is higher. Measured, 5 runs: upload 500 Mbit/s 48 % of a core (7.7 CPU-s/GB), download 500 Mbit/s 35 % (5.7 CPU-s/GB).

Implication for Ombra Mac: a 500 Mbit/s transfer needs 0.35 to 0.5 of one P core, without utun and `pf`. Speed on a normal link depends on the relay and the link, not on the CPU. Optimise for energy, and measure at a fixed rate, not only at "max".

Verified: the raw output agrees with the table. A new build gave 1836 and 1496 Mbit/s, 4.34 and 4.22 CPU-s/GB (5 runs). macOS calls the P cores of the M5 "Super" (`hw.perflevel0.name`).

VERIFY: measure the same with a real utun (section 4). This needs root and was not done.

### PF-2: The time goes to the kernel, not to our code.
Evidence: `sample` of the client thread for 4 s at full load, self time. `sample` counts wall time, not CPU time. The upload thread was 100 % busy, so its column is also CPU time. The download thread was 79 % busy, so about 21 points of its `kevent` row are sleep:

| Work | Upload | Download |
|---|---|---|
| UDP send system calls | 70.7 % | 8.8 % |
| UDP receive system calls | 4.8 % | 31.0 % |
| `kevent` and wakeups | 0.3 % | 30.6 % (about 21 of it is sleep) |
| ChaCha20-Poly1305 (WireGuard) | 11.9 % | 11.5 % |
| AES-GCM (QUIC) | 2.6 % | 2.7 % |
| quinn and quinn-proto | 5.8 % | 4.8 % |
| `malloc` and `free` | 0.9 % | 1.1 % |
| `memmove`, `memset` | 1.1 % | 1.0 % |
| Other user code | 1.9 % | 8.5 % |

Corrected, download as a part of the CPU time (each row divided by 0.79, sleep removed): receive calls 39 %, WireGuard cipher 15 %, `kevent` and wakeups about 12 %, send calls 11 %, quinn 6 %, AES-GCM 3 %, other user code 11 %.

Implication for Ombra Mac: the maximum gain of a better compiler setting, an allocator or PGO is small. The maximum gain of cheaper system calls is large. This is different from the phone, where the ciphers are a larger part (`lab-2026-12.md`, section 2).
VERIFY (owner): the kernel part on Wi-Fi is different from loopback. Run `sudo powermetrics` and `sample` on the daemon with a real relay.
Verified: self time was calculated again from the raw `sample` files. The upload column agrees. The download column was correct as wall time only.

### PF-31: The lab does not show four costs of the real path.
Evidence:
- No utun (section 4) and no `pf` (PF-28).
- Loopback skips most of the network policy engine (NECP): `necp_socket_bypass` returns early for loopback (`XNU:bsd/net/necp.c:12996-13005`, `net.necp.pass_loopback` is 1). On a real interface, a socket that is not connected fills and hashes the policy data for each packet. A connected socket uses its last result again (`necp.c:12948-12994`). This Mac has 894 socket policies (`net.necp.socket_policy_count`), with the official VPN connected.
- The client and the test relay are in one process and share one build. A change in `quinn-udp` changes both. The row "`fast-apple-datapath`" of PF-4 therefore mixes two effects.
- Loopback has no radio, no driver queue and no flow control (PF-25).

Implication for Ombra Mac: use the lab to compare two builds of the client only. The gain of `connect()` can be larger on a real interface than in the lab [read in the code, not measured].
VERIFY (owner): repeat the A/B of PF-4 on Wi-Fi and Ethernet with a real relay.

---

## 2. UDP

### PF-3: The core sends on a socket without a connection. That is the most expensive way on macOS.
Evidence:
- `O:net.rs` `new_socket` binds to `0.0.0.0`. quinn gives the relay address with each send (`R:quinn-udp-0.5.16/src/unix.rs`, `prepare_msg`).
- For such a socket the kernel looks up the source address again for each packet and formats four address strings (`XNU:bsd/netinet/udp_usrreq.c:1803-1832`). A connected socket skips this block.
- Corrected: this block explains only about 700 ns (row 1 minus row 3). The other 1340 ns are the cost of "not connected" itself. For each packet the kernel then also looks up a flow entry (`soflow_get_flow` in `sosend`) and asks the policy engine again (`so_update_necp_policy`, `necp.c:12948`) [read in the code; the split was not profiled].
- Loopback test, 1350 bytes, CPU of the calling thread, median of 60 runs of 2000 packets:

| Way to send | Time for each packet |
|---|---|
| `sendmsg`, bound to 0.0.0.0, not connected (the core today) | about 3700 ns |
| `sendmsg_x` with 10 packets, same socket | about 3390 ns |
| `sendmsg`, bound to one address, not connected | about 3010 ns |
| `sendmsg`, connected | about 1670 ns |
| `sendmsg_x` with 10 packets, connected | about 1270 ns |
| An empty system call (`getppid`) | about 90 ns |

Implication for Ombra Mac: connect the QUIC socket to the relay. A bind to the source address alone gives only one third of the gain. The trap itself is cheap, so batching alone gives little.
Verified: the same program ran again. 3832, 3602, 3150, 1762, 1352 and 90 ns: within 7 % of the table. A plain `write` on the connected socket is 1623 ns.

### PF-4: `connect()` with public calls cuts the client CPU by 40 % up and 9 % down. Measured, "clear".
Corrected: the first text gave the gain to `connect()` plus the private batch calls together. A test of each part shows that `connect()` alone gives almost all of it.

Evidence 1: a scratch copy of the core with a small change in `quinn-udp`: `connect()` at the first send of the client socket, and no address in the later sends. An environment variable turns it on, so both sides of a pair are the same binary. 5 runs for each row, in turn:

| Build | Upload, Mbit/s | Upload, CPU-s/GB | Download, Mbit/s | Download, CPU-s/GB |
|---|---|---|---|---|
| Default | 1836 | 4.34 | 1496 | 4.22 |
| **Connected, public `sendmsg` and `recvmsg`** | **3055** | **2.60 (-40.3 %)** | 1509 | **3.86 (-8.7 %)** |
| `fast-apple-datapath` only | 2032 | 3.93 (-9.5 %) | 1672 | 4.25 (+0.6 %, noise) |
| Connected + `fast-apple-datapath` | 2510 | 2.76 (-36.4 %) | 1650 | 3.43 (-18.8 %) |

- The first author measured rows 1, 3 and 4 before (4.38, 3.94, 2.76 up; 4.18, 4.24, 3.41 down). Both series agree.
- With `fast-apple-datapath`, the test relay also uses the batch calls. So rows 3 and 4 are not a pure client result.

Evidence 2: the same binary, connected, with the batch calls only on one side. 5 runs for each row, in turn:

| Batch calls on | Upload, CPU-s/GB | Download, CPU-s/GB |
|---|---|---|
| None (one packet for each call) | 2.48 | 3.64 |
| The client only | 2.42 (-2.6 %) | 3.55 (-2.5 %) |
| The relay only | 2.80 (+12.7 %) | 3.51 (-3.7 %) |

- So the private calls give our client about 2.5 %. The larger download gain of row 4 in the first table was partly an effect of the relay.

Evidence 3, fixed rates, 5 runs for each side, default against connected (public calls), CPU-s for each GB:

| Case | Default | Connected | Change |
|---|---|---|---|
| Upload 10 Mbit/s | 61.0 | 44.0 | -28 % |
| Upload 500 Mbit/s | 7.7 | 5.4 | -30 % |
| Download 25 Mbit/s | 32.5 | 28.6 | -12 % |
| Download 100 Mbit/s | 13.6 | 13.6 | noise |
| Download 500 Mbit/s | 5.7 | 5.1 | -10 % |

Implication for Ombra Mac: this is optimisation number 1, with public calls only. It also improves security: the kernel drops datagrams from all other addresses before they reach the process.

How to build it:
- quinn accepts an own socket type: `Endpoint::new_with_abstract_socket` and `rebind_abstract` (`R:quinn-0.11.12/src/endpoint.rs:133,253`). No fork of quinn-udp is necessary. Estimate: 80 to 120 lines.
- Use `quinn_udp::UdpSocketState::recv` for the receive side, because it reads the ECN bits. Write only the send side: one public `sendmsg` without an address and with the ECN control message.
- `max_transmit_segments()` can return 10. Then quinn makes 10 packets in one step, and our code sends them in a loop of `sendmsg`. In evidence 2, row "None" does this and costs 4 to 6 % less than row 2 of evidence 1 [different binaries, so an estimate].
- The relay race uses one endpoint and one socket for all relays (`O:relay_selection.rs:327`). So connect the socket after the race has a winner. The local port stays the same (tested).
- After `connect()`, a send with an address fails with `EISCONN` (`XNU:bsd/netinet/udp_usrreq.c:1786`; tested). The socket type must remove the address, and must drop packets for the losers of the race.
- A connected socket reports errors that the socket of today does not report. See PF-25, PF-26 and PF-27. The old text pointed to `is_udp_path_error`. That function is only for Speed mode (WireGuard on UDP). It does not protect QUIC.
- A network change already makes a new socket (`O:quicwg.rs`, `rebind`). Connect the new socket before the rebind.

Verified: built and measured in the lab as above. All tunnels worked to the end.
VERIFY (owner): repeat on Wi-Fi with a real relay.

### PF-25: A connected UDP socket gets flow control from the interface. The code must handle `ENOBUFS`.
Evidence:
- "Enable flow advisory only when connected" (`XNU:bsd/netinet/udp_usrreq.c`, `udp_output`). When the queue of the interface is full, the kernel marks the socket as flow-controlled. It then drops each send and returns `ENOBUFS` (`udp_usrreq.c:1662-1670`).
- During this time the socket is not writable (`uipc_socket2.c`, `sowriteable`). The kernel wakes the socket when the queue has room again (`in_pcb.c`, `inp_reset_fc_state`).
- quinn-udp does not know `ENOBUFS`. `UdpSocketState::send` logs the error and returns `Ok` (`R:quinn-udp-0.5.16/src/unix.rs`). The packet is then lost, and QUIC sees path loss.
- A socket that is not connected gets no such signal.

Implication for Ombra Mac: in the send function of the own socket type, change `ENOBUFS` to `WouldBlock`. Then a full Wi-Fi queue slows the sender down and loses fewer packets [read in the code, not tested]. A packet can go out two times; QUIC accepts that. This can also decrease the delay under an upload. Without this change, `connect()` can make an upload on a slow link worse.
VERIFY (owner, Wi-Fi with a slow uplink): count `ENOBUFS`, the lost QUIC packets and the ping under a full upload, with and without this change. Loopback cannot show it.

### PF-26: Socket errors can stop the QUIC endpoint. An attacker can cause them with ICMP.
Evidence:
- Test on loopback: after an ICMP "port unreachable", a connected socket gives `ECONNREFUSED` one time. A socket that is not connected gives no error.
- quinn stops the endpoint driver at each receive error except `ConnectionReset` (`R:quinn-0.11.12/src/endpoint.rs:843-850`). A send error other than `WouldBlock` ends the connection (`connection.rs:1057-1062`).
- quinn's own tokio socket never returns a receive error: it tries again (`runtime/tokio.rs`, `poll_recv`). An own socket type loses this protection if it does not copy it.
- ICMP has no authentication. The kernel accepts it when the addresses and ports agree (`udp_usrreq.c`, `udp_ctlinput`). A person on the path can send it.

Implication for Ombra Mac: `poll_recv` must try again at all errors except `WouldBlock`. `try_send` must return only `WouldBlock`; it logs all other errors at a limited rate and returns `Ok`. The liveness probe stays the only judge of a dead tunnel. Write a unit test: close the peer port, then check that the endpoint lives.

### PF-27: A connected socket stops when the local address changes. The core does not see this change.
Evidence:
- When the source address is gone, a connected socket gets `EADDRNOTAVAIL` for each send. A socket that is bound to `0.0.0.0` and not connected takes a new address without an error (`XNU:bsd/netinet/udp_usrreq.c:1716-1752`).
- The core compares only the name, the index and the Android handle of the interface (`O:net.rs`, `same_network`; used in `O:handover.rs:34`). A new DHCP lease or another Wi-Fi network on `en0` is "the same network" on macOS. Windows also compares the address.

Implication for Ombra Mac: the network monitor must send a change of the IPv4 address of the physical interface to the core, and `same_network` must compare it. Without this, `connect()` makes a tunnel that lives through a Wi-Fi change today into a dead tunnel, until the liveness probe finds it [read in the code, not tested].
VERIFY (owner): change between two Wi-Fi networks during a download, and measure the time without data.

### PF-5: macOS has no UDP GSO or GRO. quinn-udp has a batch path for Apple, but this build does not use it.
Evidence:
- The Apple code is `sendmsg` and `recvmsg` with one packet for each call (`apple_slow`, `BATCH_SIZE` 1). The lab counter shows 1.00 datagrams for each send call.
- The feature `fast-apple-datapath` turns on `sendmsg_x` and `recvmsg_x` with up to 32 packets (`R:quinn-udp-0.5.16/build.rs`, `unix.rs`). It is off by default. It is not in `Cargo.toml` of Ombra or of upstream. quinn puts at most 10 packets in one send (`MAX_TRANSMIT_SEGMENTS`).
- To turn it on: add the feature to the direct `quinn-udp` dependency. One word. With it the lab shows 9.3 datagrams for each send call.
- quinn's own comment: "Support private Apple APIs to send multiple packets in a single syscall" (`quinn-udp/Cargo.toml` on GitHub). The symbols are in the SDK (`libsystem_kernel.tbd`, `sys/syscall.h:520-521`), but no public header declares them.
- The kernel limit is 256 packets for each call (`kern.ipc.maxsendmsgx`, `maxrecvmsgx` on this Mac).
- On a socket that is not connected, the kernel sends the batch in a loop, one packet at a time (`XNU:bsd/kern/uipc_syscalls.c:1896-1950`). Only a connected socket gets the list path.

Results of the feature alone, three series: upload -9.5 to -10.5 % CPU for each GB, "clear". Download +0.6 to +2.8 %. Corrected: the download loss was "clear" only in the first series. In the other two the ranges overlap. Idle with 100 pings each second: 1.15 to 1.81 % of a core (2 runs only).

Risk: when the kernel accepts only a part of a batch, it returns the count. quinn-udp ignores the count (`if n >= 0 { return Ok(()) }`) and loses the rest, up to 9 packets. An own socket type can send the rest again.

Implication for Ombra Mac: do not turn on the feature, and do not use the private calls in the own socket type. The measured client gain is about 2.5 % (PF-4, evidence 2). That is too small for a private interface in a root process.
Verified: `build.rs`, `unix.rs`, `MAX_TRANSMIT_SEGMENTS` = 10, the sysctl values and `syscall.h:520-521` agree. The lab was repeated.

### PF-6: The 8 MiB receive buffer works. macOS clamps larger values and gives no error.
Evidence:
- `kern.ipc.maxsockbuf` is 8388608. A test on an unused socket: 8 MiB gives 8388608, and 16 MiB also gives 8388608 without an error. The source agrees (`XNU:bsd/kern/uipc_socket2.c`, `sbreserve`).
- The defaults are 786896 bytes (receive) and 9216 bytes (send).
- Upstream sets no buffer size (`U:rustlib/src/net.rs:53`). The Ombra core asks for 8 MiB and 2 MiB (`O:net.rs`).
- Trap: a second request above the maximum on the same socket fails with `ENOBUFS` when the buffer is already at the maximum (tested; `sbreserve` returns 0). Exactly 8 MiB does not fail.

Implication for Ombra Mac: keep the values of the core. No sysctl change is necessary.
Verified: tested again with a small program.
VERIFY: compare "dropped due to full socket buffers" of `netstat -s -p udp` before and after a fast download. If the count stays the same with 4 MiB, use 4 MiB.

### PF-7: The DF bit and ECN work. Binding to an interface costs almost nothing.
Evidence:
- quinn-udp sets `IP_DONTFRAG` and `IP_RECVTOS` on Apple. Both calls succeed on this Mac.
- `sendmsg` with `IP_BOUND_IF`: about 3160 ns, against 3010 ns without it. The ranges overlap, so the cost is inside the noise (second run: 3248 against 3150 ns).
- Tested with the official VPN connected (the default route points to a utun): a socket with `IP_BOUND_IF` = `en0` that calls `connect()` gets its source address from `en0`. Without `IP_BOUND_IF` it gets the address of the utun. The local port does not change. The test sent no packet.

Implication for Ombra Mac: use `IP_BOUND_IF` for the relay socket. The core already does it (`bind_device_by_index_v4`).
Verified: the open question of the first text ("does `connect()` keep the interface?") is answered: yes. Set `IP_BOUND_IF` before `connect()`. A connected socket without it goes into our own tunnel, so a failure of this `setsockopt` must stop the connection (the core does: `?` in `new_socket`). When the core has no interface, it makes a socket without `IP_BOUND_IF`. On the Mac this must be an error, not a fallback.

---

## 3. Compiler and ciphers

### PF-8: `-C target-cpu=apple-m5` gives no gain.
Evidence:
- The baseline of `aarch64-apple-darwin` is already `apple-m1`. It has `aes`, `sha2`, `sha3`, `neon`, `lse` and `dotprod`.
- `rustc --print cfg` with `apple-m5` adds only `bf16`, `bti`, `i8mm` and `mte`.
- Lab, 6 runs for each build, in turn:

| | Default | `apple-m5` | Change |
|---|---|---|---|
| Upload, CPU-s/GB | 4.41 | 4.39 | -0.5 % |
| Download, CPU-s/GB | 4.18 | 4.21 | +0.8 % |
| Upload, Mbit/s | 1809 | 1818 | +0.5 % |
| Download, Mbit/s | 1517 | 1504 | -0.8 % |

All ranges overlap: this is noise.

- The cipher code is assembly that is made in advance. It does not change with the flag. ring selects by static features plus one `sysctl` (`R:ring-0.17.14/src/cpu/arm/darwin.rs`). aws-lc selects at run time by `sysctl` and the CPU name (`R:aws-lc-sys-0.46.0/aws-lc/crypto/fipsmodule/cpucap/cpu_aarch64_apple.c`).
- rustc 1.89.0, which the core pins, does not know `apple-m5`. The newest name there is `apple-m4`.

Implication for Ombra Mac: do not use the flag. The owner rule is "no optimisation without a measured gain".
Verified: `--print cfg`, the CPU lists of both compilers and the raw lab output agree. The lab was not repeated for this flag.

### PF-9: A build for `apple-m5` is not safe on other Macs.
Evidence: the disassembly of the M5 lab binary has about 3460 scalar instructions of the CSSC extension (`cnt`, `ctz`, `smax`, `umin` and others). The default binary has 0. This Mac reports `hw.optional.arm.FEAT_CSSC: 1`. A CPU without CSSC stops the process with an illegal instruction.

- Checked again with a small program: `apple-m5` makes `smax`, `cnt` and `ctz` on normal registers. `apple-m1` and `apple-m4` do not. So such a build stops on each Mac before the M5.

Implication for Ombra Mac: use one generic arm64 build for local use and for releases. Because of PF-8 there is no reason for two builds.
Verified: disassembly of a test program, `hw.optional.arm.FEAT_CSSC` = 1. The M5 lab binary of the first author was already deleted, so the number 3460 was not counted again.

### PF-10: The release profile is already right. PGO is not worth it.
Evidence:
- `Cargo.toml` of the core: `lto = true`, `codegen-units = 1`, `panic = "abort"`, and `opt-level` 3 by default. Upstream has the same.
- PGO: the rustup component `llvm-tools` is not installed. Command Line Tools has `llvm-profdata`, but it is Apple LLVM 21, and rustc 1.100.1 uses LLVM 23.1.5. The formats do not match (tested): `llvm-profdata` stops with "raw profile format version = 11; expected version = 10". PGO needs the `llvm-tools` component from rustup.
- PGO can improve only the Rust part. That is about 8 % of an upload and 17 % of the CPU time of a download (PF-2, corrected).

Implication for Ombra Mac: keep the profile. No PGO.
Verified: `Cargo.toml` read, PGO formats tested.
VERIFY (agent, lab): `opt-level = "s"` was not built. Compare size and CPU for each GB before a decision.

### PF-11: QUIC uses AES-256-GCM first. The cipher choice changes less than 2 %.
Evidence:
- The core uses the ring provider for QUIC (`O:quicwg.rs:1265`). The order is AES-256-GCM, AES-128-GCM, ChaCha20 (`R:rustls-0.23.46/src/crypto/ring/mod.rs`). WireGuard also uses ring (`neptun`, `noise/session.rs`).
- A rustls server takes the first suite of the client by default (`server/builder.rs:110`). The lab profile shows the AES-GCM code of ring.
- Time for one message of 1324 bytes on a P core, median of 15 runs:

| Cipher | ring seal | ring open | aws-lc seal | aws-lc open |
|---|---|---|---|---|
| AES-256-GCM | 214 ns | 212 ns | 193 ns | 184 ns |
| AES-128-GCM | 195 ns | 208 ns | 169 ns | 166 ns |
| ChaCha20-Poly1305 | 741 ns | 889 ns | 742 ns | 894 ns |

- aws-lc has an AES-GCM loop with 8 blocks and `EOR3` for Apple M chips (`cpucap/internal.h:242`, `modes/gcm.c:114-130`). ring 0.17.14 has no `EOR3` code. This explains the difference.
- One GB is about 781 000 packets. The best change (ring AES-256 to aws-lc AES-128) saves about 0.04 CPU-s of 2.8 to 4.4.

Implication for Ombra Mac: keep the suite order and the provider. A new order changes the ClientHello, so the client looks different from other Obscura clients. ChaCha20 for QUIC would be 4 times slower than AES. The WireGuard ChaCha20 is fixed by the protocol.
Verified: the suite order, the provider and the server default were read in the sources. The cipher times were not measured again.
VERIFY: the suite of the real relay is not known. Simplest test (owner): log the negotiated suite one time in a debug build. Wireshark also works, because the ServerHello of QUIC is readable with the keys of the Initial packets.

### PF-12: Padding costs almost no cipher time.
Evidence:
- A full packet has no padding: 1280 + 32 bytes of WireGuard fill the 1350-byte payload exactly (`perf-plan.md`, section 1.2).
- neptun adds no padding of its own (`noise/session.rs`, comment in `format_packet_data`). So there is no double padding.
- A small packet gets up to about 1.2 KB of QUIC padding. AES-GCM needs about 0.15 ns for each byte, so this is less than 200 ns.
- The real cost is one send call and one full packet on the uplink. The coalescer (`O:datagram_coalescer.rs`) and the ACK threshold of 10 (P52) reduce it already.

Implication for Ombra Mac: keep padding on by default. Keep the coalescer and the quinn-proto patches.
Verified: `perf-plan.md` line 95, `noise/session.rs:212` and patch P52 in `UPSTREAM.md` agree.

---

## 4. utun

### PF-13: By default the kernel gives the reader one utun packet at a time.
Evidence:
- `utun_max_pending_packets` starts at 1 (`XNU:bsd/net/if_utun.c:1833`). `utun_start` stops the output queue when that many packets wait, and a read starts it again (`utun_ctl_rcvd`).
- The option `UTUN_OPT_MAX_PENDING_PACKETS` (16) changes it. It is in the public header (`net/if_utun.h`): "the number of packets that can be waiting to be read from the control socket at a time".
- Corrected: 512 KiB / MTU + 1 is the size of the read batch of sing-tun, not this option. sing-tun sets the option only behind an experimental switch, and never above 64 (`tun_darwin.go`, `configure`). tun-rs 2.7.5 and the Mullvad crates do not set it.
- Trap (comment in sing-tun, same place): when the waiting bytes reach `SO_RCVBUF` of the control socket (512 KiB by default), the kernel drops packets. When they reach the packet limit, it only stops the queue. So the limit times the packet size must stay well below `SO_RCVBUF`. 64 packets of 1284 bytes are 82 KB: safe.
- The control socket has buffers of 512 KiB (`if_utun.c:1663`).

- With the value 1, each packet needs one read and one wakeup of the kernel output thread before the next packet comes. This costs time as well as CPU.

Implication for Ombra Mac: the batch reader of the core (up to 100 packets, one lock) would get batches of about 1 [read in the code, not measured]. Set this option after `connect()`, because the control resets it to 1 when it is bound (`if_utun.c:1833`). It is one `setsockopt`.
Verified: `utun_start`, `utun_ctl_rcvd`, the option handler and the public 27.3 header were read. The effect was not measured.
VERIFY (owner, root): count the packets for each batch and the CPU for each GB with 1, 16 and 64. Keep the smallest value that gives the gain, because a long queue adds delay.

### PF-14: Each utun packet needs one system call. A batch call exists, but it is private.
Evidence:
- utun is a datagram control socket. `read` and `readv` return one packet. `readv` splits one packet over buffers; it does not batch.
- `recvmsg_x` reads many packets from the utun. sing-tun uses it. `sendmsg_x` also works on control sockets, but the kernel then calls the utun one packet at a time (`XNU:bsd/kern/kern_control.c`, `ctl_send_list`). In sing-tun it is behind an experimental option.
- Stand-in on a local socket pair, 1284 bytes: `write` 250 to 270 ns, `read` 220 to 230 ns. This is not a utun number.

Implication for Ombra Mac: use `read` and `writev`. `recvmsg_x` is private, and PF-4 shows how small the gain of such a call is. Do not plan it.
Verified: `ctl_send_list` calls the utun for each packet, because the utun sets no `send_list`. The socket pair test ran again: write 262, read 237 ns.

### PF-15: The 4-byte header needs no copy.
Evidence: utun puts the address family (network byte order) in front of each packet. tun-rs uses `readv` and `writev` with a separate 4-byte part (`R:tun-rs-2.7.5/src/platform/unix/tun.rs`). On the socket pair the second part costs about 50 ns.

Implication for Ombra Mac:
- Read: read the packet into a buffer and give the core the slice from byte 4. This costs nothing.
- Write: use `writev` with the header and the packet. The core arena has no room in front of the packet.
- Verified: socket pair again: `writev` 316 ns against `write` 262 ns, `readv` 289 against `read` 237 ns.
- Opening the utun is about 60 lines of `libc` calls (see `R:tun-rs-2.7.5/src/platform/macos/tuntap.rs:45-110`). An own version is smaller than the crate and can set PF-13.

### PF-16: One data thread is the right start. The writer thread of Android has less reason here.
Evidence:
- On Android a TUN write runs the TCP receive path in the calling thread (P10, `O:android/tunnel.rs`). On macOS `ifnet_input` puts the packet in the queue of a kernel input thread and wakes it (`XNU:bsd/net/dlil_input.c`, `dlil_input_async`; `dlil.c:5021-5027`: one input thread for each interface that is not loopback).
- The lab client uses one worker thread and carries 1.5 to 1.8 Gbit/s.
- On the phone one worker was fastest and used about half the CPU of four (`O:android/ffi.rs:51-55`).
- The official Mac app uses `Runtime::new()`, which is one worker for each core (`U:rustlib/src/apple/ffi.rs:65`).
- tokio waits with `kevent`. A blocking reader thread adds one thread switch for each batch.

- Not considered before: a `current_thread` runtime that runs in the main thread of the daemon. It needs no second thread and no wakeups between threads. The lab and Android use the multi-thread runtime with 1 worker. The control socket and the API client then share this one thread, so no blocking call is permitted there. This is true for 1 worker too.

Implication for Ombra Mac: use a tokio runtime with 1 worker, an `AsyncFd` reader and direct writes. Keep the yield after a full batch (P24).
Verified: `dlil_input_async` and the input thread for each interface were read in the source. Not measured.
VERIFY (owner, root): measure 1 worker against `current_thread` and against 1 worker plus a writer thread, at 500 Mbit/s and at full load.

### PF-28: The kill switch adds a `pf` pass for each packet on each interface. The cost is not measured.
Evidence:
- When `pf` is on, each packet takes one global mutex (`pf_lock`) in `pf_af_hook` (`XNU:bsd/net/pf_ioctl.c:4613-4636`).
- A tunnel packet passes two times: on the utun and on the physical interface. Each other packet of the Mac passes also, with loopback included.
- With `keep state`, only the first packet of a flow walks the rules. The next ones find the state in a tree (`pf.c`, `pf_test`, `pf_test_state_udp`). A `no state` rule makes each packet walk the rules.
- `set skip on lo0` ends the test before the rules and states (`PFI_IFLAG_SKIP`), but after the lock.

Implication for Ombra Mac: put the rule for the relay and the rule for the utun first, with `quick` and `keep state`. The rule set of `macos-tunnel.md` has this form. Keep the rule set short. Expect a cost that no lab number of this document contains.
VERIFY (owner, root): CPU for each GB and ping at 500 Mbit/s with the kill switch on and off. Do this in the same test as PF-13.

---

## 5. Scheduling

### PF-17: A LaunchDaemon without `ProcessType` gets a low priority.
Evidence:
- `launchd.plist(5)`: without the key "the system will apply light resource limits to the job, throttling its CPU usage and I/O bandwidth". "Interactive jobs run with the same resource limitations as apps, that is to say, none." The page prefers this key to `Nice`.
- Priorities of the system daemons that run on this Mac (`ps`): `Interactive` is 31 or more. `Background` is 4.
- Corrected: the first text found 20 in only 3 of 6 processes without the key. The reason is an old key: most Apple daemons without `ProcessType` set `POSIXSpawnType` instead. Of the daemons that have neither key, or `Standard`, `apfsd`, `rtcreportingd` and `ReportCrash` are at 20. `fseventsd` (50) and `threadradiod` (37) are higher.
- It is a clamp, not only a number: the job gets at most `THREAD_QOS_UTILITY` and disk tier 1, and all child processes inherit it (second link below).
- Other projects report the same: priority 20 without the key, 31 with `Interactive`, 4 with `Background` ([macOS 27 test](https://github.com/nwverse/persona/issues/13359), [LaunchDaemon test](https://github.com/getroundhouse/roundhouse/pull/4284)). The second one says that the process cannot remove the limit by itself.
- The network extension of the official app runs at 31 or higher (31 and 37 in two checks).

Implication for Ombra Mac: set `ProcessType` to `Interactive`. Do not set `Nice`: it does not move threads that have a QoS class (first link).
Verified: man page, both links and the plists of the running daemons were read. The two links are reports of other projects, not Apple documents.
VERIFY (owner): after the install, `launchctl print system/<label>` must show `spawn type = interactive (4)`.

### PF-18: A low class can cost a factor of 6.
Evidence: the default lab binary with `taskpolicy -c`, one run each. The limit applied to the client, the relay and the apps:

| Limit | Upload, Mbit/s | Upload, CPU-s/GB | Download, Mbit/s | Download, CPU-s/GB |
|---|---|---|---|---|
| None | 1820 | 4.4 | 1513 | 4.2 |
| Utility | 1793 | 4.4 | 1103 | 5.6 |
| Background | 289 | 27.4 | 241 | 26.5 |

In the background class ChaCha20 needs about 3800 ns for a message, not 740 ns.

Implication for Ombra Mac: never use `Background` or `Adaptive`. The utility class is good on an idle Mac, but it must wait when other programs are busy.
Verified: raw output read. It is one run for each limit, and the limit also slowed the test relay. So "27 % less download" is an example, not a measured loss of the client.

### PF-19: The data thread needs the class `USER_INITIATED`.
Evidence:
- `sys/qos.h`: a thread without a class gets `QOS_CLASS_DEFAULT`. `USER_INTERACTIVE` is "not an energy-efficient QOS class to use for large tasks".
- Apple: the system uses the QoS class to select P or E cores ([Apple](https://developer.apple.com/news/?id=vk3m204o)).
- A thread that waits in `kevent` uses no CPU, so a high class costs nothing at idle.

Measured on 2026-12-25 (estimates, lab, runs of 3 s in turn, ten busy threads beside it, the client thread at priority 31 or 37):

| Load, runs for each side | Case | Priority 31 | Priority 37 |
|---|---|---|---|
| none, 3 | upload max | 1766 to 1781 Mbit/s | 1782 to 1797 Mbit/s |
| 31 (no class, as a build in a terminal), 5 | download 100, ping p95 | 4.6 to 8.0 ms | 2.4 to 2.5 ms |
| 31, 5 | upload max | 1005 to 1172 Mbit/s, ping p95 9.3 to 13.7 ms | 1106 to 1181 Mbit/s, ping p95 7.5 to 8.4 ms |
| 37 (`USER_INITIATED`), 3 | download 100 | 35 to 62 Mbit/s, ping p95 398 to 590 ms | 100 Mbit/s, ping p95 2.4 to 2.6 ms |
| 37, 3 | upload max | 30 to 48 Mbit/s | 1260 to 1304 Mbit/s |

- XNU holds a daemon at `USER_INITIATED` at most, priority 37, and a child of a terminal at 31 (`osfmk/kern/task_policy.c`, `tep_qos_ceiling`). So `USER_INTERACTIVE` gives a daemon no more, and the lab always ran at 31. The lab sets the priority with `LAB_CLIENT_PRIORITY`.
- The energy for the same packets is equal at 31 and 37 on an idle Mac (`ri_energy_nj`, 3 runs).
- The holder of a `pthread` mutex gets the priority of the thread that waits for it. So the main thread at 31 does not hold the data thread back.

Implication for Ombra Mac: `ProcessType` and `USER_INITIATED` for the data thread only.
Corrected: this needs `ProcessType` = `Interactive` first. Under the clamp of PF-17, `pthread_set_qos_class_self_np` cannot raise the class.
Verified: `sys/qos.h` and the Apple page were read. The page says that the QoS class influences the choice of the core; it does not promise a core.
VERIFY (owner): `ombrad.log` has `data thread priority=37`, and `ps -M -p $(pgrep app.ombra.mac.d)` shows one thread at 37 and the others at 31. Then the ping with a full `cargo build` in the background, before and after.

### PF-20: Idle cost is one wakeup each second. App Nap is for apps.
Evidence:
- The connected core has a WireGuard timer of 1 Hz (`O:quicwg.rs`, `WG_TIMER_TICK`). The comment says that a longer period gives wrong timer decisions. The liveness probe at idle is about one each 55 s (`speed-lab.md`, LAB-3).
- `kern.timer.coalescing_enabled` is 1, so the kernel can join timers.
- The time of the core stops while the Mac sleeps: `Instant` in Rust uses `CLOCK_UPTIME_RAW` on macOS (Rust documentation). So QUIC timers do not count sleep. The core has `WakeInstant` for the liveness check. `macos-tunnel.md` covers the wake event.
- Apple describes App Nap for apps with windows ([Apple](https://developer.apple.com/library/archive/documentation/Performance/Conceptual/power_efficiency_guidelines_osx/AppNap.html)). The page does not name daemons.

Implication for Ombra Mac: do not change the 1 Hz tick. The daemon must send status changes to the menu bar app. The app must not poll. App Nap of the menu bar app does no harm to the tunnel.
Verified: the Apple page and the timer code were read. The page names no daemons and no menu bar apps.
VERIFY (owner, root): `sudo powermetrics --samplers tasks` with an idle tunnel for 5 min. Target: about 1 to 2 wakeups each second.

### PF-30: launchd joins the timers of its jobs. This can disturb the packet timing.
Evidence:
- `launchd.plist(5)`, key `LegacyTimers`: "By default [...] timers created by launchd jobs are coalesced." The key turns this off, but "may have no effect if the job's ProcessType is not set to Interactive".
- quinn uses timers of a few milliseconds for the ACK delay, the pacing and the loss detection.
- Test in a terminal: a `kevent` wait of 1 ms comes 0.13 ms late in each QoS class and under the utility limit. So the class alone is not the problem. A job of launchd was not tested, because this review must not load one.

- Closed on 2026-12-25. `xpcproxy` sets the latency tier 3 for each job without `LegacyTimers` (disassembly). With this tier a `nanosleep` of 1 ms comes 7 ms late (p50). But the tier did not survive the `exec` of a test program that makes the same two calls, and a `kevent` timeout, the only timer of tokio, does not use the tier or the class: it comes 1/8 of its length late, at most 1 ms, and 1/4 and 2 ms while nobody uses the Mac (measured, and `kqueue_scan` in XNU).
- An exact timer (`EVFILT_TIMER` with `NOTE_CRITICAL`) in place of the timers of tokio gave 0.2 ms at the ping p50 and p95 of a 100 Mbit/s download, for 4 % more CPU and 16 % more small packets. Not worth the code.

Implication for Ombra Mac: no `LegacyTimers`.

### PF-32: The connected socket of the core (patch P62, C2) gives the gain of PF-4.
Evidence: `lab::bench::bench_padding`, 5 runs for each side in turn, core `3f48b64` against the same core with `connected-udp` (2026-12-26, estimates):

| Case | Client CPU for each GB, before | After | Change |
|---|---|---|---|
| Upload, full speed (1799 -> 3189 Mbit/s) | 4.44 s | 2.48 s | -44 %, "clear" |
| Upload 10 Mbit/s | 57.1 s | 44.3 s | -22 %, "clear" |
| Download, full speed (1513 -> 1528 Mbit/s) | 4.18 s | 3.80 s | -9 %, "clear" |
| Download 25 Mbit/s | 35.4 s | 30.9 s | -13 %, "clear" |
| Download 100 Mbit/s | 11.8 s | 9.5 s | the ranges overlap |

- The ping at the fixed rates is the same inside the noise. `relay-pq` (C1) changes no number.
- A first version stopped after `ENOBUFS`: tokio takes the socket as not writable until the next event of the kernel, and no event came. A test with false errors found it (`a_full_queue_without_an_event_stops_nothing`). Now the next try comes after 2 ms at most.
- quinn still sends at most 20 packets each time that its task runs (`MAX_TRANSMIT_DATAGRAMS` counts packets, not sends). So 10 packets for each send do not empty its queue faster.

Live, 2026-12-26, one Wi-Fi, a relay with an idle ping of 10 ms, 4 streams to a public speed test (estimates; the two builds did not run in turn):

| | Build 6, not connected, 4 runs | Build 7, connected |
|---|---|---|
| Upload, CPU of the daemon for each GB | 8.0 to 8.6 s | 6.6 to 8.3 s (6 runs) |
| Upload, speed | 315 to 437 Mbit/s | 217 to 432 Mbit/s (11 runs) |
| Upload, ping p95 | 51 to 70 ms | 65 to 131 ms (11 runs) |

- The counters of the Wi-Fi queue (`netstat -qq -I en0`) show the reason. With the connected socket, FQ-CoDel dropped only 2 to 6 packets in an upload and stopped the flow 2 to 6 times (`flow control`). The tunnel is one flow for this queue, so a stop holds all packets of the tunnel, also a ping. Without a peer there is no stop: the queue drops some packets early, and the window gets smaller.

Implication for Ombra Mac: C2 is off. The CPU is not a limit at these rates, and the ping under load is.
VERIFY before it goes on: the two builds in turn, and a limit that keeps the queue below the point where the kernel stops the flow.

### PF-33: Three more ideas give too little.
Evidence (2026-12-26, estimates, all on top of C2):
- **An ACK of the relay for each 9th packet, not each 4th, and a smallest window of 12 packets:** 2.3 % less CPU for an upload at full speed (5 runs, "clear"). No change of speed or ping on links of 10 and 300 Mbit/s and with 1 % loss. Without C2 a threshold of 10 gave about 11 %, and the tunnel ran at 6 to 14 Mbit/s for some seconds in 2 of 14 runs (core `rust/PERF.md`, section 5).
- **Small packets up to 140 bytes that keep their wait when a large packet goes out** (`datagram_coalescer.rs`): with 4 uploads and 4 downloads at the same time, the ACKs of the downloads need 0.16 in place of 0.23 Mbit/s of uplink for each Mbit/s down (4 runs, link of 100 Mbit/s up). With a slow uplink or one upload it is less or inside the noise. But a large packet then goes before a small one of the same flow. A rule that looks at the packet (only TCP ACKs wait, all others go at once) is worse: the ACKs of an HTTP/3 download are UDP, so each would need its own full-size packet, and the times of the packets would show what they hold (P58).
- **`pfctl` without `fork` in the daemon:** a small program with 14 MB of memory and a busy thread. One `fork` with `execve` holds that thread back for about 0.15 ms. A few of 600 runs had a gap of up to 6 ms. The daemon does this two times each 5 s.

Implication for Ombra Mac: none of the three.

### PF-34: Behind the queues of the interface, the packets of an upload wait in one line. It was up to 87 ms long at 10 Mbit/s.
Evidence:
- The kernel has a queue for each flow (FQ-CoDel) in front of the socket of the utun, and a flow that was quiet goes first. Two places behind it have one line for all packets: the socket, with up to `UTUN_OPT_MAX_PENDING_PACKETS` packets (`utun_start`, `XNU:bsd/net/if_utun.c`), and the send queue of the tunnel (core patch P60: 4 ms of data, at least 20 full-size messages).
- While the tunnel is full, both are full. A ping then waits behind 64 + 20 packets: 87 ms at 10 Mbit/s, 17 ms at 50 Mbit/s, 6 ms at 400 Mbit/s (64 packets and 4 ms) [calculated].
- The kernel takes a new value of the option at each time, and only three other options of the utun need root (`utun_ctl_setopt`) [read in the code of macOS 26, not tested: it needs root].
- The stand-in of the lab had 16 packets in its socket. That is the number of the option, the daemon sets 64. So the lab numbers of P60 were too good on slow links. The stand-in now has the 64 and the rule below (`lab/utun.rs` of the core, `LAB_PENDING=64` for the daemon before the rule).

Change 1, in the daemon (`Pending` in `bridge.rs`): while the tunnel is full, the limit is the number of packets that the tunnel takes in 2 ms, from 1 to 64. While the tunnel has room it is 64, as before: the socket is then empty, and a large limit gives the reader the most packets for each wakeup. The 2 ms are more than the reader takes in most looks (it looks each 1 to 3 ms), and they give 64 again from about 330 Mbit/s.
Change 2, in the core (patch P63): the send queue keeps at least 4 full-size messages, not 20.

Lab, the link model with the stand-in (`lab_utun`, 4 uploads, 3 runs for each side in turn, estimates). Ping p50 and p95 during the upload:

| Uplink, idle ping | 64 packets | Change 1 | Changes 1 and 2, and PF-35 |
|---|---|---|---|
| 10 Mbit/s, 44 ms | 160 and 178 ms | 100 and 115 ms | 81 and 93 ms |
| 50 Mbit/s, 23 ms | 57 and 65 ms | 46 and 53 ms | 45 and 53 ms |
| 300 Mbit/s, 13 ms | 31 and 36 ms | 31 and 37 ms | 31 and 36 ms |
| 400 Mbit/s, 13 ms | 20 and 23 ms | 20 and 23 ms | 20 and 23 ms |

- The rate is the same in each row (9.0, 46.9, 282 and 374 Mbit/s).
- A send queue with at least 3 or 6 messages gives about the same as 4 (79 to 83 ms at 10 Mbit/s, 3 runs).
- `lab_mac`, the model of the home Wi-Fi (400 Mbit/s, 5 runs for each side): no number changes.
- Not in the model: the time that the kernel thread needs to move packets into the socket, so the CPU cost of a small limit. The rule gives a small limit only on a slow link, where the CPU is no limit.

Not kept:
- **A largest limit of 16:** above about 85 Mbit/s the socket would hold less than the 2 ms. The difference is inside the noise of the model (2 runs), and a small value costs more wakeups of the kernel at a high rate. T11 can measure it (`MAX_PENDING`).
- **A send queue of 2 ms, with a wakeup of the reader when the tunnel has room again:** a queue of 2 ms with the look each millisecond gave 2 ms at 50 Mbit/s and nothing outside the noise at 300 Mbit/s (2 runs). On a Mac that nobody uses, a timer ends up to 2 ms late (PF-30), so 2 ms without the wakeup can leave the sender without data. The wakeup needs one more patch of quinn-proto. Too little for that.

Implication for Ombra Mac: changes 1 and 2. On an uplink of 330 Mbit/s or more, nothing changes.
VERIFY (owner, T11): an upload on an uplink of 50 Mbit/s or less, with a ping beside it. `ombrad.log` must have no line `UTUN_OPT_MAX_PENDING_PACKETS`.

### PF-35: The limit of the window by delay did not work below 4 Mbit/s.
Evidence:
- `MIN_RATE` of `bbr/delay_cap.rs` (core patch P59): below 4 Mbit/s the window got no step down, because a smaller window only moved the queue into the datagram queue of quinn (256 KiB, 0.7 s at 3 Mbit/s).
- With the reader that asks for room (P60), that queue is short, and the packets wait in the kernel in front of the utun. So the reason is gone for the Mac. Android does not have this limit.
- Lab, a link of 3 Mbit/s with RTT 60 ms: the window was 3.9 MB (no limit). With a `MIN_RATE` of 0.5 Mbit/s it is about 50 KB.

Lab (`lab_slow_mac` and the link scenarios with `LAB_UTUN=1`, 4 uploads, 2 or 3 runs for each side in turn, estimates). "Before" is build 8. "After" has PF-34 and a `MIN_RATE` of 0.5 Mbit/s (P63):

| Uplink | Ping p50 during the upload, before | After | Rate, before and after |
|---|---|---|---|
| 3 Mbit/s, RTT 60 ms | 465 ms | 133 ms | 2.71 and 2.73 Mbit/s |
| 1 Mbit/s, RTT 150 ms, after a move from the 3 Mbit/s | 1056 ms | 395 ms | 0.82 and 0.83 Mbit/s |
| 1 Mbit/s, RTT 300 ms | 868 ms | 467 ms | 0.90 and 0.89 Mbit/s |
| 3 Mbit/s with 30 ms of jitter | 523 ms | 385 ms | 2.72 and 2.73 Mbit/s |
| 20 Mbit/s, RTT 40 ms | 115 ms | 82 ms | 18.3 and 18.3 Mbit/s |
| 20 Mbit/s after a move from 300 Mbit/s | 167 ms | 123 ms | 17.9 and 17.9 Mbit/s |
| 30 Mbit/s with 30 ms of jitter (6 and 14 runs) | 149 ms | 123 ms | 27.0 and 26.1 Mbit/s, the ranges overlap |

- In the first 10 s after the move to 1 Mbit/s the rate was 0.90 and 0.85 Mbit/s.
- With jitter at 30 Mbit/s the rate is about 3 % lower. 9 of the 14 runs had a send queue with at least 8, 12 or 20 messages, which changed nothing.
- After an outage of 2, 5 or 12 s, the rate is the same inside the noise (3 runs).
- Without a reader that asks for room, one upload at 3 Mbit/s has a longer ping with the new value (about 500 against 226 ms, 2 runs). The Mac daemon always asks in Stealth mode.
- A unit test with the model of `delay_cap.rs` fails with the old value: the queue of a link of 3 Mbit/s stays at 0.9 s.

Implication for Ombra Mac: core patch P63, in the core from `f6c742e`.
VERIFY (owner): the same test as PF-34, on a link below 4 Mbit/s if there is one.

### PF-36: A dip of the rate of the link turned the limit of the window off.
Evidence:
- The limit of the window by delay (core patch P59) tests each change of the window: a step down, or a step up. A review of the code
  (`docs/review/code-polish.md`, CR-1) found that a period with a short dip of the rate of the link looks as "the delay is not our
  queue" in both tests. The RTT with our own queue then became the base, and there was no step down for 2 to 16 s.
- Each link of the lab had a constant rate. A radio link has no constant rate, so no lab run showed the fault. The live ping during
  an upload on Wi-Fi was 51 to 70 ms (p95, PF-32), and the lab gave 20 to 23 ms for the model of that link.
- New: the link emulator of the core has dips (`lab_dips`): each second a stop of 40 ms, or each 0.5 s a rate of 40 % for 60 ms.

Change (core patch P64, `bbr/delay_cap.rs`, behind the cargo feature `delay-cap-dips`): a step tells something only when nothing
else changed in its period.
- A step up is no proof that the delay is not ours. If the rate goes up more than the step can give (the end of a dip), or not at
  all, the step is undone.
- A step down whose queue is gone is a success, also when the rate is lower for a moment: the inner flows slow down while the
  tunnel holds their packets. Before, a lower rate undid such a step, the window went back to a size that limited nothing, and
  the next step held the flows again.
- A step down that fails counts as "not our queue" only when the RTT is the same and the rate fell as the window or not at all.
  With a longer RTT or a much lower rate it tells nothing, and the next step waits 250 ms.

Lab: `LAB_UTUN=1 scripts/lab.zsh ab HEAD 5` in the Ombra repo, with the stand-in for the utun as in the Mac daemon, 5 runs for each
side in turn, 7 link scenarios, 2026-12-27 (estimates). Ping p50 and p95 during the upload, and the rate:

| Link | Phase | Without P64 | With P64 | |
|---|---|---|---|---|
| 50 Mbit/s, RTT 10 ms | a stop of 40 ms each second | 82 and 138 ms, 44.4 Mbit/s | 30 and 46 ms, 45.0 Mbit/s | "clear" |
| | 40 % of the rate for 60 ms each 0.5 s | 185 and 231 ms, 42.7 Mbit/s | 31 and 57 ms, 43.5 Mbit/s | "clear" |
| | the 10 s after the dips | 34 and 211 ms | 30 and 36 ms | "clear" |
| 300 Mbit/s, RTT 11 ms | a stop of 40 ms each second | 41 and 66 ms | 31 and 49 ms | "clear", the same rate |
| | 40 % of the rate for 60 ms each 0.5 s | 43 and 74 ms | 31 and 55 ms | "clear", the same rate |
| | the 10 s after the dips | 48 and 60 ms | 30 and 36 ms | "clear", the same rate |
| 400 Mbit/s, RTT 11 ms (`lab_mac`), RTT 120 ms, a move to 20 Mbit/s, 3 and 1 Mbit/s | | | | no clear change for the worse |
| 100 up and 200 down, 4 uploads and 4 downloads | | 48 and 88 ms | 32 and 40 ms | the ranges overlap |
| **30 Mbit/s, RTT 50 ms, a random delay of up to 30 ms** (`lab_jitter`) | | 26.1 Mbit/s, 119 and 173 ms | **19.8 Mbit/s**, 108 and 123 ms | **the rate is "clear" lower: -24 %** |

- The cost in the last row has a reason in the design of the limit. It permits a queue of 37.5 ms above the smallest RTT of the
  connection, and on that link the delay of the link itself is almost as large. Without P64 the rate stays high there only because
  the same wrong "not our queue" keeps the limit off. The limit needs a rule for jitter before P64 can be the default.
- The lab counts each hold of an inner flow as a loss. The TCP of macOS gets no loss from the queue of the utun (DESIGN §5.4), so
  the real cost can be smaller [not measured].
- Three other versions of the same day are not kept. Without the second point, the rate fell for some seconds in 4 of 16 phase
  runs, for example to 143 in place of 281 Mbit/s: a trace of the limit showed the cause. A step down that counts as a success at
  each fall of the RTT cost 19 % in `lab_jitter`. A wait of one period after a large rate loss changed nothing there.

Implication for Ombra Mac: P64 is in the core, but off, as C2: the default build has the behaviour of build 9. To test it, add
`"delay-cap-dips"` to the features of the core in `daemon/Cargo.toml`.
VERIFY (owner, T11): the ping and the rate of an upload on Wi-Fi, with the feature and without it in turn. If the home Wi-Fi has
the gain and no loss of rate, the feature can go on for this Mac.

### PF-37: On a real interface the connected socket gives its CPU gain. The question of PF-32 is still open.
Evidence: the LAN lab of the Ombra repo, `LAB_REPEATS=1 LAB_FEATURES=connected-udp scripts/lab.zsh ab -r HEAD 5
lab::bench::bench_padding`, 2026-12-27, the Mac on Wi-Fi, the far end on the home server. 5 runs for each side in turn
(`docs/research/measure.md` of that repo, MS-6):

| Case | Number | Without the socket | With it | Change |
|---|---|---|---|---|
| Upload max (about 190 Mbit/s) | ping p50 and p95 | 8.8 and 14.6 ms | 8.4 and 14.7 ms | the ranges overlap |
| Upload 10 Mbit/s | client CPU for each GB | 79.6 s | 45.2 s | -43 %, "clear" |
| Download 25 Mbit/s | client CPU for each GB | 39.8 s | 27.8 s | -30 %, "clear" |
| Download 100 Mbit/s | client CPU for each GB | 10.5 s | 8.2 s | -21 %, "clear" |
| Idle, a ping each 10 ms | client CPU | 2.31 % | 1.54 % | -34 %, "clear" |

- The gain at the fixed rates is larger than on the loopback interface (PF-32: 22 % and 13 %), as PF-31 expected: a real interface
  has the policy lookup for each packet of a socket without a peer.
- The first try of this command failed in the script: `LAB_FEATURES` went to cargo as one word. So no comparison of a feature ran
  before this day.
- The run does not show what PF-32 saw. The counters `flow control` and `early` of the Wi-Fi queue (`netstat -qq -I en0`) had the
  same values before and after the 10 runs, so the queue of the Mac was never full. The limit of `upload max` was the far end
  (likely its receive buffer, `docs/review/code-polish.md` CR-12), not the link.

Implication for Ombra Mac: C2 stays off. Nothing here is against it, and the CPU gain at daily rates is large, but the one fault
that turned it off was not in the test.
VERIFY: the far end with a receive buffer of 8 MiB, then the same comparison with the two counters for each side. Then the owner
test of T11 with the app. If the stop of the flow makes the ping longer there, CR-3 of the review has the next step: a stop of the
kernel must reach the limit of the window.

### PF-38: After a long sleep, the 2 s of probes only delayed the next connect.
Evidence:
- The relay closes a QUIC connection 600 s after the last packet of the client (`QUIC_IDLE_TIMEOUT`, the smaller value of both
  sides counts). The timers of quinn use the clock that stops in a sleep (PF-20), so quinn does not close the connection, and the
  check after a wake (P55) probed for 2 s before the core could connect again.
- The liveness check has the clock that goes on in a sleep (`WakeInstant`).

Change (core patch P65): the check keeps the time of the last packet to the relay or from the exit. At a wake or a move, a tunnel
without a packet for 1200 s is dead at once. It is two timeouts and not one: the relay starts its time again one time when it sends
its first packet after the last one of the client, for example a packet of a server for an open connection that comes in the
sleep.

Implication for Ombra Mac: after a night with the lid closed, the connect starts about 2 s sooner. After a sleep below 20 minutes
nothing changes. No lab can measure it: T7.

### PF-39: Three small costs of the daemon.
Evidence (`docs/review/code-polish.md`, DR-2, DR-7, DR-8):
- **The wish on the disk.** Each Connect and each Disconnect waited for `F_FULLFSYNC` of the file `wanted` on the main thread,
  before the lock and before the unlock. A wish for this boot is void after each power failure, so it now uses `F_BARRIERFSYNC`.
  Medians of 30 calls in 3 rounds, debug build, in a temporary folder of this Mac: Connect 7.8 ms to 1.7 ms, Disconnect 3.5 ms to
  0.9 ms. The kill switch keeps the full flush.
- **A late signature.** At a Wi-Fi join, macOS stores the signature some 100 ms after the address. The second look tested the lock
  again: about 10 runs of `pfctl`, each with a `fork` (PF-33). Now the results stay.
- **A tunnel without room.** The reader looked each millisecond for as long as the tunnel had no room: about 1000 wakeups each
  second on a dead path, in the 5 s without a network, and in an upload below about 1.3 Mbit/s. After 8 looks the wait is now 4 ms.

Implication for Ombra Mac: all three are in the daemon. T11 measures the wakeups.

### PF-40: The fixed address of the socket gives about two thirds of the gain of C2, without a peer.
Evidence (2027-01-01, the Ombra repo: `docs/research/lab-2027-01.md` and `docs/research/measure.md`, section 7; estimates):
- For a UDP socket with the address 0.0.0.0 and no peer, XNU does the work for the source address again for each packet (`udp_output`, the part with `in_pcbladdr`). One send of 1350 bytes on `en0`, one packet each 200 us: 8.7 us with 0.0.0.0, 6.3 us with the address of the interface, 5.2 us connected (`scripts/udpcost.c` there). The source address in `IP_PKTINFO` gives nothing.
- LAN lab on Wi-Fi, the core before against the core with patch P74, 5 runs for each side in turn, all "clear". Instructions of the client thread for each byte: upload 10 Mbit/s 163.4 to 92.7 (-43 %), download 25 Mbit/s 88.6 to 61.8 (-30 %), download 100 Mbit/s 53.0 to 44.1 (-17 %), idle with 100 pings each second 24.5 to 14.0 million each second (-43 %). The rate and the ping are the same.
- C2 on top of P74 still gives 16 to 26 % fewer instructions (5 runs, "clear"). So PF-4 and PF-37 gave C2 a gain of which the larger part was the source address.
- The numbers of PF-1, PF-4, PF-32 and PF-37 are CPU time. On this Mac the thread moves between the two core types, and the same command gave 14.7 s and then 36.1 s for each GB at 10 Mbit/s. With P74 a full upload on Wi-Fi had 17 % more CPU time and 70 % less energy, because macOS moved the lighter thread to the efficiency cores. The lab now counts instructions and energy for the thread.
- The socket has no peer: the interface queue does not stop its flow (PF-25, PF-32), and it gets no error of an ICMP answer (PF-26). When its address goes away, each send fails (as PF-27): the daemon tells the core each new address, and the core asks the kernel again each second and moves to a new socket by itself.

Implication for Ombra Mac: P74 is in the core from `1fd722f`, on by default. C2 stays off, and its test (T11) has less value now.
VERIFY (owner): T7 and T8 of `docs/LIVE-TESTS.md` have the checks (the local address of the socket in `netstat`, and the lines `Bf6pWz2R` and `Hn4dQs7V` of the detailed log).
Verified on 2027-01-02, after the owner installed 0.1.3 with Homebrew: `netstat -anv -p udp` shows one UDP socket of the daemon, with an address of this Mac as its local address and no peer, and the tunnel carries traffic. No other test of T7 ran.

---

## 6. Memory and size

### PF-21: No extra allocator.
Evidence: `malloc` and `free` are about 1 % of the client thread (PF-2). The arena of the core already removes most allocations (`O:bytes_arena.rs`).
Implication for Ombra Mac: keep the system allocator. It is hardened by Apple, and another allocator can gain 1 % at most. Another allocator also turns off the memory tagging of PF-29, because only the system allocator sets the tags.
Verified: the `sample` files show the hardened "xzone" allocator (`_xzm_xzone_malloc_tiny`).

### PF-29: Hardware memory tagging costs 0 to 4 % CPU. Turn it on.
Evidence:
- The M5 has memory tagging (`FEAT_MTE4` = 1). An ad-hoc signed program with the entitlements `com.apple.security.hardened-process` and `.checked-allocations` gets tagged pointers, and macOS stops it at a write after free. `macos-privilege.md` (MP-27) found the same. No Apple account is necessary.
- Lab, connected socket, the same binary with and without the entitlements, hardened runtime on both sides, 5 runs in turn:

| | Without | With tagging | Change |
|---|---|---|---|
| Upload, CPU-s/GB | 2.58 | 2.60 | +0.9 %, noise |
| Download, CPU-s/GB | 3.76 | 3.92 | +4.3 %, "clear" |
| Peak memory | 7.6 to 9.4 MB | 7.6 to 8.6 MB | none |

- The core ran 5 times (10 cases) with tagging and no fault. The tag of a pointer was checked in the small program, not in the lab binary.
- The network extension of the official app does not have these entitlements (`codesign -d --entitlements`).

Implication for Ombra Mac: security is goal 1, so accept the 4 %. It is the Mac form of the owner rule `memtagMode="sync"` for Android. On older Macs the entitlement should have no effect [secondary sources, not tested].
VERIFY (agent): check in the real daemon at start that a `malloc` pointer has a tag, and log it. A missing entitlement gives no error.

### PF-22: Expect about 10 to 20 MB of memory for the daemon.
Evidence:
- The lab process (client, relay and apps together) had a maximum resident size of 10 MB at idle and 13 MB in a full download.
- The official network extension used 12.7 MB on this Mac, and the official app 31.5 MB (`ps`, one moment).
- The kernel holds the socket buffer (up to 8 MiB) outside the process.

Implication for Ombra Mac: a target of less than 20 MB is realistic.
Verified: the lab process again: 13.6 to 15.4 MB maximum resident size at full load. The official extension used 16.6 MB and the app 45 MB in a second check.
VERIFY (owner): `footprint <pid>` of the real daemon after 24 h.

### PF-23: Dead code removal saves little. Do it for security, not for speed.
Evidence, machine code of the default lab binary (7.9 MB of code; it includes about 0.1 MB of the test harness and the lab):

| Part | Size | Can go? |
|---|---|---|
| aws-lc | 734 KiB | Only if the API client changes to ring. It also gives post-quantum key exchange. |
| regex (from `EnvFilter` of the log) | about 200 KiB | Yes, with a fixed log level |
| zip, zopfli, zlib (debug bundle) | about 125 KiB | Yes |
| clap | 0 | It is only in the `obscura` command, not in the library |

- `strip -x` changes the file from 14.0 to 11.0 MB. The Android library is 9.1 MB.
- The arm64 part of the official extension is 15.9 MB.

- Verified: a new build has 14.04 MB, and 11.01 MB after `strip -x`. The code sizes agree within the method (786, 298 and 188 KiB with constants and padding). clap is 0. The arm64 part of the official extension is 15.86 MB.

Implication for Ombra Mac: expect a stripped daemon of about 9 to 10 MB. Leave out the debug bundle: less code and less data at risk.
VERIFY: no daemon was built. Measure the real binary.

---

## 7. Is it worse than the standard Obscura app?

### PF-24: The code of the data path is expected to be lighter than the official Mac app. This is not measured.
Evidence, from the source of v1.189:
- Received packets: one callback for each packet, one `Data` copy, one new Swift `Task`, and `writePackets` with one packet (`U:apple/Packet Tunnel Provider/PacketTunnelProvider.swift`, `receiveCallback`). Swift gives no order for separate tasks, so packets can change their order [likely, not tested].
- Sent packets: one call into Rust and one lock for each packet (`sendPacket` loop in `startSendLoop`; `U:rustlib/src/quicwg.rs:420`).
- No socket buffer sizes (PF-6), no connected socket, no `fast-apple-datapath`, one worker for each core.
- The Ombra core has batches, the arena, the MTU floor and the ACK patches. An older bench gave 37 % more throughput and 31 % less client CPU for each packet than upstream (`rust/PERF.md`, section 1). That bench had 2 runs for each side and used a copy of the data path code, not the real crate.
- With the connected socket of PF-4, the lab shows 40 % less CPU up and 9 % less down than Ombra has today. Upstream has no such change.

Limits of this evidence:
- The official app uses Apple's packet tunnel API. The kernel path below it can be faster than a utun socket. This was not measured.
- Privilege, kill switch, sleep and DNS are not performance matters. Other documents cover them.

Verified: `PacketTunnelProvider.swift:247,403-430`, `quicwg.rs:420`, `net.rs:53` and `ffi.rs:65` of v1.189 agree.
Honest answer for the owner: the data path is expected to be equal or lighter. It is not proven. Two parts can make it worse than the official app until they are solved and measured: the utun socket with one packet at a time (PF-13) and `pf` on each packet (PF-28). Stability at a network change needs PF-26 and PF-27.

VERIFY (owner test): the same relay, city and time. Compare download, upload, ping under load, and CPU seconds of the two processes for 1 GB. At least 5 runs in turn.

---

## 8. Ranked optimisations

Gains are estimates from loopback. "Keep" needs a measured gain on the real path.

| Rank | Change | Expected gain | Cost in code | Risk | Status |
|---|---|---|---|---|---|
| 1 | Connect the QUIC socket after the relay race, with the public `sendmsg` | 40 % less CPU/GB up, 9 % down (28 to 30 % and 0 to 12 % at fixed rates) | 80 to 120 lines | Socket errors, address change, `ENOBUFS` (PF-25 to PF-27) | Built, but off: a worse ping on Wi-Fi (PF-32) |
| 2 | `ProcessType` = `Interactive` | Prevents the utility clamp and a loss under load | 2 lines of plist | None found | Do it |
| 3 | `UTUN_OPT_MAX_PENDING_PACKETS` = 64 or less | Real batches from the utun; size not known | 1 `setsockopt` | Too long a queue adds delay or loses packets | 64, and the packets of 2 ms while the tunnel is full (PF-34). Measure 16 against 64 with root |
| 4 | Runtime with 1 thread, utun writes in the same thread | Fewer wakeups than one worker for each core | Less code than Android | A slow write blocks the receive | Measure against a writer thread |
| 5 | Short `pf` rule set with `quick` and `keep state` first | Prevents a cost; size not known | None | Belongs to the kill switch design | Measure with root |
| 6 | `max_transmit_segments` = 10 with a public send loop | About 4 to 6 % (estimate) | About 10 lines | None found | With rank 1 (PF-32) |
| 7 | QoS `USER_INITIATED` for the data thread | Ping under load, not known | 3 lines | Energy | Measure under load |
| 8 | A short line behind the queues of the interface: the socket of the utun and the send queue (PF-34) | Ping during an upload below about 100 Mbit/s: 160 to 81 ms at 10 Mbit/s in the model | About 50 lines in the daemon, 1 constant in the core | A kernel that refuses a new value: the old one stays | Built. Owner test T11 |
| 9 | The limit of the window by delay from 0.5 Mbit/s (PF-35) | Ping during an upload below 4 Mbit/s: 465 to 133 ms at 3 Mbit/s in the model | 1 constant in the core | Few packets in each period of the limit | In core patch P63. Owner test T11 |
| 10 | A limit of the window that a dip of the link does not turn off (PF-36) | Ping during an upload on a link whose rate changes: the table of PF-36 | About 60 lines in the core | 24 % less rate on a link with much jitter (lab model) | Built, but off: core patch P64 behind the feature `delay-cap-dips`. Owner test T11 |
| 11 | No probes at a wake after 20 minutes without a packet (PF-38) | About 2 s sooner back after a long sleep | About 40 lines in the core | A connect in place of a tunnel that would still live: only if the relay keeps a connection longer than its timeout | Core patch P65. Owner test T7 |
| 12 | The wish with a flush that keeps only the order, no second lock test for a late signature, a longer wait for a tunnel without room (PF-39) | About 6 ms of each Connect, about 10 runs of `pfctl` at a Wi-Fi join, about 750 wakeups each second in a stall | About 60 lines in the daemon | None found | Built |

Costs that we accept: hardware memory tagging, 0 to 4 % (PF-29).

Rejected:

| Change | Reason |
|---|---|
| `-C target-cpu=apple-m5` | No gain, and not safe on other Macs (PF-8, PF-9) |
| `sendmsg_x` and `recvmsg_x` (`fast-apple-datapath` or own code), on UDP and on the utun | Only about 2.5 % for the client after `connect()` (PF-4). Private API, and lost packets at partial sends (PF-5) |
| PGO | At most 1 to 2 % (estimate), and more tools |
| AES-128 or aws-lc for QUIC | Less than 2 %, and a new fingerprint (AES-128 first) |
| Another allocator | 1 % at most, and no memory tagging |
| Longer WireGuard tick | Wrong timer decisions |

---

## Open questions

1. How much CPU do the utun and `pf` cost for each packet? Nothing here includes them. It needs a root test by the owner (PF-13, PF-16, PF-28).
2. How large is the gain of PF-4 on Wi-Fi with a real relay? Does flow control (PF-25) help or hurt there? Owner test.
3. Which cipher suite does the real relay select? Owner test.
4. Does the relay ask for fewer ACKs (`frame_rx.ack_frequency`)? This is still open from the Android project.
5. Closed: the joined timers of launchd do not reach the timers of tokio (PF-30).
6. Does the kernel of macOS 27 take each new limit of the utun socket, and how long is the ping during an upload on a slow uplink? Owner test T11 (PF-34, PF-35).
7. Does the ping during an upload on the real Wi-Fi fall with P64 as in the model, and does the rate stay? Owner test T11 (PF-36). And which rule lets the limit work on a link with jitter?
8. Does a stop of the flow by the kernel make the ping longer with the connected socket? The LAN lab needs a far end that is not the limit (PF-37).

Closed by the second review: how much of PF-4 stays with the public `sendmsg` only (all of it up, half down). The question about private system calls is no longer necessary: their gain is about 2.5 %.

## Recommendations

1. Build the first version simple: generic arm64 build, the release profile of the core, one tokio thread, own utun code with `UTUN_OPT_MAX_PENDING_PACKETS`, `ProcessType` = `Interactive`, memory tagging entitlements.
2. Give the core a small socket type for macOS with public calls only. Connect it after the race. Put the error rules of PF-25 and PF-26 and the address check of PF-27 in the same change. Without them, leave the socket not connected: a stable tunnel is more important than 40 % of a small CPU cost.
3. Add a utun mode to the lab before any more tuning, because the lab has no TUN cost on the Mac. Run it with `pf` on and off.
4. Make no release build that is tuned for one CPU. Use no private system call.
5. Do not promise "faster than Obscura" in the README before the owner test of PF-24.
