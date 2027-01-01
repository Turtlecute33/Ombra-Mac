//! The data path between the `utun` and the core (DESIGN §4.3, §5.4), and the config calls of the core (DESIGN §5.3.5).
//! `Bridge` is the `Os` of the core: the tokio worker calls it. `Tun` is the `Link` of `Machine`: the main thread calls it. Both
//! share one device. All packet code runs on the one tokio worker, so nothing here may block: no queue, and each lock is held
//! for one batch at most. The packets of an upload wait in the kernel while the tunnel is full (`Reader::room`).
//!
//! This file never uses the module `sys`, because the later split into two processes cuts here (F10). The only exception are the
//! packet helpers of the `utun` (SC-5). A test in `engine.rs` searches for it.

use crate::{
    control::Event,
    machine::Link,
    sys::utun::{MAX_PENDING, Read, keep, read, set_pending, would_block, write},
};
use bytes::Bytes;
use obscuravpn_client::{
    network_config::OsNetworkConfig,
    os::{os_trait::Os, packet_buffer::PacketBuffer},
    quicwg::QuicWgConnPacketSender,
    tokio::AbortOnDrop,
};
use std::{
    io,
    net::{Ipv4Addr, Ipv6Addr},
    os::fd::{AsFd, OwnedFd},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
        mpsc as channel,
    },
};
use tokio::{
    io::{Interest, unix::AsyncFd},
    sync::{mpsc, oneshot},
    task,
    time::{Duration, Instant, sleep},
};

/// The family header before each packet of the device (DESIGN §5.4).
const HEADER: usize = 4;
/// The reads of one batch, as many as the packets that `PacketBuffer` holds (`os/packet_buffer.rs:3` of the core).
const BATCH: usize = 100;
/// How soon the reader looks again after a full tunnel. The timer of tokio has steps of 1 ms.
const ROOM_CHECK: Duration = Duration::from_millis(1);
/// The same after [`QUICK_CHECKS`] looks in a row without room. A tunnel can have no room for seconds, for example on a dead path or
/// without a network, and 1000 wakeups each second would only use energy.
///
/// Room comes back as soon as one packet leaves the tunnel. A path that needs more than 8 ms for a full-size packet has less than
/// about 1.3 Mbit/s. The send queue of the core keeps at least 4 of them (`quic_tuning.rs`, `MIN_SEND_QUEUE`), at this rate 33 ms of
/// data, so it does not get empty in one long wait. A faster path gets the long wait only after a stop of its own.
const SLOW_ROOM_CHECK: Duration = Duration::from_millis(4);
const QUICK_CHECKS: u32 = 8;
/// The data that waits in the socket of the device while the tunnel is full, as time at the rate of the tunnel (PF-34). The
/// reader looks for room each 1 to 3 ms, so less than 2 ms gives it fewer packets than it can take. With the long wait the tunnel
/// takes less than one packet in this time, and the limit is 1.
const PENDING_TIME: Duration = Duration::from_millis(2);
/// The shortest time that measures the rate of the tunnel. After 2 times of it without an end, a pause was in the period, and
/// its rate is not that of the tunnel.
const PENDING_PERIOD: Duration = Duration::from_millis(100);

/// The way of a batch into the tunnel. The type of the core needs a real tunnel, so a test has its own one.
pub trait Packets: Clone + Send + 'static {
    /// Takes all packets and does not wait. It drops them if the tunnel is gone.
    fn send<'a>(&self, packets: impl Iterator<Item = &'a [u8]>);

    /// The bytes that the tunnel takes now without a long queue. 0: the packets must wait in the device.
    fn room(&self) -> usize;
}

impl Packets for QuicWgConnPacketSender {
    fn send<'a>(&self, packets: impl Iterator<Item = &'a [u8]>) {
        // The method of the type, not this one. It locks WireGuard one time for the batch (`quicwg.rs:428`, `:691`).
        QuicWgConnPacketSender::send(self, packets);
    }

    fn room(&self) -> usize {
        QuicWgConnPacketSender::room(self)
    }
}

/// The `Os` of the core. Its config calls go to `Control`, its packets go to the open device at once.
pub struct Bridge<T = QuicWgConnPacketSender> {
    events: mpsc::UnboundedSender<Event<T>>,
    /// The open device, for the writer. It is not the lock of the reader, so the two directions never wait for each other.
    device: Mutex<Option<Arc<OwnedFd>>>,
    /// Where the reader sends its packets. `None`: it drops them.
    sender: Mutex<Option<T>>,
    /// Packets of the device that the source filter dropped, and packets that the device did not take. Both since `attach`.
    foreign: AtomicU64,
    unwritten: AtomicU64,
}

