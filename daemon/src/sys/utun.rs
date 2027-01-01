//! The utun device (DESIGN §5.4).

use super::{Error, INET, INET6, TunConfig, UtunName, size};
use std::{
    ffi::{CStr, c_char, c_int, c_ulong},
    io,
    marker::PhantomData,
    mem::offset_of,
    net::{Ipv4Addr, Ipv6Addr},
    os::fd::{AsFd, AsRawFd, BorrowedFd, OwnedFd},
    ptr,
};

/// How many packets can wait for the reader (`net/if_utun.h`). [P1]
const UTUN_OPT_MAX_PENDING_PACKETS: c_int = 16;
/// The most packets that wait for the reader, and the value after `open`. 64 packets are far below the 512 KiB of the socket:
/// a full socket drops packets, but this limit only pauses the queue (PF-13).
pub const MAX_PENDING: u32 = 64;
/// The family header before each packet.
const HEADER: usize = 4;

/// The number of an `ioctl` with the type of its argument. So the compiler refuses a number with another struct.
struct Request<T>(c_ulong, PhantomData<T>);

const CTLIOCGINFO: Request<libc::ctl_info> = Request(libc::CTLIOCGINFO, PhantomData);
const SIOCSIFMTU: Request<libc::ifreq> = Request(0x8020_6934, PhantomData);
const SIOCAIFADDR: Request<libc::ifaliasreq> = Request(0x8040_691a, PhantomData);
const SIOCAIFADDR_IN6: Request<In6AliasReq> = Request(0x8080_691a, PhantomData);
const IN6_IFF_NODAD: c_int = 0x20;

// The family in the size that a socket address needs.
const SYSTEM: u8 = 32;
const SYS_CONTROL: u16 = 2;

/// `in6_aliasreq` of `netinet6/in6_var.h`.
#[repr(C)]
struct In6AliasReq {
    name: [c_char; libc::IFNAMSIZ],
    addr: libc::sockaddr_in6,
    dstaddr: libc::sockaddr_in6,
    prefixmask: libc::sockaddr_in6,
    flags: c_int,
    lifetime: libc::in6_addrlifetime,
}

// The directions in `sys/ioccom.h`. With `_IOWR`, the kernel also writes to the argument.
const IOW: c_ulong = 0x8000_0000;
const IOWR: c_ulong = 0xc000_0000;

/// Is it the number that a macro of `sys/ioccom.h` makes: the direction, the size of the argument, a letter and a number?
const fn is_number<T>(request: &Request<T>, direction: c_ulong, letter: u8, number: c_ulong) -> bool {
    request.0 == direction | (size_of::<T>() as c_ulong & 0x1fff) << 16 | (letter as c_ulong) << 8 | number
}

// The sizes, offsets and numbers that a C program printed with SDK 27.3. `xpc_shim.c` checks them too (DESIGN §5.1).
const _: () = {
    assert!(size_of::<In6AliasReq>() == 128 && size_of::<libc::in6_addrlifetime>() == 24);
    assert!(offset_of!(In6AliasReq, addr) == 16 && offset_of!(In6AliasReq, dstaddr) == 44);
    assert!(offset_of!(In6AliasReq, prefixmask) == 72 && offset_of!(In6AliasReq, flags) == 100);
    assert!(offset_of!(In6AliasReq, lifetime) == 104 && offset_of!(libc::in6_addrlifetime, ia6t_vltime) == 16);
    assert!(size_of::<libc::ifreq>() == 32 && offset_of!(libc::ifreq, ifr_ifru) == 16 && libc::IFNAMSIZ == 16);
    assert!(size_of::<libc::ifaliasreq>() == 64 && offset_of!(libc::ifaliasreq, ifra_mask) == 48);
    assert!(size_of::<libc::ctl_info>() == 100 && offset_of!(libc::ctl_info, ctl_name) == 4);
    assert!(size_of::<libc::sockaddr_ctl>() == 32 && offset_of!(libc::sockaddr_ctl, sc_unit) == 8);
    assert!(size_of::<libc::sockaddr>() == 16 && size_of::<libc::sockaddr_in6>() == 28);
    assert!(is_number(&SIOCSIFMTU, IOW, b'i', 52) && is_number(&SIOCAIFADDR, IOW, b'i', 26));
    assert!(is_number(&SIOCAIFADDR_IN6, IOW, b'i', 26) && is_number(&CTLIOCGINFO, IOWR, b'N', 3));
    assert!(SYSTEM as c_int == libc::AF_SYSTEM && SYS_CONTROL as c_int == libc::AF_SYS_CONTROL);
};

