//! Routes to the device, with `PF_ROUTE` messages (DESIGN §5.5).
//!
//! A message is a header and some socket addresses. This file writes and reads them byte by byte, so that a wrong reply
//! never causes a read outside the buffer.

use super::{Destination, Error, sockaddr};
use libc::{c_int, rt_msghdr, sockaddr_dl, sockaddr_in, sockaddr_in6};
use std::{
    io::ErrorKind,
    mem::offset_of,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    os::unix::net::UnixDatagram,
    process,
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};

const HEADER: usize = size_of::<rt_msghdr>();
const INDEX: usize = offset_of!(rt_msghdr, rtm_index);
const FLAGS: usize = offset_of!(rt_msghdr, rtm_flags);
const ADDRESSES: usize = offset_of!(rt_msghdr, rtm_addrs);
const PROCESS: usize = offset_of!(rt_msghdr, rtm_pid);
const NUMBER: usize = offset_of!(rt_msghdr, rtm_seq);
// One byte each in a message, but `c_int` in `libc`.
const VERSION: u8 = 5;
const ADD: u8 = 1;
const DELETE: u8 = 2;
const GET: u8 = 4;
const LINK: u8 = 18;
/// The kernel replies before `send` returns. So after this time the reply is lost: each route socket gets the replies to all
/// programs, and the buffer was full. Then `owner` asks again.
const WAIT: Duration = Duration::from_millis(100);
const TRIES: usize = 5;

// The numbers, sizes and offsets that a C program printed with SDK 27.3. `xpc_shim.c` checks them too (DESIGN §5.1).
const _: () = assert!(VERSION as c_int == libc::RTM_VERSION && ADD as c_int == libc::RTM_ADD && DELETE as c_int == libc::RTM_DELETE);
const _: () = assert!(GET as c_int == libc::RTM_GET && LINK as c_int == libc::AF_LINK);
const _: () = assert!(libc::RTAX_MAX == 8 && HEADER == 92 && offset_of!(rt_msghdr, rtm_type) == 3);
const _: () = assert!(INDEX == 4 && FLAGS == 8 && ADDRESSES == 12 && PROCESS == 16 && NUMBER == 20);
const _: () = assert!(size_of::<sockaddr_dl>() == 20 && offset_of!(sockaddr_dl, sdl_index) == 2);

/// Adds a route to the interface with this index. Needs root. `EEXIST` is an error with this code: ask `owner` who has the
/// route (DESIGN §5.5).
pub fn add(to: Destination, index: u32) -> Result<(), Error> {
    send("route_add", &message(ADD, to, interface(index)?, next())).map(drop)
}

/// Deletes the route with exactly this destination, whoever has it. Needs root. `ESRCH`: there is no such route. Call it only
/// for a route that exists: for a host, the kernel does not compare the netmask, and could take a network with the same
/// address.
pub fn delete(to: Destination) -> Result<(), Error> {
    send("route_delete", &message(DELETE, to, 0, next())).map(drop)
}

/// The index of the interface that has the route. For a host: the best route. For a `/1`: only the exact route. `None`: no
/// route. It needs no root and sends no packet.
pub fn owner(to: Destination) -> Result<Option<u32>, Error> {
    for _ in 0..TRIES {
        if let Some(answer) = ask(to)? {
            return Ok(answer);
        }
    }
    Err(Error::new("RTM_GET reply", libc::ETIMEDOUT))
}

/// One question on a new socket. `None`: the reply is lost. `Some(None)`: no route.
fn ask(to: Destination) -> Result<Option<Option<u32>>, Error> {
    let question = next();
    let socket = match send("RTM_GET", &message(GET, to, 0, question)) {
        Err(error) if error.code == libc::ESRCH => return Ok(Some(None)),
        sent => sent?,
    };
    // Each program can ask, and each socket gets all replies. So other messages can come first.
    let mut buffer = [0; 2048];
    let end = Instant::now() + WAIT;
    while Instant::now() < end {
        let length = match socket.recv(&mut buffer) {
            Err(error) if error.kind() == ErrorKind::WouldBlock => break,
            received => received.map_err(|error| Error::io("RTM_GET reply", &error))?,
        };
        if let Some(answer) = parse(&buffer[..length], to, process::id(), question) {
            return Ok(Some(answer));
        }
    }
    Ok(None)
}