impl<T: Packets> Bridge<T> {
    /// `Bridge` goes to `Engine::new`, `Tun` to `Machine::new`. There is no device yet: until the first `attach`, all packets of
    /// the core are dropped.
    pub fn new(events: mpsc::UnboundedSender<Event<T>>) -> (Arc<Self>, Tun<T>) {
        let (device, sender) = (Mutex::new(None), Mutex::new(None));
        let bridge = Arc::new(Self { events, device, sender, foreign: AtomicU64::new(0), unwritten: AtomicU64::new(0) });
        (bridge.clone(), Tun { bridge, reader: None })
    }

    /// Writes the packets in their order, in the calling thread (PF-16). An error drops only its packet.
    fn write(&self, packets: impl Iterator<Item = Bytes>) {
        let device = lock(&self.device);
        let Some(device) = &*device else { return };
        for packet in packets {
            if let Err(error) = write(device.as_fd(), &packet)
                && self.unwritten.fetch_add(1, Ordering::Relaxed) == 0
            {
                // Only the first one of a device. `detach` writes the count.
                tracing::warn!(step = "write to the utun", code = error.raw_os_error().unwrap_or(0), "failed");
            }
        }
    }
}

impl Os for Bridge {
    /// Waits for the answer of `Control`. The core never calls it again before the end (`os/os_trait.rs:10`). After `Err` it tries
    /// again by itself (CI-12).
    async fn set_os_network_config(&self, config: OsNetworkConfig, sender: QuicWgConnPacketSender) -> Result<(), ()> {
        let (reply, answer) = oneshot::channel();
        self.events.send(Event::Config(config, sender, reply)).map_err(drop)?;
        // `Control` dropped the reply: the config is not applied.
        answer.await.unwrap_or(Err(()))
    }

    /// Does nothing, so that the core can never open the lock. Only `Control` closes the device.
    async fn unset_os_network_config(&self) -> Result<(), ()> {
        Ok(())
    }

    fn packet_for_os(&self, packet: Bytes) {
        self.write([packet].into_iter());
    }

    /// The core holds no lock of its own during this call (`quicwg.rs:803`). The end of `drain` empties the list in each case.
    fn packets_for_os(&self, packets: &mut Vec<Bytes>) {
        self.write(packets.drain(..));
    }
}

/// The device of the tunnel, as `Machine` uses it.
pub struct Tun<T = QuicWgConnPacketSender> {
    bridge: Arc<Bridge<T>>,
    /// The reader task, and the other end of its `_running`: it closes when the reader has closed its descriptor.
    reader: Option<(AbortOnDrop, channel::Receiver<()>)>,
}

impl<T: Packets> Link for Tun<T> {
    type Sender = T;

    fn alive(&self) -> bool {
        self.reader.as_ref().is_some_and(|(_, ended)| ended.try_recv() == Err(channel::TryRecvError::Empty))
    }

    /// Only inside the tokio runtime.
    fn attach(&mut self, device: OwnedFd, v4: Ipv4Addr, v6: Ipv6Addr, sender: &T) -> io::Result<()> {
        let device = Arc::new(device);
        // SAFETY: the `AsyncFd` owns a clone of the `Arc`. So the descriptor stays open and is the same one for all its life.
        let watched = unsafe { AsyncFd::register_with_interest(device.clone(), Interest::READABLE) }?;
        let (running, ended) = channel::channel();
        let reader = Reader { device: watched, bridge: self.bridge.clone(), v4, v6, _running: running };
        self.set_sender(Some(sender));
        *lock(&self.bridge.device) = Some(device);
        self.reader = Some((tokio::spawn(reader.run()).into(), ended));
        Ok(())
    }

    /// One batch that the reader has already can still go to the old sender.
    fn set_sender(&mut self, sender: Option<&T>) {
        *lock(&self.bridge.sender) = sender.cloned();
    }

    /// It waits for the tokio worker, which must be another thread. The worker never waits, so this takes less than one batch.
    fn detach(&mut self) {
        self.set_sender(None);
        // The writer holds this lock for its full batch, so after this line no write runs.
        *lock(&self.bridge.device) = None;
        if let Some((task, ended)) = self.reader.take() {
            drop(task);
            let _ = ended.recv();
        }
        let [foreign, unwritten] = [&self.bridge.foreign, &self.bridge.unwritten].map(|count| count.swap(0, Ordering::Relaxed));
        if foreign + unwritten > 0 {
            tracing::info!(foreign, unwritten, "dropped packets");
        }
    }
}