/// An open device. The drop closes the descriptor.
#[derive(Debug)]
pub struct Device {
    pub name: UtunName,
    /// From `if_nametoindex`, for the routes.
    pub index: u32,
    /// The control socket: `FD_CLOEXEC` and `O_NONBLOCK`.
    pub fd: OwnedFd,
}

/// The five steps "Open" of DESIGN §5.4. Needs root. The device has no address after it.
pub fn open() -> Result<Device, Error> {
    let (fd, id) = control()?;
    // With unit 0 the kernel gives a free number.
    let address = libc::sockaddr_ctl { sc_len: 32, sc_family: SYSTEM, ss_sysaddr: SYS_CONTROL, sc_id: id, sc_unit: 0, sc_reserved: [0; 5] };
    // SAFETY: the pointer and the size are of one valid `sockaddr_ctl`, which lives during the call.
    check(unsafe { libc::connect(fd.as_raw_fd(), (&raw const address).cast(), size(&address)) }, "connect of the utun")?;

    let mut text = [0_u8; libc::IFNAMSIZ];
    let mut length = size(&text);
    // SAFETY: the kernel writes at most `length` bytes, the size of `text`. Both live during the call.
    let result = unsafe {
        libc::getsockopt(fd.as_raw_fd(), libc::SYSPROTO_CONTROL, libc::UTUN_OPT_IFNAME, text.as_mut_ptr().cast(), &raw mut length)
    };
    check(result, "UTUN_OPT_IFNAME")?;
    let text = CStr::from_bytes_until_nul(&text).unwrap_or_default();
    let name = text.to_str().ok().and_then(UtunName::parse).ok_or(Error::new("name of the utun", 0))?;
    // SAFETY: `text` is a C string, and it lives during the call.
    let index = unsafe { libc::if_nametoindex(text.as_ptr()) };
    if index == 0 {
        return Err(Error::last("index of the utun"));
    }

    // After `connect`, because the bind in it sets the value to 1.
    set_pending(fd.as_fd(), MAX_PENDING).map_err(|error| Error::io("UTUN_OPT_MAX_PENDING_PACKETS", &error))?;
    Ok(Device { name, index, fd })
}

/// Sets how many packets can wait for the reader in the socket of the device: 1 or more. The next ones wait in the queue of the
/// interface, which has a line for each flow. The kernel takes a new value at each time, and the call needs no root
/// (`utun_ctl_setopt` of XNU). It does not wait.
pub fn set_pending(device: BorrowedFd<'_>, packets: u32) -> io::Result<()> {
    // SAFETY: the pointer and the size are of `packets`, which lives during the call.
    let result = unsafe {
        let value = (&raw const packets).cast();
        libc::setsockopt(device.as_raw_fd(), libc::SYSPROTO_CONTROL, UTUN_OPT_MAX_PENDING_PACKETS, value, size(&packets))
    };
    if result < 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

/// All `utun` devices of the Mac, sorted. An error gives an empty list. It needs no root.
pub fn list() -> Vec<UtunName> {
    // SAFETY: the call has no argument. The result is null or a list that ends with an entry without a name.
    let list = unsafe { libc::if_nameindex() };
    let (mut names, mut next) = (Vec::new(), list);
    // SAFETY: `next` is null or an entry of the list, which stays valid until `if_freenameindex`.
    while let Some(entry) = unsafe { next.as_ref() }.filter(|entry| !entry.if_name.is_null()) {
        // SAFETY: the name is a C string of the list.
        names.extend(unsafe { CStr::from_ptr(entry.if_name) }.to_str().ok().and_then(UtunName::parse));
        // SAFETY: the last entry has no name, so there is one more entry after this one.
        next = unsafe { next.add(1) };
    }
    if !list.is_null() {
        // SAFETY: the list is from `if_nameindex`, and nobody uses it after this line.
        unsafe { libc::if_freenameindex(list) };
    }
    names.sort_unstable();
    names
}

/// Steps 1 and 2 of "Open": the control socket and the ID of the utun control. They make no device and need no root.
fn control() -> Result<(OwnedFd, u32), Error> {
    let fd = socket(libc::AF_SYSTEM, libc::SYSPROTO_CONTROL)?;
    // SAFETY: the call takes a number. A new socket has no other flag that this can clear.
    check(unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_SETFL, libc::O_NONBLOCK) }, "O_NONBLOCK")?;
    let mut info = libc::ctl_info { ctl_id: 0, ctl_name: c_name("com.apple.net.utun_control") };
    // SAFETY: the request reads and writes one `ctl_info`.
    unsafe { ioctl(&fd, CTLIOCGINFO, &mut info, "CTLIOCGINFO") }?;
    Ok((fd, info.ctl_id))
}

