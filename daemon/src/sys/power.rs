//! Sleep and wake (DESIGN §5.8).
//!
//! The unit tests cover our reaction to a message, and that macOS takes an answer on our port. That macOS sends the messages,
//! and goes to sleep without a wait of 30 s, needs a sleep of the Mac [owner T7].

use super::{Error, cf::Queue};
use libc::mach_port_t;
use std::{
    ffi::{c_int, c_void},
    ptr,
    sync::atomic::{AtomicU32, Ordering},
};

// The numbers of `IOKit/IOMessage.h`. `xpc_shim.c` compares them with the SDK at each build.
const CAN_SLEEP: u32 = 0xe000_0270; // kIOMessageCanSystemSleep
const WILL_SLEEP: u32 = 0xe000_0280; // kIOMessageSystemWillSleep
const POWERED_ON: u32 = 0xe000_0300; // kIOMessageSystemHasPoweredOn

// `io_connect_t` and `io_object_t` have 4 bytes, `IONotificationPortRef` and `intptr_t` have 8: a C program printed this.
const _: () = assert!(size_of::<mach_port_t>() == 4 && size_of::<*mut c_void>() == 8 && size_of::<isize>() == 8);

/// `IOServiceInterestCallback`.
type Callback = unsafe extern "C" fn(info: *mut c_void, service: mach_port_t, message: u32, argument: *mut c_void);

// The compiler compared these three with the headers of SDK 27.3 in a C program.
#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IORegisterForSystemPower(info: *mut c_void, port: *mut *mut c_void, callback: Callback, notifier: *mut mach_port_t) -> mach_port_t;
    fn IONotificationPortSetDispatchQueue(port: *mut c_void, queue: *mut c_void);
    safe fn IOAllowPowerChange(root: mach_port_t, notification: isize) -> c_int;
}

struct Watch {
    /// The port for the answers. Set before the first message.
    root: AtomicU32,
    /// `IOAllowPowerChange`, or a recorder in a test.
    allow: extern "C" fn(root: mach_port_t, notification: isize) -> c_int,
    wake: Box<dyn Fn() + Send>,
}

/// Calls `wake` on `queue` after each `kIOMessageSystemHasPoweredOn`. It permits each sleep at once. It runs until the
/// process ends. In `wake`, only send one message to the main thread: macOS waits for the queue before the next sleep.
pub fn watch(queue: Queue, wake: impl Fn() + Send + 'static) -> Result<(), Error> {
    start(queue, wake).map(|_| ())
}

fn start(queue: Queue, wake: impl Fn() + Send + 'static) -> Result<&'static Watch, Error> {
    // An error below costs these few bytes one time.
    let watch: &'static Watch = Box::leak(Box::new(Watch { root: AtomicU32::new(0), allow: IOAllowPowerChange, wake: Box::new(wake) }));
    let (mut port, mut notifier) = (ptr::null_mut(), 0);
    // SAFETY: `watch` is never freed, and `on_message` casts the pointer back to the same type. Both results are written to
    // valid variables. No message comes before the port has a queue.
    let root = unsafe { IORegisterForSystemPower(ptr::from_ref(watch).cast_mut().cast(), &raw mut port, on_message, &raw mut notifier) };
    if root == 0 {
        return Err(Error::new("IORegisterForSystemPower", 0));
    }
    watch.root.store(root, Ordering::Relaxed);
    // SAFETY: the port comes from the call above, which worked. Nobody destroys it. The queue is never released.
    unsafe { IONotificationPortSetDispatchQueue(port, queue.as_ptr()) }
    Ok(watch)
}

/// # Safety
/// `info` is a `Watch` that nobody frees during the call, and no second call for it runs at the same time.
unsafe extern "C" fn on_message(info: *mut c_void, _service: mach_port_t, message: u32, argument: *mut c_void) {
    // SAFETY: the contract of this function. No unique reference to the value exists.
    let watch = unsafe { &*info.cast::<Watch>() };
    match message {
        // Without an answer, macOS waits 30 s. The argument is a number, not an address. An error has no remedy.
        CAN_SLEEP | WILL_SLEEP => {
            let _ = (watch.allow)(watch.root.load(Ordering::Relaxed), argument.addr().cast_signed());
        }
        POWERED_ON => (watch.wake)(),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, sync::Arc};

    /// The build compares the lines of the shim with the SDK, and this test compares our numbers with these lines.
    #[test]
    fn the_message_numbers_are_those_that_the_shim_checks() {
        let shim = include_str!("../../csrc/xpc_shim.c");
        for line in [
            format!("kIOMessageCanSystemSleep == {CAN_SLEEP:#x}"),
            format!("kIOMessageSystemWillSleep == {WILL_SLEEP:#x}"),
            format!("kIOMessageSystemHasPoweredOn == {POWERED_ON:#x}"),
        ] {
            assert!(shim.contains(&line), "{line}");
        }
    }

    thread_local!(static ANSWERS: RefCell<Vec<(mach_port_t, isize)>> = const { RefCell::new(Vec::new()) });

    extern "C" fn record(root: mach_port_t, notification: isize) -> c_int {
        ANSWERS.with_borrow_mut(|answers| answers.push((root, notification)));
        0
    }

    #[test]
    fn only_the_wake_message_calls_the_closure_and_each_sleep_message_gets_one_answer() {
        let calls = Arc::new(AtomicU32::new(0));
        let counter = calls.clone();
        let mut watch = Watch {
            root: AtomicU32::new(7),
            allow: record,
            wake: Box::new(move || {
                counter.fetch_add(1, Ordering::Relaxed);
            }),
        };
        // The last two: kIOMessageSystemWillNotSleep and kIOMessageSystemWillPowerOn.
        for (message, expected) in [(CAN_SLEEP, 0), (WILL_SLEEP, 0), (POWERED_ON, 1), (0xe000_0290, 1), (0xe000_0320, 1)] {
            // SAFETY: `watch` lives longer than the call, and only this thread uses it.
            unsafe { on_message((&raw mut watch).cast(), 0, message, ptr::without_provenance_mut(message as usize)) }
            assert_eq!(calls.load(Ordering::Relaxed), expected, "{message:#x}");
        }
        // Our port, and the number of the notification from the argument of the message.
        assert_eq!(ANSWERS.take(), [(7, CAN_SLEEP as isize), (7, WILL_SLEEP as isize)]);
    }

    /// No notification has the number 0, so these answers change nothing. For a wrong port the result is an error.
    #[test]
    fn a_watch_starts_without_root_and_macos_takes_an_answer_on_its_port() {
        let watch = start(Queue::new(c"app.ombra.mac.test").unwrap(), || ()).ok().unwrap();
        assert_eq!((watch.allow)(watch.root.load(Ordering::Relaxed), 0), 0);
        assert_ne!((watch.allow)(0, 0), 0);
    }
}