/// The limit of the packets that wait in the socket of the device (`UTUN_OPT_MAX_PENDING_PACKETS`, PF-34). The kernel has a line
/// for each flow only in front of this socket. In the socket all packets are one line, so a ping waits there behind the packets
/// of an upload: 64 full-size packets are 66 ms at 10 Mbit/s.
///
/// While the tunnel takes all packets, the socket is empty, and the largest limit gives the reader the most packets for each
/// wakeup. While the tunnel is full, the socket is as full as the limit permits. So the limit is then the number of packets that
/// the tunnel takes in [`PENDING_TIME`]: 2 at 10 Mbit/s, and the largest one from about 330 Mbit/s.
struct Pending {
    limit: u32,
    /// The start of the period, and what the reader gave to the tunnel in it.
    since: Instant,
    packets: u64,
    /// A look in the period found a tunnel without room, or a batch took all the room.
    full: bool,
}

impl Pending {
    fn new(now: Instant) -> Self {
        Self { limit: MAX_PENDING, since: now, packets: 0, full: false }
    }

    /// Counts one batch. It returns the limit when a period ends with a new one.
    fn batch(&mut self, packets: usize, full: bool, now: Instant) -> Option<u32> {
        let time = now.saturating_duration_since(self.since);
        if time > PENDING_PERIOD * 2 {
            // The reader had no packets for a time, or the tunnel was stopped. The packets of now tell nothing about that time.
            *self = Self { limit: self.limit, since: now, packets: 0, full: false };
        }
        self.packets += packets as u64;
        self.full |= full;
        if time < PENDING_PERIOD || time > PENDING_PERIOD * 2 {
            return None;
        }
        // A full tunnel takes each packet that the reader gives it, so the rate of the reader is the rate of the tunnel.
        let in_time = (u128::from(self.packets) * PENDING_TIME.as_micros()).div_ceil(time.as_micros());
        let limit = if self.full { u32::try_from(in_time).unwrap_or(MAX_PENDING).clamp(1, MAX_PENDING) } else { MAX_PENDING };
        let before = self.limit;
        *self = Self { limit, ..Self::new(now) };
        (limit != before).then_some(limit)
    }
}

/// The task that reads the device. The order of the fields is important: the descriptor closes before `_running` ends the wait of
/// `Tun::detach`.
struct Reader<T> {
    device: AsyncFd<Arc<OwnedFd>>,
    bridge: Arc<Bridge<T>>,
    /// The addresses of the device. They never change (DESIGN §5.3.5), so they are not behind the lock of the sender.
    v4: Ipv4Addr,
    v6: Ipv6Addr,
    /// Nobody sends on it. Its end is the sign that the reader does not run any more.
    _running: channel::Sender<()>,
}

impl<T: Packets> Reader<T> {
    async fn run(self) {
        let error = self.forward().await;
        tracing::warn!(step = "read of the utun", code = error.raw_os_error().unwrap_or(0), "failed");
        let bridge = self.bridge.clone();
        // First the end, then the event: `alive` must be false when `Control` looks.
        drop(self);
        let _ = bridge.events.send(Event::ReaderEnded);
    }

    /// Waits until the tunnel has room, and returns the room in bytes (P60) and if there was a wait. Until then the packets stay
    /// in the kernel, which has a queue for each flow: a small flow, as a DNS query or a ping, goes first, and TCP slows down
    /// with no lost packet. In the queue of quinn, all packets wait in one line, and a full queue drops the oldest ones.
    ///
    /// Each look takes the sender of now, and nothing of it stays here between two looks. So a tunnel that ends or changes ends
    /// the wait, and the wait never keeps a tunnel open.
    /// `None`: the previous batch took the last packet before it could see an empty device. Wait for a new packet.
    async fn room(&self) -> Option<(usize, bool)> {
        let mut looks = 0_u32;
        loop {
            let sender = lock(&self.bridge.sender).clone();
            match sender.map_or(usize::MAX, |sender| sender.room()) {
                0 => {
                    looks = looks.saturating_add(1);
                    // Check once at the start of the long waits. A queued packet stays in the device.
                    if looks == QUICK_CHECKS + 1 && would_block(self.device.as_fd()) {
                        return None;
                    }
                    sleep(if looks <= QUICK_CHECKS { ROOM_CHECK } else { SLOW_ROOM_CHECK }).await;
                }
                room => return Some((room, looks > 0)),
            }
        }
    }