/// Sets the MTU and both addresses, one time for each device (DESIGN §5.4). Needs root.
pub fn configure(device: &Device, config: &TunConfig) -> Result<(), Error> {
    let name = c_name(&device.name.to_string());
    let v4 = socket(libc::AF_INET, 0)?;
    let ifr_ifru = libc::__c_anonymous_ifr_ifru { ifru_mtu: config.mtu.into() };
    // SAFETY: the request reads one `ifreq`, and of its union only the MTU.
    unsafe { ioctl(&v4, SIOCSIFMTU, &mut libc::ifreq { ifr_name: name, ifr_ifru }, "SIOCSIFMTU") }?;
    // SAFETY: the request reads one `ifaliasreq`.
    unsafe { ioctl(&v4, SIOCAIFADDR, &mut alias_v4(name, config.v4), "SIOCAIFADDR") }?;
    let v6 = socket(libc::AF_INET6, 0)?;
    // SAFETY: the request reads one `in6_aliasreq`, and `In6AliasReq` has its layout.
    unsafe { ioctl(&v6, SIOCAIFADDR_IN6, &mut alias_v6(name, config.v6, config.v6_prefix), "SIOCAIFADDR_IN6") }
}

/// The destination is the own address, and the mask is /32.
fn alias_v4(name: [c_char; libc::IFNAMSIZ], address: Ipv4Addr) -> libc::ifaliasreq {
    let sockaddr = |address: Ipv4Addr| {
        let [a, b, c, d] = address.octets().map(u8::cast_signed);
        // A `sockaddr_in`: the port, then the address.
        libc::sockaddr { sa_len: 16, sa_family: INET, sa_data: [0, 0, a, b, c, d, 0, 0, 0, 0, 0, 0, 0, 0] }
    };
    let mut request = libc::ifaliasreq::default();
    request.ifra_name = name;
    request.ifra_addr = sockaddr(address);
    request.ifra_broadaddr = sockaddr(address);
    request.ifra_mask = sockaddr(Ipv4Addr::BROADCAST);
    request
}

/// Without a duplicate address check (`NODAD`), and it never expires. An empty `dstaddr` means: no destination.
fn alias_v6(name: [c_char; libc::IFNAMSIZ], address: Ipv6Addr, prefix: u8) -> In6AliasReq {
    let sockaddr = |sin6_len, sin6_family, address: Ipv6Addr| libc::sockaddr_in6 {
        sin6_len,
        sin6_family,
        sin6_port: 0,
        sin6_flowinfo: 0,
        sin6_addr: libc::in6_addr { s6_addr: address.octets() },
        sin6_scope_id: 0,
    };
    // A shift of 128 is the prefix 0.
    let mask = u128::MAX.checked_shl(128_u32.saturating_sub(prefix.into())).unwrap_or(0);
    In6AliasReq {
        name,
        addr: sockaddr(28, INET6, address),
        dstaddr: sockaddr(0, 0, Ipv6Addr::UNSPECIFIED),
        prefixmask: sockaddr(28, INET6, mask.into()),
        flags: IN6_IFF_NODAD,
        lifetime: libc::in6_addrlifetime { ia6t_expire: 0, ia6t_preferred: 0, ia6t_vltime: u32::MAX, ia6t_pltime: u32::MAX },
    }
}

/// The 4 bytes before a packet: `00 00 00 02` or `00 00 00 1e`, from the first 4 bits. `None` for each other packet.
fn header(packet: &[u8]) -> Option<[u8; HEADER]> {
    match packet.first()? >> 4 {
        4 => Some([0, 0, 0, INET]),
        6 => Some([0, 0, 0, INET6]),
        _ => None,
    }
}

