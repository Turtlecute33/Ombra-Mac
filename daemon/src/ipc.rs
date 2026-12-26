//! The Rust side of the XPC shim (DESIGN §7.1 to §7.3). `csrc/xpc_shim.c` has the peer check and the size limit.

use crate::{
    protocol::{Code, Push, Reply, Request, to_json},
    sys::{Error, cf::Queue},
};
use serde::Serialize;
use std::{
    ffi::{CStr, CString, c_char, c_int, c_void},
    ptr::NonNull,
    slice, str,
};

/// The Mach service and the launchd label (DESIGN §7.1).
pub const SERVICE: &CStr = c"app.ombra.mac.daemon";
/// The file whose owner may talk to the daemon (DESIGN §7.3).
const CONSOLE: &CStr = c"/dev/console";

/// Answers one request. It can go to another thread. A drop without a call answers `other`.
pub type Answer = Box<dyn FnOnce(&Reply) + Send>;

/// `ombra_message_fn` in `xpc_shim.h`.
type OnMessage = unsafe extern "C" fn(ctx: *mut c_void, user: libc::uid_t, json: *const c_char, length: usize, reply: NonNull<c_void>);
/// `ombra_invalid_fn` in `xpc_shim.h`.
type OnInvalid = unsafe extern "C" fn(ctx: *mut c_void);

// The same declarations as in `xpc_shim.h`.
unsafe extern "C" {
    fn ombra_xpc_listen(
        name: *const c_char,
        cdhash: *const u8,
        console: *const c_char,
        queue: *mut c_void,
        on_message: OnMessage,
        on_invalid: OnInvalid,
        ctx: *mut c_void,
    ) -> c_int;
    fn ombra_xpc_reply(reply: NonNull<c_void>, json: *const c_char);
    fn ombra_xpc_push(json: *const c_char);
}

// A value with a wrong form stops the build. Else the daemon would be the same as without a value.
const _: () = assert!(option_env!("OMBRA_APP_CDHASH").is_none() || app_cdhash().is_some(), "OMBRA_APP_CDHASH: not 40 hexadecimal digits");

/// The hash of the app from the build, `OMBRA_APP_CDHASH` as 40 hexadecimal digits. `None`: the build had no value. The process
/// must then end with status 1, as after an error of the pin call (DESIGN §7.3).
pub const fn app_cdhash() -> Option<[u8; 20]> {
    match option_env!("OMBRA_APP_CDHASH") {
        Some(text) => parse_hash(text),
        None => None,
    }
}

const fn parse_hash(text: &str) -> Option<[u8; 20]> {
    let digits = text.as_bytes();
    if digits.len() != 40 {
        return None;
    }
    let mut hash = [0; 20];
    let mut place = 0;
    while place < digits.len() {
        let Some(digit) = (digits[place] as char).to_digit(16) else { return None };
        hash[place / 2] = hash[place / 2] << 4 | digit.to_le_bytes()[0];
        place += 1;
    }
    Some(hash)
}

/// Starts the listener, one time for each process. Both functions run on `queue`. `on_request` must only send the request to
/// the main thread. Its `u32` is the user ID of the peer, for the account number and the delete (DESIGN §7.3). A message that
/// `Request::decode` refuses does not come here: the reply is its code. `Err`: the pin call failed, the listener is off, and the
/// process must end with status 1 (DESIGN §5.2 step 5). `on_invalid`: launchd or libxpc ended the listener after the start, so no
/// app can come in. Then the caller must end the process in the same way.
pub fn listen(
    service: &CStr,
    app_cdhash: &[u8; 20],
    queue: Queue,
    on_request: impl Fn(u32, Request, Answer) + Send + Sync + 'static,
    on_invalid: impl Fn() + Send + Sync + 'static,
) -> Result<(), Error> {
    start((on_request, on_invalid), |on_message, on_invalid, ctx| {
        // SAFETY: the shim copies both texts and the 20 bytes. `Queue` is serial and is never released. `start` gives two
        // functions and a context that belong together and live until the process ends.
        unsafe { ombra_xpc_listen(service.as_ptr(), app_cdhash.as_ptr(), CONSOLE.as_ptr(), queue.as_ptr(), on_message, on_invalid, ctx) }
    })
}

/// Calls the shim with the two functions as C functions and their context. The context is never freed: the listener has no
/// end that the process survives.
fn start<M: Fn(u32, Request, Answer) + Send + Sync + 'static, I: Fn() + Send + Sync + 'static>(
    functions: (M, I),
    shim: impl FnOnce(OnMessage, OnInvalid, *mut c_void) -> c_int,
) -> Result<(), Error> {
    match shim(on_message::<M, I>, on_invalid::<M, I>, Box::into_raw(Box::new(functions)).cast()) {
        0 => Ok(()),
        code => Err(Error::new("ombra_xpc_listen", code)),
    }
}