    /// Reads until the device is empty, a batch is full or the tunnel has no more room, and gives the batch to the tunnel. The
    /// logic of `android/tunnel.rs:84` of the core (P4, P24), which has no limit by the room. It ends only with an error of the
    /// device.
    async fn forward(&self) -> io::Error {
        // The one buffer for all packets. Each packet keeps its header in it, because the header comes with the same read.
        let mut packets = PacketBuffer::default();
        // `None` after a device that refused a limit: it keeps the one that it has.
        let mut pending = Some(Pending::new(Instant::now()));
        // A look found no room, and the reader then waited for a packet: the next batch tells `Pending` about it.
        let mut had_no_room = false;
        loop {
            let mut ready = match self.device.readable().await {
                Ok(ready) => ready,
                Err(error) => return error,
            };
            let Some((mut room, waited)) = self.room().await else {
                ready.clear_ready();
                had_no_room = true;
                continue;
            };
            let (mut kept, mut foreign, mut empty, mut end) = (0, 0, false, None);
            for _ in 0..BATCH {
                let Some(buffer) = packets.buffer().filter(|_| room > 0) else { break };
                match read(self.device.as_fd(), buffer) {
                    Ok(Read::Packet(packet)) => match u16::try_from(HEADER + packet.len()) {
                        Ok(size) if keep(packet, self.v4, self.v6) => {
                            room = room.saturating_sub(size.into());
                            packets.commit(size);
                            kept += 1;
                        }
                        _ => foreign += 1,
                    },
                    Ok(Read::Empty) => {
                        ready.clear_ready();
                        empty = true;
                        break;
                    }
                    Ok(Read::Again) => break,
                    Err(error) => {
                        end = Some(error);
                        break;
                    }
                }
            }
            if !packets.is_empty() {
                let batch = packets.take_iter().map(|packet| &packet[HEADER..]);
                let sender = lock(&self.bridge.sender).clone();
                if let Some(sender) = sender {
                    sender.send(batch);
                }
            }
            if foreign > 0 {
                self.bridge.foreign.fetch_add(foreign, Ordering::Relaxed);
            }
            if let Some(error) = end {
                return error;
            }
            let full = waited || room == 0 || std::mem::take(&mut had_no_room);
            let limit = pending.as_mut().and_then(|pending| pending.batch(kept, full, Instant::now()));
            if let Some(Err(error)) = limit.map(|limit| set_pending(self.device.as_fd(), limit)) {
                tracing::warn!(step = "UTUN_OPT_MAX_PENDING_PACKETS", code = error.raw_os_error().unwrap_or(0), "failed");
                pending = None;
            }
            // Packets can still wait, so the next `readable` does not wait. quinn sends at most 20 datagrams each time that its
            // task runs: without this line it gets no turn between two batches (P24).
            if !empty {
                task::yield_now().await;
            }
        }
    }
}