/// The number of a message. The reply has the same number.
fn next() -> u32 {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// An index as it is in a message. 0 means "no interface" there, and the kernel would then choose one.
fn interface(index: u32) -> Result<u16, Error> {
    u16::try_from(index).ok().filter(|index| *index != 0).ok_or(Error::new("interface index", libc::ENXIO))
}

/// Sends a message on a new socket. The kernel does the work during the call, so its error is the result.
fn send(step: &'static str, message: &[u8]) -> Result<UnixDatagram, Error> {
    // `std` has no type for a route socket. This one only sets the time limit, writes, reads and closes here.
    let socket = super::socket(libc::PF_ROUTE, libc::SOCK_RAW, 0).map(UnixDatagram::from);
    let socket = socket.map_err(|error| Error::io("route socket", &error))?;
    socket.set_read_timeout(Some(WAIT)).map_err(|error| Error::io("route socket", &error))?;
    socket.send(message).map_err(|error| Error::io(step, &error))?;
    Ok(socket)
}

/// The bytes of one message. `index` is the interface of a new route, else 0.
fn message(kind: u8, to: Destination, index: u16, number: u32) -> Vec<u8> {
    let (network, netmask) = ((libc::RTA_DST, sockaddr(to.addr(), 0)), (libc::RTA_NETMASK, sockaddr(netmask(to), 0)));
    let (gateway, device) = ((libc::RTA_GATEWAY, link(index)), (libc::RTA_IFP, link(index)));
    let (flags, addresses) = match kind {
        ADD => (route_flags(to), vec![network, gateway, netmask, device]),
        // The kernel looks only at these two, so this deletes the route of each interface.
        DELETE => (route_flags(to), vec![network, netmask]),
        // With a netmask, the kernel looks for the exact route.
        _ => (0, if to.is_host() { vec![network, device] } else { vec![network, netmask, device] }),
    };
    let length = HEADER + addresses.iter().map(|(_, address)| address.len()).sum::<usize>();
    // At most 188 bytes. The kernel refuses a message with a wrong length.
    let mut message = u16::try_from(length).unwrap_or(0).to_ne_bytes().to_vec();
    message.extend([VERSION, kind]);
    message.resize(FLAGS, 0);
    message.extend(flags.to_ne_bytes());
    message.extend(addresses.iter().fold(0, |bits, (bit, _)| bits | bit).to_ne_bytes());
    message.resize(NUMBER, 0); // The kernel writes the process.
    message.extend(number.to_ne_bytes());
    message.resize(HEADER, 0);
    message.extend(addresses.into_iter().flat_map(|(_, address)| address));
    message
}

/// A route to one address must have `RTF_HOST`. `configd` uses it for the routes of a DHCP server. Without the flag, our
/// `/32` is a second route next to a hostile one: there is no `EEXIST`, and the hostile route wins (LK-11).
fn route_flags(to: Destination) -> c_int {
    libc::RTF_UP | libc::RTF_STATIC | if to.is_host() { libc::RTF_HOST } else { libc::RTF_CLONING }
}

/// A `sockaddr_dl` that has only the index of an interface.
fn link(index: u16) -> Vec<u8> {
    [&[20, LINK][..], &index.to_ne_bytes(), &[0; 16]].concat()
}

fn netmask(to: Destination) -> IpAddr {
    let prefix = u32::from(to.prefix());
    match to.addr() {
        IpAddr::V4(_) => Ipv4Addr::from_bits(!u32::MAX.checked_shr(prefix).unwrap_or(0)).into(),
        IpAddr::V6(_) => Ipv6Addr::from_bits(!u128::MAX.checked_shr(prefix).unwrap_or(0)).into(),
    }
}

/// Reads one message of the socket. `None`: it is not a complete reply to our question. `Some(None)`: the kernel gave
/// another route, because there is none with exactly this netmask. It does this if there is a default route.
///
/// The kernel writes the process into each message, so no other program can send a false reply.
fn parse(message: &[u8], to: Destination, process: u32, number: u32) -> Option<Option<u32>> {
    let field = |at: usize| message.get(at..at + 4)?.try_into().ok();
    let [low, high, version, kind] = field(0)?;
    let mut rest = message.get(HEADER..usize::from(u16::from_ne_bytes([low, high])))?;
    let ours = field(PROCESS)? == process.to_ne_bytes() && field(NUMBER)? == number.to_ne_bytes();
    if [version, kind] != [VERSION, GET] || !ours {
        return None;
    }
    let [low, high, ..] = field(INDEX)?;
    let bits = c_int::from_ne_bytes(field(ADDRESSES)?);
    let mut exact = to.is_host();
    for bit in (0..libc::RTAX_MAX).map(|place| 1 << place).filter(|bit| bits & bit != 0) {
        let size = usize::from(*rest.first()?);
        let address = rest.get(..size)?;
        exact |= bit == libc::RTA_NETMASK && is_netmask(address, to);
        // Each address takes a multiple of 4 bytes, and an empty one takes 4.
        rest = rest.get(size.max(1).next_multiple_of(4)..)?;
    }
    Some(exact.then_some(u16::from_ne_bytes([low, high]).into()))
}

/// The kernel cuts the zeros at the end of a netmask, and the bytes before the address have no meaning.
fn is_netmask(found: &[u8], to: Destination) -> bool {
    let start = if to.addr().is_ipv4() { offset_of!(sockaddr_in, sin_addr) } else { offset_of!(sockaddr_in6, sin6_addr) };
    sockaddr(netmask(to), 0).iter().enumerate().skip(start).all(|(at, byte)| found.get(at).unwrap_or(&0) == byte)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys::{TEST_V4, TEST_V6};
    use std::{os::fd::AsRawFd, thread};

    const PROCESS_ID: u32 = 4242;
    const QUESTION: u32 = 0x0102_0304;
    const LOOPBACK_V4: Destination = Destination::host(IpAddr::V4(Ipv4Addr::LOCALHOST));
    const LOOPBACK_V6: Destination = Destination::host(IpAddr::V6(Ipv6Addr::LOCALHOST));

    /// A message: the first 24 bytes, then only zeros to the end of the header, then the addresses.
    fn bytes(start: &str, addresses: &str) -> Vec<u8> {
        let hex =
            |text: &str| -> Vec<u8> { (0..text.len()).step_by(2).map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap()).collect() };
        [hex(start), vec![0; HEADER - 24], hex(addresses)].concat()
    }

    /// Replies of the kernel to a C program with the real structs, macOS 27.3.1. The process, the number of the question and
    /// the metrics are replaced. The questions: 127.0.0.1, ::1 and 127.0.0.0/8. The answer is always lo0 with the index 1.
    fn stored() -> [(Destination, Vec<u8>); 3] {
        let v4 = "100200007f0000010000000000000000";
        let v6 = "1c1e0000000000000000000000000000000000000000000100000000";
        let lo0 = "14120100180300006c6f30000000000000000000";
        let network = Destination { addr: Ipv4Addr::new(127, 0, 0, 0).into(), prefix: 8 };
        [
            (LOOPBACK_V4, reply("a0000504010000004500200033000000", &[v4, v4, lo0, v4])),
            (LOOPBACK_V6, reply("c4000504010000004504200033000000", &[v6, v6, lo0, v6])),
            (network, reply("a8000504010000004109000037000000", &["100200007f0000000000000000000000", v4, "05ffffffff000000", lo0, v4])),
        ]
    }

    /// `start` is the header before the process.
    fn reply(start: &str, addresses: &[&str]) -> Vec<u8> {
        let mut message = bytes(&format!("{start}{}", "00".repeat(8)), &addresses.concat());
        message[PROCESS..PROCESS + 4].copy_from_slice(&PROCESS_ID.to_ne_bytes());
        message[NUMBER..NUMBER + 4].copy_from_slice(&QUESTION.to_ne_bytes());
        message
    }

    /// A reply for a tunnel route with this netmask. The last address is the one of the route.
    fn tunnel_reply(v4: bool, netmask: &str) -> Vec<u8> {
        let (key, own) = if v4 {
            ("10020000000000000000000000000000", "100200000a4b4c4d0000000000000000")
        } else {
            ("1c1e0000000000000000000000000000000000000000000000000000", "1c1e00000000000020010db800000000000000000000000100000000")
        };
        let link = "1412230100000000000000000000000000000000";
        let mut message = reply("00000504230100004109000037000000", &[key, link, netmask, link, own]);
        let length = u16::try_from(message.len()).unwrap();
        message[..2].copy_from_slice(&length.to_ne_bytes());
        message
    }

    fn read(message: &[u8], to: Destination) -> Option<Option<u32>> {
        parse(message, to, PROCESS_ID, QUESTION)
    }

    #[test]
    fn a_message_has_the_bytes_that_a_c_program_makes_with_the_structs_of_the_sdk() {
        let v4 = Destination::host(Ipv4Addr::new(192, 0, 2, 7).into());
        let v6 = Destination::host(Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 7).into());
        let [zero, upper, _, upper_v6] = Destination::HALVES;
        // The length is in the first two bytes: 164 and 188 for a new route (MT-10).
        let cases = [
            (
                ADD,
                upper,
                0x0123,
                "a40005010000000001090000170000000000000004030201",
                "100200008000000000000000000000001412230100000000000000000000000000000000100200008000000000000000000000001412230100000000000000000000000000000000",
            ),
            (
                ADD,
                v4,
                0x0123,
                "a40005010000000005080000170000000000000004030201",
                "10020000c00002070000000000000000141223010000000000000000000000000000000010020000ffffffff00000000000000001412230100000000000000000000000000000000",
            ),
            (
                ADD,
                upper_v6,
                0x0123,
                "bc0005010000000001090000170000000000000004030201",
                "1c1e000000000000800000000000000000000000000000000000000014122301000000000000000000000000000000001c1e00000000000080000000000000000000000000000000000000001412230100000000000000000000000000000000",
            ),
            (
                ADD,
                v6,
                0x0123,
                "bc0005010000000005080000170000000000000004030201",
                "1c1e00000000000020010db80000000000000000000000070000000014122301000000000000000000000000000000001c1e000000000000ffffffffffffffffffffffffffffffff000000001412230100000000000000000000000000000000",
            ),
            (
                DELETE,
                upper,
                0,
                "7c0005020000000001090000050000000000000004030201",
                "1002000080000000000000000000000010020000800000000000000000000000",
            ),
            (
                DELETE,
                v4,
                0,
                "7c0005020000000005080000050000000000000004030201",
                "10020000c0000207000000000000000010020000ffffffff0000000000000000",
            ),
            (
                DELETE,
                upper_v6,
                0,
                "940005020000000001090000050000000000000004030201",
                "1c1e00000000000080000000000000000000000000000000000000001c1e0000000000008000000000000000000000000000000000000000",
            ),
            (
                GET,
                zero,
                0,
                "900005040000000000000000150000000000000004030201",
                "10020000000000000000000000000000100200008000000000000000000000001412000000000000000000000000000000000000",
            ),
            (
                GET,
                v6,
                0,
                "8c0005040000000000000000110000000000000004030201",
                "1c1e00000000000020010db8000000000000000000000007000000001412000000000000000000000000000000000000",
            ),
        ];
        for (kind, to, index, start, addresses) in cases {
            assert_eq!(message(kind, to, index, QUESTION), bytes(start, addresses), "{kind} {to:?}");
        }
    }

    #[test]
    fn an_index_that_is_zero_or_too_large_is_refused() {
        assert_eq!(interface(1), Ok(1));
        assert_eq!(interface(65_535), Ok(65_535));
        assert_eq!(interface(0).unwrap_err().code, libc::ENXIO);
        assert_eq!(interface(65_536).unwrap_err().code, libc::ENXIO);
    }

    #[test]
    fn a_stored_reply_gives_the_interface_of_the_route() {
        for (to, message) in stored() {
            assert_eq!(read(&message, to), Some(Some(1)), "{to:?}");
        }
    }

    #[test]
    fn only_a_route_with_exactly_the_netmask_answers_a_question_for_a_half() {
        let [lower, _, lower_v6, _] = Destination::HALVES;
        let ours = Some(Some(0x0123));
        // The short form of the kernel and the full form.
        for netmask in ["05ffffff80000000", "10020000800000000000000000000000"] {
            assert_eq!(read(&tunnel_reply(true, netmask), lower), ours);
        }
        for netmask in ["09ffffffffffffff80000000", "1c1e0000000000008000000000000000000000000000000000000000"] {
            assert_eq!(read(&tunnel_reply(false, netmask), lower_v6), ours);
        }
        // The default route, a shorter and two longer netmasks, and a netmask without an address part.
        for netmask in ["00000000", "05ffffff00000000", "05ffffffc0000000", "06ffffff80800000", "04ffffff"] {
            assert_eq!(read(&tunnel_reply(true, netmask), lower), Some(None), "{netmask}");
        }
        for netmask in ["00000000", "09ffffffffffffffc0000000", "0affffffffffffff80010000", "05ffffff80000000"] {
            assert_eq!(read(&tunnel_reply(false, netmask), lower_v6), Some(None), "{netmask}");
        }
        // A host route has no netmask in its reply. A question for a host takes each route.
        assert_eq!(read(&stored()[0].1, lower), Some(None));
        assert_eq!(read(&tunnel_reply(true, "00000000"), Destination::host(TEST_V4.into())), ours);
    }

    #[test]
    fn a_message_for_another_question_is_no_reply() {
        let (to, message) = stored()[0].clone();
        assert_eq!(parse(&message, to, PROCESS_ID + 1, QUESTION), None);
        assert_eq!(parse(&message, to, PROCESS_ID, QUESTION + 1), None);
        // Another version, and the message of a new route.
        for (at, value) in [(2, 6), (3, ADD)] {
            let mut other = message.clone();
            other[at] = value;
            assert_eq!(read(&other, to), None);
        }
    }

    #[test]
    fn a_reply_that_is_cut_at_any_place_is_no_reply() {
        for (to, message) in stored() {
            for length in 0..message.len() {
                let mut cut = message[..length].to_vec();
                assert_eq!(read(&cut, to), None, "{length}");
                // Also if the length in the message agrees with the cut.
                if length >= 2 {
                    cut[..2].copy_from_slice(&u16::try_from(length).unwrap().to_ne_bytes());
                    assert_eq!(read(&cut, to), None, "{length}");
                }
            }
        }
    }

    #[test]
    fn a_wrong_byte_at_any_place_never_causes_a_read_outside_the_reply() {
        for (to, message) in stored() {
            for at in 0..message.len() {
                for value in 0..=255 {
                    let mut wrong = message.clone();
                    wrong[at] = value;
                    // An index outside the slice would end the test.
                    let _ = read(&wrong, to);
                }
            }
            // All addresses are present, but there are only four or five. An address is longer than the message.
            for (at, value) in [(ADDRESSES, 0xff), (HEADER, 0xff), (1, 0xff)] {
                let mut wrong = message.clone();
                wrong[at] = value;
                assert_eq!(read(&wrong, to), None);
            }
        }
    }

    fn loopback() -> u32 {
        // SAFETY: the name is a C string.
        unsafe { libc::if_nametoindex(c"lo0".as_ptr()) }
    }

    #[test]
    fn the_live_table_has_the_loopback_addresses_on_lo0() {
        for to in [LOOPBACK_V4, LOOPBACK_V6] {
            assert_eq!(owner(to), Ok(Some(loopback())));
        }
    }

    #[test]
    fn the_live_table_gives_nobody_for_a_network_without_an_exact_route() {
        let network = |addr: IpAddr, prefix| owner(Destination { addr, prefix });
        assert_eq!(network(Ipv4Addr::new(127, 0, 0, 0).into(), 8), Ok(Some(loopback())));
        assert_eq!(network(Ipv4Addr::new(127, 0, 0, 0).into(), 9), Ok(None));
        // With a default route, the kernel answers with it. Without one, it answers ESRCH.
        assert_eq!(network(Ipv4Addr::new(198, 51, 100, 0).into(), 25), Ok(None));
        assert_eq!(network(TEST_V6.into(), 33), Ok(None));
    }

    #[test]
    fn no_child_gets_the_route_socket() {
        let socket = send("RTM_GET", &message(GET, LOOPBACK_V4, 0, next())).unwrap();
        // SAFETY: the call takes only numbers.
        assert_eq!(unsafe { libc::fcntl(socket.as_raw_fd(), libc::F_GETFD) }, libc::FD_CLOEXEC);
    }

    #[test]
    fn questions_at_the_same_time_get_their_own_replies() {
        // lo0 has the loopback address, and nobody has exactly this network.
        let nobody = Destination { addr: TEST_V6.into(), prefix: 33 };
        thread::scope(|scope| {
            for (to, index) in [(LOOPBACK_V4, Some(loopback())), (nobody, None), (LOOPBACK_V6, Some(loopback())), (nobody, None)] {
                scope.spawn(move || {
                    for _ in 0..200 {
                        assert_eq!(owner(to), Ok(index));
                    }
                });
            }
        });
    }
}