/// The source filter: true if the source is the tunnel address (DESIGN §5.4). A short packet or another version is false.
pub fn keep(packet: &[u8], v4: Ipv4Addr, v6: Ipv6Addr) -> bool {
    match packet.first().map(|byte| byte >> 4) {
        Some(4) => packet.get(12..16).is_some_and(|source| source == v4.octets()),
        Some(6) => packet.get(8..24).is_some_and(|source| source == v6.octets()),
        _ => false,
    }
}

/// What a read gives. Only an `Err` ends the reader (DESIGN §5.4).
#[derive(Debug, PartialEq, Eq)]
pub enum Read<'a> {
    /// One packet without its header. In the buffer it starts at byte 4.
    Packet(&'a [u8]),
    /// `EAGAIN`: the device has no packet. Clear the readiness and wait.
    Empty,
    /// `EINTR` or `ENOBUFS`: packets can still wait. Read again, and do not clear the readiness: with a full queue the
    /// kernel sends no new event.
    Again,
}

/// Reads one packet with its header into `buffer`. It does not wait. The buffer needs the MTU and 4 bytes: the kernel cuts
/// a longer packet. A read of 0 bytes is `UnexpectedEof`.
pub fn read<'a>(device: BorrowedFd<'_>, buffer: &'a mut [u8]) -> io::Result<Read<'a>> {
    // SAFETY: the kernel writes at most `buffer.len()` bytes, and nobody else uses `buffer` during the call.
    let count = unsafe { libc::read(device.as_raw_fd(), buffer.as_mut_ptr().cast(), buffer.len()) };
    match usize::try_from(count) {
        Ok(0) => Err(io::ErrorKind::UnexpectedEof.into()),
        Ok(count) => Ok(Read::Packet(buffer.get(HEADER..count).unwrap_or_default())),
        Err(_) => no_packet(io::Error::last_os_error()),
    }
}

/// Only a read that would block lets the reader clear its readiness. A packet, even an empty one, stays in the socket.
/// If the device refuses the check, the reader keeps its timer.
pub fn would_block(device: BorrowedFd<'_>) -> bool {
    let mut byte = 0_u8;
    // SAFETY: the kernel writes at most one byte to the variable during the call. The socket is nonblocking.
    let count = unsafe { libc::recv(device.as_raw_fd(), (&raw mut byte).cast(), 1, libc::MSG_PEEK) };
    count < 0 && io::Error::last_os_error().kind() == io::ErrorKind::WouldBlock
}

/// The errors that do not end the reader.
fn no_packet(error: io::Error) -> io::Result<Read<'static>> {
    match error.raw_os_error() {
        Some(libc::EAGAIN) => Ok(Read::Empty),
        Some(libc::EINTR | libc::ENOBUFS) => Ok(Read::Again),
        _ => Err(error),
    }
}