/// A panic ends the daemon (`panic = "abort"`), so a poisoned lock exists only in tests.
fn lock<V>(mutex: &Mutex<V>) -> MutexGuard<'_, V> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{control::Events, sys::fake::log_of};
    use obscuravpn_client::network_config::DnsContentBlock;
    use std::{
        fs::File,
        os::{fd::AsRawFd, unix::net::UnixDatagram},
        sync::Weak,
        time::Duration,
    };

    const V4: Ipv4Addr = Ipv4Addr::new(10, 75, 76, 77);
    const V6: Ipv6Addr = Ipv6Addr::new(0xfc00, 0xbbbb, 0xbbbb, 0xbb01, 0, 0, 0xc, 0x4c4d);
    const FOREIGN: Ipv4Addr = Ipv4Addr::new(198, 51, 100, 7);

    /// In place of the tunnel: it keeps the packets of each batch, and it has the room that a test sets. `None`: no limit. The last
    /// value has the time of each look for room.
    #[derive(Clone, Default)]
    struct Batches(Arc<Mutex<Vec<Vec<Vec<u8>>>>>, Arc<Mutex<Option<usize>>>, Arc<Mutex<Vec<Instant>>>);

    impl Packets for Batches {
        fn send<'a>(&self, packets: impl Iterator<Item = &'a [u8]>) {
            lock(&self.0).push(packets.map(<[u8]>::to_vec).collect());
        }

        fn room(&self) -> usize {
            lock(&self.2).push(Instant::now());
            lock(&self.1).unwrap_or(usize::MAX)
        }
    }

    impl Batches {
        fn set_room(&self, room: Option<usize>) {
            *lock(&self.1) = room;
        }

        /// The milliseconds between the looks for room, since the last call.
        fn waits(&self) -> Vec<u128> {
            std::mem::take(&mut *lock(&self.2)).windows(2).map(|looks| (looks[1] - looks[0]).as_millis()).collect()
        }

        fn sizes(&self) -> Vec<usize> {
            lock(&self.0).iter().map(Vec::len).collect()
        }

        fn packets(&self) -> Vec<Vec<u8>> {
            lock(&self.0).concat()
        }
    }

    /// An IPv4 packet with a number as its content.
    fn packet(source: Ipv4Addr, number: u16) -> Vec<u8> {
        let mut packet = vec![0; 20];
        packet[0] = 0x45;
        packet[12..16].copy_from_slice(&source.octets());
        packet.extend(number.to_be_bytes());
        packet
    }

    /// A pair of sockets in place of the device and the kernel, with room for some thousand small packets.
    fn pair() -> (OwnedFd, UnixDatagram) {
        let (device, kernel) = UnixDatagram::pair().unwrap();
        device.set_nonblocking(true).unwrap();
        kernel.set_nonblocking(true).unwrap();
        let size: libc::c_int = 1 << 20;
        for socket in [&device, &kernel] {
            for option in [libc::SO_RCVBUF, libc::SO_SNDBUF] {
                // SAFETY: the pointer and the length are of `size`, which lives during the call.
                let result = unsafe { libc::setsockopt(socket.as_raw_fd(), libc::SOL_SOCKET, option, (&raw const size).cast(), 4) };
                assert_eq!(result, 0);
            }
        }
        (device.into(), kernel)
    }

    /// The kernel gives a packet to the reader.
    fn arrives(kernel: &UnixDatagram, packet: &[u8]) {
        kernel.send(&[&[0, 0, 0, 2], packet].concat()).unwrap();
    }

    async fn until(condition: impl Fn() -> bool) {
        for _ in 0..5000 {
            if condition() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        panic!("the condition did not become true in 5 s");
    }

    fn data_path() -> (Arc<Bridge<Batches>>, Tun<Batches>, mpsc::UnboundedReceiver<Event<Batches>>) {
        let (events, received) = mpsc::unbounded_channel();
        let (bridge, tun) = Bridge::new(events);
        (bridge, tun, received)
    }

    fn descriptor<T>(bridge: &Bridge<T>) -> Weak<OwnedFd> {
        Arc::downgrade(lock(&bridge.device).as_ref().unwrap())
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn the_reader_gives_batches_of_100_in_order_without_the_header_and_without_foreign_packets() {
        let (bridge, mut tun, _events) = data_path();
        let ((device, kernel), tunnel) = (pair(), Batches::default());
        for number in 0..250 {
            arrives(&kernel, &packet(V4, number));
        }
        for number in 0..30 {
            arrives(&kernel, &packet(FOREIGN, number));
        }
        // A datagram without a packet, and the other family.
        kernel.send(&[0, 0]).unwrap();
        let mut v6 = vec![0; 40];
        v6[0] = 0x60;
        v6[8..24].copy_from_slice(&V6.octets());
        arrives(&kernel, &v6);
        tun.attach(device, V4, V6, &tunnel).unwrap();
        until(|| tunnel.packets().len() == 251).await;
        let mut expected: Vec<_> = (0..250).map(|number| packet(V4, number)).collect();
        expected.push(v6);
        assert_eq!(tunnel.packets(), expected);
        assert_eq!(tunnel.sizes(), [100, 100, 51]);
        assert_eq!(bridge.foreign.load(Ordering::Relaxed), 31);

        // A device that was empty wakes the reader again.
        arrives(&kernel, &packet(V4, 999));
        until(|| tunnel.packets().last() == Some(&packet(V4, 999))).await;
        let ((), lines) = log_of(|| tun.detach());
        assert_eq!(lines[0].text, "dropped packets foreign=31 unwritten=0");
    }

    /// One thread for all tasks, as the one worker of the daemon.
    #[tokio::test]
    async fn after_each_full_batch_the_other_tasks_run_also_if_the_filter_drops_all() {
        let (bridge, mut tun, _events) = data_path();
        let ((device, kernel), tunnel) = (pair(), Batches::default());
        for number in 0..500 {
            arrives(&kernel, &packet(if number < 250 { V4 } else { FOREIGN }, number));
        }
        tun.attach(device, V4, V6, &tunnel).unwrap();
        let mut last = 0;
        while last < 500 {
            task::yield_now().await;
            let read = tunnel.packets().len() + usize::try_from(bridge.foreign.load(Ordering::Relaxed)).unwrap();
            assert!(read - last <= BATCH, "{last} to {read}");
            last = read;
        }
        assert_eq!(tunnel.sizes(), [100, 100, 50]);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn without_a_sender_the_packets_go_away_and_the_next_tunnel_gets_only_new_ones() {
        let (bridge, mut tun, _events) = data_path();
        let ((device, kernel), [old, new]) = (pair(), [Batches::default(), Batches::default()]);
        tun.attach(device, V4, V6, &old).unwrap();
        arrives(&kernel, &packet(V4, 1));
        until(|| old.packets().len() == 1).await;

        tun.set_sender(None);
        for number in 2..200 {
            arrives(&kernel, &packet(V4, number));
        }
        // The worker still reads the device, so no packet waits for the new tunnel. The foreign one is the last one.
        arrives(&kernel, &packet(FOREIGN, 0));
        until(|| bridge.foreign.load(Ordering::Relaxed) == 1).await;
        assert!(tun.alive());

        tun.set_sender(Some(&new));
        arrives(&kernel, &packet(V4, 200));
        until(|| !new.packets().is_empty()).await;
        assert_eq!((old.packets().len(), new.packets()), (1, vec![packet(V4, 200)]));
        tun.detach();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn the_packets_wait_in_the_device_until_the_tunnel_has_room() {
        let (_bridge, mut tun, _events) = data_path();
        let ((device, kernel), tunnel) = (pair(), Batches::default());
        tunnel.set_room(Some(0));
        tun.attach(device, V4, V6, &tunnel).unwrap();
        for number in 0..50 {
            arrives(&kernel, &packet(V4, number));
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert!(tunnel.sizes().is_empty() && tun.alive());

        // Each read has 26 bytes, so the third one takes the last room.
        tunnel.set_room(Some(60));
        until(|| tunnel.packets().len() == 50).await;
        assert_eq!(tunnel.packets(), (0..50).map(|number| packet(V4, number)).collect::<Vec<_>>());
        assert!(tunnel.sizes().iter().all(|size| *size <= 3), "{:?}", tunnel.sizes());
        tun.detach();
    }

    /// One thread and a paused clock, so the time of each look is exact.
    #[tokio::test(start_paused = true)]
    async fn after_8_looks_without_room_the_reader_looks_each_4_ms_and_new_room_starts_the_short_waits_again() {
        let (_bridge, mut tun, _events) = data_path();
        let ((device, kernel), tunnel) = (pair(), Batches::default());
        tunnel.set_room(Some(0));
        tun.attach(device, V4, V6, &tunnel).unwrap();
        for round in 0..2 {
            arrives(&kernel, &packet(V4, round));
            sleep(Duration::from_millis(1008)).await;
            let waits = tunnel.waits();
            assert_eq!(waits[..8], [1; 8]);
            assert!(waits[8..].iter().all(|wait| *wait == 4) && (249..=251).contains(&waits[8..].len()), "{waits:?}");
            assert_eq!(tunnel.packets().len(), usize::from(round), "the packet waits in the device");

            // The reader finds the room in one long wait.
            tunnel.set_room(Some(26));
            sleep(SLOW_ROOM_CHECK).await;
            assert_eq!(tunnel.packets().last(), Some(&packet(V4, round)));
            tunnel.set_room(Some(0));
            tunnel.waits();
        }
        // After a short time without room, it finds the room in one short wait.
        arrives(&kernel, &packet(V4, 2));
        sleep(ROOM_CHECK * 5).await;
        tunnel.set_room(Some(26));
        sleep(ROOM_CHECK).await;
        assert_eq!(tunnel.packets(), [packet(V4, 0), packet(V4, 1), packet(V4, 2)]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_batch_that_took_the_last_packet_stops_the_timer_and_the_next_packet_wakes_the_reader() {
        #[derive(Clone)]
        struct One(Batches);

        impl Packets for One {
            fn room(&self) -> usize {
                self.0.room()
            }

            fn send<'a>(&self, packets: impl Iterator<Item = &'a [u8]>) {
                self.0.set_room(Some(0));
                self.0.send(packets);
            }
        }

        let (events, _received) = mpsc::unbounded_channel();
        let (_bridge, mut tun) = Bridge::new(events);
        let ((device, kernel), tunnel) = (pair(), Batches::default());
        tunnel.set_room(Some(26));
        tun.attach(device, V4, V6, &One(tunnel.clone())).unwrap();
        arrives(&kernel, &packet(V4, 1));
        // The last packet took all the room. There was no read that could clear readiness.
        sleep(Duration::from_millis(50)).await;
        assert_eq!(tunnel.packets(), [packet(V4, 1)]);
        tunnel.waits();
        sleep(Duration::from_secs(2)).await;
        assert!(lock(&tunnel.2).is_empty());
        arrives(&kernel, &packet(V4, 2));
        sleep(Duration::from_millis(50)).await;
        assert!(tunnel.waits().len() > 8);
        assert_eq!(tunnel.packets(), [packet(V4, 1)]);
        tunnel.set_room(Some(26));
        sleep(SLOW_ROOM_CHECK).await;
        assert_eq!(tunnel.packets(), [packet(V4, 1), packet(V4, 2)]);
    }

    /// The limit after a period of 100 ms in which the tunnel took `packets`.
    fn limit_after(packets: usize, full: bool) -> Option<u32> {
        let start = Instant::now();
        let mut pending = Pending::new(start);
        assert_eq!(pending.batch(packets / 2, full, start + PENDING_PERIOD / 2), None, "the period has not ended");
        pending.batch(packets - packets / 2, false, start + PENDING_PERIOD)
    }

    #[test]
    fn a_full_tunnel_gets_the_limit_of_waiting_packets_that_it_takes_in_2_ms() {
        // Full-size packets at 10, 50 and 300 Mbit/s. One packet is the least that the kernel takes.
        for (packets, limit) in [(97, 2), (488, 10), (2930, 59), (1, 1), (0, 1)] {
            assert_eq!(limit_after(packets, true), Some(limit), "{packets}");
        }
        // From about 330 Mbit/s it is the largest limit, which the device has from its start: no call.
        assert_eq!(limit_after(3200, true), None);
        assert_eq!(limit_after(100_000, true), None);
        // A tunnel with room keeps the largest limit at each rate.
        for packets in [0, 97, 3200] {
            assert_eq!(limit_after(packets, false), None, "{packets}");
        }
    }

    #[test]
    fn the_limit_follows_the_tunnel_and_a_period_with_a_pause_does_not_count() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut pending = Pending::new(start);
        assert_eq!(pending.batch(488, true, at(100)), Some(10));
        // The same rate again: no new call.
        assert_eq!(pending.batch(488, true, at(200)), None);
        // The tunnel has room again.
        assert_eq!(pending.batch(488, false, at(300)), Some(MAX_PENDING));
        assert_eq!(pending.batch(488, false, at(400)), None);
        // After a pause, the first packets start a new period. Its rate is 20 packets in 100 ms, not 21 in 5 s.
        assert_eq!(pending.batch(1, true, at(5400)), None);
        assert_eq!(pending.batch(10, false, at(5450)), None);
        assert_eq!(pending.batch(10, false, at(5500)), Some(1));
    }

    /// A pair of sockets refuses the option of the device, so the line of the log shows the call. One thread for all tasks:
    /// `log_of` sees the events of the reader.
    #[test]
    fn only_a_tunnel_that_is_full_changes_the_limit_and_a_refused_limit_stops_nothing() {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let traffic = |room: Option<usize>| async move {
            let (_bridge, mut tun, _events) = data_path();
            let ((device, kernel), tunnel) = (pair(), Batches::default());
            tun.attach(device, V4, V6, &tunnel).unwrap();
            // 3 periods. With `room`, the tunnel is full between two packets.
            for number in 0..60 {
                tunnel.set_room(room);
                arrives(&kernel, &packet(V4, number));
                until(|| tunnel.packets().len() == usize::from(number) + 1).await;
                tunnel.set_room(room.map(|_| 0));
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            assert!(tun.alive());
            assert_eq!(tunnel.packets(), (0..60).map(|number| packet(V4, number)).collect::<Vec<_>>());
        };
        let ((), lines) = log_of(|| runtime.block_on(traffic(None)));
        assert_eq!(lines.len(), 0, "{:?}", lines.iter().map(|line| &line.text).collect::<Vec<_>>());
        let ((), lines) = log_of(|| runtime.block_on(traffic(Some(26))));
        assert_eq!(lines.iter().map(|line| line.step.as_deref()).collect::<Vec<_>>(), [Some("UTUN_OPT_MAX_PENDING_PACKETS")]);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn a_full_tunnel_that_ends_or_changes_does_not_stop_the_reader() {
        let (bridge, mut tun, _events) = data_path();
        let ((device, kernel), [full, new]) = (pair(), [Batches::default(), Batches::default()]);
        full.set_room(Some(0));
        tun.attach(device, V4, V6, &full).unwrap();
        arrives(&kernel, &packet(V4, 1));
        // The next tunnel gets the packet that waited.
        tokio::time::sleep(Duration::from_millis(10)).await;
        tun.set_sender(Some(&new));
        until(|| new.packets() == [packet(V4, 1)]).await;

        // Without a tunnel the packets go away. The foreign one is the last one.
        tun.set_sender(Some(&full));
        arrives(&kernel, &packet(V4, 2));
        arrives(&kernel, &packet(FOREIGN, 0));
        tokio::time::sleep(Duration::from_millis(10)).await;
        assert_eq!(bridge.foreign.load(Ordering::Relaxed), 0);
        tun.set_sender(None);
        until(|| bridge.foreign.load(Ordering::Relaxed) == 1).await;

        // A reader that waits ends with the device.
        tun.set_sender(Some(&full));
        arrives(&kernel, &packet(V4, 3));
        tokio::time::sleep(Duration::from_millis(10)).await;
        let device = descriptor(&bridge);
        tun.detach();
        assert_eq!((device.strong_count(), full.sizes().len(), new.sizes().len()), (0, 0, 1));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn an_end_of_the_device_ends_the_reader_and_then_sends_one_event() {
        let (bridge, mut tun, mut events) = data_path();
        assert!(!tun.alive());
        let ((device, kernel), tunnel) = (pair(), Batches::default());
        tun.attach(device, V4, V6, &tunnel).unwrap();
        assert!(tun.alive());
        // The packets before the end still go into the tunnel.
        arrives(&kernel, &packet(V4, 7));
        kernel.send(&[]).unwrap();
        assert!(matches!(events.recv().await, Some(Event::ReaderEnded)));
        assert!(!tun.alive());
        assert_eq!(tunnel.packets(), [packet(V4, 7)]);
        // The writer still has the device until `Machine` replaces it.
        let device = descriptor(&bridge);
        assert_eq!(device.strong_count(), 1);
        tun.detach();
        assert_eq!(device.strong_count(), 0);

        let (device, _kernel) = pair();
        tun.attach(device, V4, V6, &tunnel).unwrap();
        assert!(tun.alive() && events.try_recv().is_err());
        tun.detach();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn after_a_detach_no_copy_of_the_descriptor_is_open_and_no_event_comes() {
        let (bridge, mut tun, mut events) = data_path();
        tun.detach();
        for round in 0..200 {
            let ((device, kernel), tunnel) = (pair(), Batches::default());
            tun.attach(device, V4, V6, &tunnel).unwrap();
            for number in 0..round {
                arrives(&kernel, &packet(V4, number));
            }
            let writer = bridge.clone();
            let writes = tokio::spawn(async move { writer.write((0..50).map(|number| packet(FOREIGN, number).into())) });
            let device = descriptor(&bridge);
            tun.detach();
            assert_eq!(device.strong_count(), 0, "{round}");
            assert!(!tun.alive() && lock(&bridge.sender).is_none());
            writes.await.unwrap();
        }
        assert!(events.try_recv().is_err());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn a_device_that_cannot_be_watched_gives_an_error_and_stays_nowhere() {
        let (bridge, mut tun, _events) = data_path();
        assert!(tun.attach(File::open("/dev/null").unwrap().into(), V4, V6, &Batches::default()).is_err());
        assert!(!tun.alive() && lock(&bridge.device).is_none() && lock(&bridge.sender).is_none());
    }

    /// The real type of the daemon.
    fn os() -> (Arc<Bridge>, Tun, mpsc::UnboundedReceiver<Event<QuicWgConnPacketSender>>) {
        let (events, received): (Events, _) = mpsc::unbounded_channel();
        let (bridge, tun) = Bridge::new(events);
        (bridge, tun, received)
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn a_batch_of_the_core_goes_to_the_device_in_order_and_an_error_drops_one_packet() {
        let (bridge, mut tun, _events) = os();
        let batch = || (0..3).map(|number| Bytes::from(packet(FOREIGN, number))).collect::<Vec<_>>();
        // Without a device all packets go away.
        let mut packets = batch();
        bridge.packets_for_os(&mut packets);
        assert!(packets.is_empty());

        let (device, kernel) = pair();
        tun.attach(device, V4, V6, &QuicWgConnPacketSender::new(None)).unwrap();
        let mut packets = batch();
        packets.insert(1, Bytes::from_static(&[0; 20]));
        packets.insert(2, Bytes::from_static(&[0; 20]));
        let capacity = packets.capacity();
        let ((), lines) = log_of(|| bridge.packets_for_os(&mut packets));
        // The list stays with the core, so there is no new allocation for each batch.
        assert_eq!((packets.len(), packets.capacity()), (0, capacity));
        bridge.packet_for_os(packet(FOREIGN, 3).into());
        for number in 0..4 {
            let mut received = [0; 100];
            let count = kernel.recv(&mut received).unwrap();
            assert_eq!(received[..count], [&[0, 0, 0, 2], packet(FOREIGN, number).as_slice()].concat());
        }
        assert_eq!(lines.iter().map(|line| line.step.as_deref()).collect::<Vec<_>>(), [Some("write to the utun")]);
        let ((), lines) = log_of(|| tun.detach());
        assert_eq!(lines[0].text, "dropped packets foreign=0 unwritten=2");
    }

    #[tokio::test]
    async fn the_core_waits_for_the_answer_of_control_and_a_dropped_one_is_an_error() {
        let (bridge, _tun, mut events) = os();
        let config = OsNetworkConfig::dummy(DnsContentBlock::default(), false);
        for answer in [Some(Ok(())), Some(Err(())), None] {
            let waits = {
                let (bridge, config) = (bridge.clone(), config.clone());
                tokio::spawn(async move { bridge.set_os_network_config(config, QuicWgConnPacketSender::new(None)).await })
            };
            let Some(Event::Config(sent, _, reply)) = events.recv().await else { panic!("no config") };
            assert_eq!(sent, config);
            task::yield_now().await;
            assert!(!waits.is_finished());
            if let Some(answer) = answer {
                reply.send(answer).unwrap();
            } else {
                drop(reply);
            }
            assert_eq!(waits.await.unwrap(), answer.unwrap_or(Err(())));
        }
        // The core can never open the lock, and it does not wait for a daemon that ends.
        assert_eq!(bridge.unset_os_network_config().await, Ok(()));
        assert!(events.try_recv().is_err());
        drop(events);
        assert_eq!(bridge.set_os_network_config(config, QuicWgConnPacketSender::new(None)).await, Err(()));
    }
}