/// # Safety
/// `ctx` is the pointer that `start` made for the same `M` and `I`.
unsafe extern "C" fn on_invalid<M, I: Fn() + Send + Sync>(ctx: *mut c_void) {
    // SAFETY: the caller promises it. `I` is `Sync`, and nobody has a mutable reference to it.
    let (_, on_invalid) = unsafe { &*ctx.cast::<(M, I)>() };
    on_invalid();
}

/// # Safety
/// `ctx` is the pointer that `start` made for the same `M` and `I`. `json` has `length` bytes, valid during the call. `reply`
/// belongs to the callee.
unsafe extern "C" fn on_message<M: Fn(u32, Request, Answer) + Send + Sync, I>(
    ctx: *mut c_void,
    user: libc::uid_t,
    json: *const c_char,
    length: usize,
    reply: NonNull<c_void>,
) {
    let pending = Pending { reply, json: c_text(&Reply::Error { error: Code::Other }) };
    // SAFETY: the caller promises both. `M` is `Sync`, and nobody has a mutable reference to it.
    let ((on_request, _), json) = unsafe { (&*ctx.cast::<(M, I)>(), slice::from_raw_parts(json.cast::<u8>(), length)) };
    match str::from_utf8(json).map_err(|_| Code::Other).and_then(Request::decode) {
        Ok(request) => on_request(user, request, Box::new(move |reply| pending.send(reply))),
        Err(error) => pending.send(&Reply::Error { error }),
    }
}

/// The reply object of the shim. Only the drop sends it, so each request gets exactly one reply.
struct Pending {
    reply: NonNull<c_void>,
    json: CString,
}

// SAFETY: the shim permits the reply from any thread, and this value is the only owner of the object.
unsafe impl Send for Pending {}

impl Pending {
    fn send(mut self, reply: &Reply) {
        self.json = c_text(reply);
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        // SAFETY: the object comes from `on_message` and is given back one time, here. The shim copies the text.
        unsafe { ombra_xpc_reply(self.reply, self.json.as_ptr()) }
    }
}

/// Sends to each peer that got at least one reply (the first request of the app is `hello`) and still owns the console.
/// Each thread can call it.
pub fn push(message: &Push) {
    // SAFETY: the text is a valid C string during the call. The shim copies it.
    unsafe { ombra_xpc_push(c_text(message).as_ptr()) }
}