/// Writes one packet with its header in one `writev`. It does not wait.
pub fn write(device: BorrowedFd<'_>, packet: &[u8]) -> io::Result<()> {
    let header = header(packet).ok_or(io::ErrorKind::InvalidInput)?;
    let parts = [&header, packet].map(|part| libc::iovec { iov_base: part.as_ptr().cast_mut().cast(), iov_len: part.len() });
    // SAFETY: both parts are valid for their length during the call, and `writev` only reads them. The socket is a datagram
    // socket, so it takes all bytes or none.
    if unsafe { libc::writev(device.as_raw_fd(), parts.as_ptr(), 2) } < 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

/// A datagram socket.
fn socket(domain: c_int, protocol: c_int) -> Result<OwnedFd, Error> {
    super::socket(domain, libc::SOCK_DGRAM, protocol).map_err(|error| Error::io("socket", &error))
}

/// # Safety
/// `request` reads and writes at most one `T`.
unsafe fn ioctl<T>(fd: &OwnedFd, request: Request<T>, argument: &mut T, step: &'static str) -> Result<(), Error> {
    // SAFETY: the pointer is valid for one `T`, and the caller promises that the kernel uses no more.
    check(unsafe { libc::ioctl(fd.as_raw_fd(), request.0, ptr::from_mut(argument)) }, step)
}

/// Call it directly after the system call, because it reads `errno`.
fn check(result: c_int, step: &'static str) -> Result<(), Error> {
    super::check(result).map(drop).map_err(|error| Error::io(step, &error))
}

/// The text with zeros after it. Both callers have a text that is shorter than `N`.
fn c_name<const N: usize>(text: &str) -> [c_char; N] {
    let mut name = [0; N];
    for (to, from) in name.iter_mut().zip(text.bytes()) {
        *to = from.cast_signed();
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{mem, os::unix::net::UnixDatagram, thread, time::Duration};

    const V4: Ipv4Addr = Ipv4Addr::new(10, 75, 76, 77);
    const V6: Ipv6Addr = Ipv6Addr::new(0xfc00, 0xbbbb, 0xbbbb, 0xbb01, 0, 0, 0xc, 0x4c4d);

    #[test]
    fn the_check_keeps_each_datagram_and_only_an_empty_queue_would_block() {
        let (device, kernel) = UnixDatagram::pair().unwrap();
        device.set_nonblocking(true).unwrap();
        assert!(would_block(device.as_fd()));
        kernel.send(&[7; 1424]).unwrap();
        kernel.send(&[]).unwrap();
        let mut data = [0; 1424];
        for size in [1424, 0] {
            assert!(!would_block(device.as_fd()));
            assert_eq!(device.recv(&mut data).unwrap(), size);
            assert_eq!(data, [7; 1424]);
        }
        assert!(would_block(device.as_fd()));
    }

    /// A packet that is only an IP header.
    fn packet_v4(source: Ipv4Addr) -> Vec<u8> {
        let mut packet = vec![0; 20];
        packet[0] = 0x45;
        packet[12..16].copy_from_slice(&source.octets());
        packet[16..20].copy_from_slice(&[192, 0, 2, 1]);
        packet
    }

    fn packet_v6(source: Ipv6Addr) -> Vec<u8> {
        let mut packet = vec![0; 40];
        packet[0] = 0x60;
        packet[8..24].copy_from_slice(&source.octets());
        packet[24..40].copy_from_slice(&super::super::TEST_V6.octets());
        packet
    }

    /// A pair of datagram sockets in place of the device and the kernel.
    fn pair() -> (UnixDatagram, UnixDatagram) {
        let (device, kernel) = UnixDatagram::pair().unwrap();
        device.set_nonblocking(true).unwrap();
        (device, kernel)
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    #[test]
    fn the_layouts_and_numbers_are_those_of_the_sdk() {
        let table = [
            ("sizeof(in6_aliasreq)", size_of::<In6AliasReq>(), 128),
            ("in6_aliasreq.ifra_addr", offset_of!(In6AliasReq, addr), 16),
            ("in6_aliasreq.ifra_dstaddr", offset_of!(In6AliasReq, dstaddr), 44),
            ("in6_aliasreq.ifra_prefixmask", offset_of!(In6AliasReq, prefixmask), 72),
            ("in6_aliasreq.ifra_flags", offset_of!(In6AliasReq, flags), 100),
            ("in6_aliasreq.ifra_lifetime", offset_of!(In6AliasReq, lifetime), 104),
            ("sizeof(ifreq)", size_of::<libc::ifreq>(), 32),
            ("sizeof(ifaliasreq)", size_of::<libc::ifaliasreq>(), 64),
            ("sizeof(ctl_info)", size_of::<libc::ctl_info>(), 100),
            ("sizeof(sockaddr_ctl)", size_of::<libc::sockaddr_ctl>(), 32),
            ("SIOCSIFMTU", SIOCSIFMTU.0 as usize, 0x80206934),
            ("SIOCAIFADDR", SIOCAIFADDR.0 as usize, 0x8040691a),
            ("SIOCAIFADDR_IN6", SIOCAIFADDR_IN6.0 as usize, 0x8080691a),
            ("CTLIOCGINFO", CTLIOCGINFO.0 as usize, 0xc0644e03),
            ("UTUN_OPT_IFNAME", libc::UTUN_OPT_IFNAME as usize, 2),
            ("UTUN_OPT_MAX_PENDING_PACKETS", UTUN_OPT_MAX_PENDING_PACKETS as usize, 16),
            ("IN6_IFF_NODAD", IN6_IFF_NODAD as usize, 0x20),
        ];
        for (what, here, sdk) in table {
            println!("{what} = {here} ({here:#x})");
            assert_eq!(here, sdk, "{what}");
        }
    }

    /// The bytes are those that a C program wrote with the structs of SDK 27.3 for the same values.
    #[test]
    fn the_address_requests_have_the_bytes_of_the_sdk_structs() {
        let name = c_name("utun9");
        let head = format!("{}{}", hex(b"utun9"), "00".repeat(11));
        // SAFETY: `ifaliasreq` has 64 bytes without padding.
        let v4: [u8; 64] = unsafe { mem::transmute(alias_v4(name, V4)) };
        let address = "100200000a4b4c4d0000000000000000";
        assert_eq!(hex(&v4), format!("{head}{address}{address}10020000ffffffff0000000000000000"));

        for (prefix, mask) in [
            (0, "00".repeat(16)),
            (64, format!("{}{}", "ff".repeat(8), "00".repeat(8))),
            (125, format!("{}f8", "ff".repeat(15))),
            (128, "ff".repeat(16)),
        ] {
            // SAFETY: `In6AliasReq` has 128 bytes without padding: the asserts above show each offset.
            let v6: [u8; 128] = unsafe { mem::transmute(alias_v6(name, V6, prefix)) };
            let address = "1c1e000000000000fc00bbbbbbbbbb0100000000000c4c4d00000000";
            let tail = format!("20000000{}ffffffffffffffff", "00".repeat(16));
            assert_eq!(hex(&v6), format!("{head}{address}{}1c1e000000000000{mask}00000000{tail}", "00".repeat(28)), "/{prefix}");
        }
    }

    #[test]
    fn the_control_socket_does_not_wait_and_no_child_gets_it() {
        let (fd, id) = control().unwrap();
        assert_ne!(id, 0);
        // SAFETY: the calls take only numbers.
        let (status, descriptor) = unsafe { (libc::fcntl(fd.as_raw_fd(), libc::F_GETFL), libc::fcntl(fd.as_raw_fd(), libc::F_GETFD)) };
        assert_eq!(status & (libc::O_NONBLOCK | libc::O_ACCMODE), libc::O_NONBLOCK | libc::O_RDWR);
        assert_eq!(descriptor, libc::FD_CLOEXEC);
    }

    /// The other way to the same list is `getifaddrs`, which has an entry for each device.
    #[test]
    fn the_list_has_each_utun_of_this_mac_and_no_other_interface() {
        let mut addresses = ptr::null_mut();
        // SAFETY: the function writes one pointer to `addresses`.
        check(unsafe { libc::getifaddrs(&raw mut addresses) }, "getifaddrs").unwrap();
        let (mut names, mut next) = (std::collections::BTreeSet::new(), addresses);
        // SAFETY: `next` is null or an entry of the list, whose name is a C string.
        while let Some(entry) = unsafe { next.as_ref() } {
            // SAFETY: as above.
            names.extend(UtunName::parse(unsafe { CStr::from_ptr(entry.ifa_name) }.to_str().unwrap()));
            next = entry.ifa_next;
        }
        // SAFETY: the list is from `getifaddrs`, and nobody uses it after this line.
        unsafe { libc::freeifaddrs(addresses) };
        assert_eq!(list(), names.into_iter().collect::<Vec<_>>());
    }

    #[test]
    fn the_header_comes_from_the_version_of_the_packet() {
        assert_eq!(header(&packet_v4(V4)), Some([0, 0, 0, 2]));
        assert_eq!(header(&packet_v6(V6)), Some([0, 0, 0, 0x1e]));
        assert_eq!(header(&[]), None);
        for version in (0..16).filter(|version| ![4, 6].contains(version)) {
            assert_eq!(header(&[version << 4 | 5; 40]), None, "{version}");
        }
    }

    #[test]
    fn only_a_packet_with_the_tunnel_address_as_the_source_is_kept() {
        assert!(keep(&packet_v4(V4), V4, V6));
        assert!(keep(&packet_v6(V6), V4, V6));

        assert!(!keep(&packet_v4(Ipv4Addr::new(10, 75, 76, 78)), V4, V6));
        assert!(!keep(&packet_v4(Ipv4Addr::new(198, 51, 100, 7)), V4, V6));
        assert!(!keep(&packet_v6(super::super::TEST_V6), V4, V6));
        // The tunnel address as the destination does not count.
        let mut reply = packet_v4(Ipv4Addr::new(192, 0, 2, 1));
        reply[16..20].copy_from_slice(&V4.octets());
        assert!(!keep(&reply, V4, V6));
    }

    #[test]
    fn a_short_packet_or_another_version_is_not_kept() {
        for length in 0..16 {
            assert!(!keep(&packet_v4(V4)[..length], V4, V6), "{length}");
        }
        for length in 0..24 {
            assert!(!keep(&packet_v6(V6)[..length], V4, V6), "{length}");
        }
        for version in (0..16).filter(|version| ![4, 6].contains(version)) {
            for mut packet in [packet_v4(V4), packet_v6(V6)] {
                packet[0] = version << 4;
                assert!(!keep(&packet, V4, V6), "{version}");
            }
        }
        // The version tells where the source is.
        let mut wrong = packet_v6(V6);
        wrong[0] = 0x45;
        assert!(!keep(&wrong, V4, V6));
    }

    #[test]
    fn a_write_sends_the_header_and_the_packet_as_one_datagram() {
        let (device, kernel) = pair();
        for (packet, family) in [(packet_v4(V4), 2), (packet_v6(V6), 0x1e)] {
            write(device.as_fd(), &packet).unwrap();
            let mut received = [0; 100];
            let count = kernel.recv(&mut received).unwrap();
            assert_eq!(received[..count], [&[0, 0, 0, family], packet.as_slice()].concat());
        }
        assert_eq!(write(device.as_fd(), &[0; 40]).unwrap_err().kind(), io::ErrorKind::InvalidInput);
        assert_eq!(write(device.as_fd(), &[]).unwrap_err().kind(), io::ErrorKind::InvalidInput);
    }

    #[test]
    fn a_read_gives_one_packet_without_the_header_and_then_empty() {
        let (device, kernel) = pair();
        for packet in [packet_v4(V4), packet_v6(V6)] {
            write(kernel.as_fd(), &packet).unwrap();
        }
        // A datagram that ends in the header is an empty packet, and `keep` drops it.
        kernel.send(&[0, 0]).unwrap();
        let mut buffer = [0; 1284];
        assert_eq!(read(device.as_fd(), &mut buffer).unwrap(), Read::Packet(&packet_v4(V4)));
        assert_eq!(read(device.as_fd(), &mut buffer).unwrap(), Read::Packet(&packet_v6(V6)));
        assert_eq!(read(device.as_fd(), &mut buffer).unwrap(), Read::Packet(&[]));
        assert_eq!(read(device.as_fd(), &mut buffer).unwrap(), Read::Empty);
    }

    #[test]
    fn a_read_of_0_bytes_ends_the_reader() {
        let (device, kernel) = pair();
        kernel.send(&[]).unwrap();
        assert_eq!(read(device.as_fd(), &mut [0; 1284]).unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
    }

    #[test]
    fn only_eagain_eintr_and_enobufs_do_not_end_the_reader() {
        let map = |code| no_packet(io::Error::from_raw_os_error(code));
        assert_eq!(map(libc::EAGAIN).unwrap(), Read::Empty);
        assert_eq!(map(libc::EINTR).unwrap(), Read::Again);
        assert_eq!(map(libc::ENOBUFS).unwrap(), Read::Again);
        for code in [libc::EBADF, libc::ENXIO, libc::ENOTCONN, libc::ECONNRESET, libc::EIO] {
            assert_eq!(map(code).unwrap_err().raw_os_error(), Some(code));
        }
    }

    /// The value itself needs a real device, and so root. Here: the call gives the error of the kernel and does not wait.
    #[test]
    fn a_socket_that_is_no_utun_refuses_the_limit_of_waiting_packets() {
        let (device, _kernel) = pair();
        assert!(set_pending(device.as_fd(), MAX_PENDING).unwrap_err().raw_os_error().is_some());
    }

    #[test]
    fn the_drop_of_a_device_closes_its_descriptor() {
        let (socket, kernel) = pair();
        let device = Device { name: UtunName::parse("utun9").unwrap(), index: 1, fd: socket.into() };
        kernel.send(&[0]).unwrap();
        drop(device);
        // A child that another test starts at this moment has a copy of each descriptor until its `exec`. So wait up to 1 s.
        let is_closed = |_| {
            thread::sleep(Duration::from_millis(20));
            // `ENOBUFS`: the other end is open, but nobody reads.
            kernel.send(&[0]).is_err_and(|error| error.raw_os_error() != Some(libc::ENOBUFS))
        };
        assert!((0..50).any(is_closed));
    }
}