/// The JSON text for C. It has no NUL (see `to_json`), so the empty text of the error case cannot occur.
fn c_text(message: &impl Serialize) -> CString {
    CString::new(to_json(message)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{files::STATE_DIR, protocol::Relay, sys::ANCHOR};
    use std::{
        env, fs,
        process::Command,
        ptr,
        sync::{Mutex, mpsc},
        thread,
        time::{Duration, UNIX_EPOCH},
    };

    #[test]
    fn a_hash_has_exactly_40_hexadecimal_digits() {
        let hash = "00112233445566778899aAbBcCdDeEfF01234567";
        assert_eq!(
            parse_hash(hash),
            Some([0, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff, 1, 0x23, 0x45, 0x67])
        );
        for wrong in
            ["", &hash[1..], &hash[2..], &format!("{hash}0"), &format!("{hash}00"), &hash.replace("00", "+0"), &hash.replace('0', " ")]
        {
            assert_eq!(parse_hash(wrong), None, "{wrong}");
        }
    }

    /// The scripts and the app have their own copies of these names. Without `.privileged`, a program of the user could take the
    /// service name (DESIGN §7.1).
    #[test]
    fn the_names_are_the_ones_of_the_package_and_of_the_app() {
        let service = SERVICE.to_str().unwrap();
        let preinstall = include_str!("../../packaging/scripts/preinstall");
        let postinstall = include_str!("../../packaging/scripts/postinstall");
        let client = include_str!("../../Sources/OmbraKit/DaemonClient.swift");
        for (text, name) in [
            (preinstall, format!("label='{service}'\n")),
            (postinstall, format!("label='{service}'\n")),
            (preinstall, format!("state_dir='{STATE_DIR}'\n")),
            (postinstall, format!("state_dir='{STATE_DIR}'\n")),
            (postinstall, format!("-a {ANCHOR} -s rules")),
            (preinstall, format!("sudo pfctl -a {ANCHOR} -F all")),
            (postinstall, format!("sudo pfctl -a {ANCHOR} -F all")),
            (client, format!("machService: \"{service}\", options: [.inactive, .privileged]")),
        ] {
            assert!(text.contains(&name), "{name}");
        }
        assert_eq!(CONSOLE, c"/dev/console");
    }

    /// The contract of the shim (DESIGN §7.2). Each case of `test_shim.c` runs in its own process.
    #[test]
    fn the_shim_keeps_its_contract() {
        // The time and not the process ID: an aborted run leaves its folder, and a later run can get the same ID.
        let folder = env::temp_dir().join(format!("ombra-shim-{}", UNIX_EPOCH.elapsed().unwrap().as_nanos()));
        fs::create_dir(&folder).unwrap();
        let (program, link) = (folder.join("test_shim"), folder.join("console"));
        // The flags of `build.rs`.
        let compiled = Command::new("/usr/bin/cc")
            .args(["-std=c17", "-Wall", "-Wextra", "-Werror", "-mmacosx-version-min=27.0", "-o"])
            .args([program.as_os_str(), concat!(env!("CARGO_MANIFEST_DIR"), "/csrc/test_shim.c").as_ref()])
            .output()
            .unwrap();
        let mut faults = String::from_utf8(compiled.stderr).unwrap();
        let cases = if compiled.status.success() { Command::new(&program).output().unwrap().stdout } else { vec![] };
        let cases = String::from_utf8(cases).unwrap();
        for case in cases.lines() {
            let result = Command::new(&program).arg(case).arg(&link).output().unwrap();
            if !result.status.success() {
                faults += &format!("{case}: {}, {}", result.status, String::from_utf8_lossy(&result.stderr));
            }
            let _ = fs::remove_file(&link);
        }
        fs::remove_dir_all(&folder).unwrap();
        assert!(faults.is_empty(), "{faults}");
        assert_eq!(cases.lines().count(), 14);
    }

    // The client of the test below. The functions are in libSystem.
    unsafe extern "C" {
        fn ombra_xpc_serve(
            listener: NonNull<c_void>,
            cdhash: *const u8,
            console: *const c_char,
            queue: *mut c_void,
            on_message: OnMessage,
            on_invalid: OnInvalid,
            ctx: *mut c_void,
        ) -> c_int;
        fn csops(process: c_int, operation: u32, data: *mut u8, size: usize) -> c_int;
        fn xpc_connection_create(name: *const c_char, queue: *mut c_void) -> NonNull<c_void>;
        fn xpc_endpoint_create(connection: NonNull<c_void>) -> NonNull<c_void>;
        fn xpc_connection_create_from_endpoint(endpoint: NonNull<c_void>) -> NonNull<c_void>;
        fn xpc_connection_set_event_handler(connection: NonNull<c_void>, handler: *const Block);
        fn xpc_connection_activate(connection: NonNull<c_void>);
        fn xpc_connection_cancel(connection: NonNull<c_void>);
        fn xpc_connection_send_message_with_reply_sync(connection: NonNull<c_void>, message: NonNull<c_void>) -> NonNull<c_void>;
        fn xpc_dictionary_create_empty() -> NonNull<c_void>;
        fn xpc_dictionary_set_string(dictionary: NonNull<c_void>, key: *const c_char, value: *const c_char);
        fn xpc_dictionary_get_string(dictionary: NonNull<c_void>, key: *const c_char) -> *const c_char;
        static _NSConcreteGlobalBlock: c_void;
    }

    /// A C block without captures: `flags` is `BLOCK_IS_GLOBAL`, `size` is the size of the first five fields.
    #[repr(C)]
    struct Block {
        isa: *const c_void,
        flags: c_int,
        reserved: c_int,
        invoke: unsafe extern "C" fn(*const Block, NonNull<c_void>),
        descriptor: *const [usize; 2],
    }

    /// The pushes that the client got.
    static PUSHES: Mutex<Option<mpsc::Sender<String>>> = Mutex::new(None);

    unsafe extern "C" fn on_push(_: *const Block, event: NonNull<c_void>) {
        // The end of the listener can give one more event after the test, when nobody reads.
        // SAFETY: XPC gives a valid dictionary: a push or an error.
        let _ = PUSHES.lock().unwrap().as_ref().unwrap().send(unsafe { text_of(event) });
    }

    /// # Safety
    /// `message` is a valid XPC dictionary.
    unsafe fn text_of(message: NonNull<c_void>) -> String {
        // SAFETY: the pointer is null or a C string that lives as long as the dictionary.
        unsafe {
            let text = xpc_dictionary_get_string(message, c"m".as_ptr());
            if text.is_null() { "no message".to_owned() } else { CStr::from_ptr(text).to_str().unwrap().to_owned() }
        }
    }

    /// The only test in this process that starts the listener. It is anonymous, so launchd is not necessary.
    #[test]
    fn requests_replies_and_pushes_go_through_the_shim() {
        // A file that belongs to us: this test program.
        let console = CString::new(env::current_exe().unwrap().to_str().unwrap()).unwrap();
        let queue = Queue::new(c"app.ombra.mac.test").unwrap();
        let (sender, requests) = mpsc::channel::<(u32, Request, Answer)>();
        // SAFETY: a null name makes an anonymous listener.
        let listener = unsafe { xpc_connection_create(ptr::null(), queue.as_ptr()) };
        let mut cdhash = [0; 20];
        // SAFETY: 5 is `CS_OPS_CDHASH`, which writes 20 bytes.
        assert_eq!(unsafe { csops(libc::getpid(), 5, cdhash.as_mut_ptr(), cdhash.len()) }, 0);
        let (ended, end) = mpsc::channel();
        let started = start(
            (move |user, request, answer| sender.send((user, request, answer)).unwrap(), move || ended.send(()).unwrap()),
            // SAFETY: as in `listen`.
            |on_message, on_invalid, ctx| unsafe {
                ombra_xpc_serve(listener, cdhash.as_ptr(), console.as_ptr(), queue.as_ptr(), on_message, on_invalid, ctx)
            },
        );
        assert_eq!(started, Ok(()));

        let (sender, pushes) = mpsc::channel();
        *PUSHES.lock().unwrap() = Some(sender);
        let descriptor: &'static [usize; 2] = Box::leak(Box::new([0, size_of::<Block>()]));
        // SAFETY: only the address of the class is used.
        let isa = &raw const _NSConcreteGlobalBlock;
        let block: &'static Block = Box::leak(Box::new(Block { isa, flags: 1 << 28, reserved: 0, invoke: on_push, descriptor }));
        // SAFETY: all objects are valid and are never released. The block lives until the process ends.
        let client = unsafe {
            let client = xpc_connection_create_from_endpoint(xpc_endpoint_create(listener));
            xpc_connection_set_event_handler(client, block);
            xpc_connection_activate(client);
            client
        };
        let ask = |json: &'static CStr| {
            let (sender, reply) = mpsc::channel();
            // The call has no time limit, so it gets its own thread. A pointer cannot go there, but its address can.
            let client = client.expose_provenance();
            thread::spawn(move || {
                let client = NonNull::with_exposed_provenance(client);
                // SAFETY: the connection is active and is never released, and the texts are C strings.
                sender.send(unsafe {
                    let message = xpc_dictionary_create_empty();
                    xpc_dictionary_set_string(message, c"m".as_ptr(), json.as_ptr());
                    text_of(xpc_connection_send_message_with_reply_sync(client, message))
                })
            });
            reply.recv_timeout(Duration::from_secs(10)).expect("each request gets a reply")
        };

        // `Control`: it answers in another thread than the queue. It drops the second answer.
        let control = thread::spawn(move || {
            let (user, request, answer) = requests.recv().unwrap();
            // SAFETY: `geteuid` has no arguments and cannot fail.
            assert_eq!((user, request), (unsafe { libc::geteuid() }, Request::Hello {}));
            answer(&Reply::Done { ok: true });
            let (_, request, answer) = requests.recv().unwrap();
            assert_eq!(request, Request::Disconnect {});
            drop(answer);
            // The two wrong requests did not come here.
            let (_, request, _) = requests.recv().unwrap();
            assert_eq!(request, Request::RotateKey {});
        });
        assert_eq!(ask(cr#"{"cmd":"hello"}"#), r#"{"ok":true}"#);
        assert_eq!(ask(cr#"{"cmd":"disconnect"}"#), r#"{"error":"other"}"#);
        assert_eq!(ask(cr#"{"cmd":"login","account":"123"}"#), r#"{"error":"invalidAccount"}"#);
        assert_eq!(ask(c"\xff"), r#"{"error":"other"}"#);
        assert_eq!(ask(cr#"{"cmd":"rotateKey"}"#), r#"{"error":"other"}"#);
        control.join().unwrap();

        let (id, country, city, name) = ("r".into(), "SE".into(), "got".into(), "Göteborg".into());
        push(&Push::Relays {
            relays: vec![Relay { id, country, city, name, address: [192, 0, 2, 7].into(), ports: vec![443], hosting: None }],
        });
        let text = pushes.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(
            text,
            r#"{"relays":[{"id":"r","country":"SE","city":"got","name":"Göteborg","address":"192.0.2.7","ports":[443],"hosting":null}]}"#
        );

        // The second start ends before the shim looks at the service name.
        assert_eq!(listen(c"app.ombra.mac.test", &cdhash, queue, |_, _, _| (), || ()).unwrap_err().code, libc::EALREADY);

        assert_eq!(end.try_recv(), Err(mpsc::TryRecvError::Empty));
        // SAFETY: the listener is active and is never released.
        unsafe { xpc_connection_cancel(listener) };
        end.recv_timeout(Duration::from_secs(10)).unwrap();
    }
}
