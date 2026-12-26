//! CoreFoundation and SystemConfiguration for `dns.rs` and `monitor.rs` (DESIGN §5.1, §5.6, §5.8).
//!
//! All unsafe calls of these two frameworks are in this file. A caller sees only Rust values. Each signature is checked
//! against the headers of SDK 27.3.

use super::Error;
use std::{
    cell::OnceCell,
    collections::BTreeMap,
    ffi::{CStr, c_char, c_int, c_void},
    ptr::{self, NonNull},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

/// A reference to a CoreFoundation object of any type.
type Ref = *const c_void;
/// `CFIndex`.
type Index = isize;

const UTF8: u32 = 0x0800_0100; // kCFStringEncodingUTF8
const SINT64: Index = 4; // kCFNumberSInt64Type
const NO_KEY: c_int = 1004; // kSCStatusNoKey

#[repr(C)]
struct Range {
    location: Index,
    length: Index,
}

/// `SCDynamicStoreContext`.
#[repr(C)]
struct Context {
    version: Index,
    info: *mut c_void,
    retain: Option<unsafe extern "C" fn(Ref) -> Ref>,
    release: Option<unsafe extern "C" fn(Ref)>,
    copy_description: Option<unsafe extern "C" fn(Ref) -> Ref>,
}

// The sizes and offsets that a C program printed with SDK 27.3. `xpc_shim.c` checks them too (DESIGN §5.1).
const _: () = assert!(size_of::<Range>() == 16 && std::mem::offset_of!(Range, length) == 8);
const _: () = assert!(size_of::<Context>() == 40 && std::mem::offset_of!(Context, info) == 8);

type Callback = unsafe extern "C" fn(store: Ref, changed_keys: Ref, info: *mut c_void);

/// A table of callbacks of CoreFoundation. Only its address is used.
#[repr(C)]
struct Callbacks([u8; 0]);

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFTypeArrayCallBacks: Callbacks;
    static kCFTypeDictionaryKeyCallBacks: Callbacks;
    static kCFTypeDictionaryValueCallBacks: Callbacks;
    static kCFBooleanTrue: Ref;

    fn CFRetain(object: Ref) -> Ref;
    fn CFRelease(object: Ref);
    fn CFGetTypeID(object: Ref) -> usize;
    safe fn CFStringGetTypeID() -> usize;
    safe fn CFNumberGetTypeID() -> usize;
    safe fn CFArrayGetTypeID() -> usize;
    safe fn CFDictionaryGetTypeID() -> usize;
    fn CFStringCreateWithBytes(allocator: Ref, bytes: *const u8, count: Index, encoding: u32, external: u8) -> Ref;
    fn CFStringGetLength(string: Ref) -> Index;
    safe fn CFStringGetMaximumSizeForEncoding(length: Index, encoding: u32) -> Index;
    fn CFStringGetBytes(
        string: Ref,
        range: Range,
        encoding: u32,
        loss_byte: u8,
        external: u8,
        buffer: *mut u8,
        size: Index,
        used: *mut Index,
    ) -> Index;
    fn CFNumberGetValue(number: Ref, kind: Index, value: *mut c_void) -> u8;
    fn CFArrayCreate(allocator: Ref, values: *const Ref, count: Index, callbacks: *const Callbacks) -> Ref;
    fn CFArrayGetCount(array: Ref) -> Index;
    fn CFArrayGetValueAtIndex(array: Ref, index: Index) -> Ref;
    fn CFDictionaryCreate(
        allocator: Ref,
        keys: *const Ref,
        values: *const Ref,
        count: Index,
        key_callbacks: *const Callbacks,
        value_callbacks: *const Callbacks,
    ) -> Ref;
    fn CFDictionaryGetCount(dictionary: Ref) -> Index;
    fn CFDictionaryGetKeysAndValues(dictionary: Ref, keys: *mut Ref, values: *mut Ref);
    fn CFDataCreate(allocator: Ref, bytes: *const u8, length: Index) -> Ref;
    fn CFPropertyListCreateWithData(allocator: Ref, data: Ref, options: usize, format: *mut Index, error: *mut Ref) -> Ref;
}

#[link(name = "SystemConfiguration", kind = "framework")]
unsafe extern "C" {
    static kSCDynamicStoreUseSessionKeys: Ref;

    safe fn SCError() -> c_int;
    fn SCDynamicStoreCreateWithOptions(allocator: Ref, name: Ref, options: Ref, callback: Option<Callback>, context: *mut Context) -> Ref;
    fn SCDynamicStoreCopyMultiple(store: Ref, keys: Ref, patterns: Ref) -> Ref;
    fn SCDynamicStoreSetValue(store: Ref, key: Ref, value: Ref) -> u8;
    fn SCDynamicStoreRemoveValue(store: Ref, key: Ref) -> u8;
    fn SCDynamicStoreSetNotificationKeys(store: Ref, keys: Ref, patterns: Ref) -> u8;
    fn SCDynamicStoreSetDispatchQueue(store: Ref, queue: *mut c_void) -> u8;
}

// In libSystem.
unsafe extern "C" {
    fn dispatch_queue_create(label: *const c_char, attributes: *mut c_void) -> *mut c_void;
    safe fn dispatch_time(when: u64, nanoseconds: i64) -> u64;
    fn dispatch_after_f(when: u64, queue: *mut c_void, context: *mut c_void, work: unsafe extern "C" fn(*mut c_void));
}

/// One reference to a CoreFoundation object. The drop releases it.
pub struct Owned(NonNull<c_void>);

impl Owned {
    /// `None` for a null pointer.
    ///
    /// # Safety
    /// `object` is null, or a reference that the caller owns (a function with `Create` or `Copy` in its name) and that
    /// nobody else releases.
    unsafe fn new(object: Ref) -> Option<Self> {
        NonNull::new(object.cast_mut()).map(Self)
    }

    /// A second reference to an object that somebody else keeps.
    ///
    /// # Safety
    /// `object` is a valid object during the call.
    unsafe fn retain(object: Ref) -> Option<Self> {
        // SAFETY: the object is valid, and the retain makes a reference that this value owns.
        unsafe { Self::new(CFRetain(object)) }
    }

    fn as_ptr(&self) -> Ref {
        self.0.as_ptr()
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: `new` got a valid reference that this value owns. It is released one time, here.
        unsafe { CFRelease(self.as_ptr()) }
    }
}

/// The number of elements for CoreFoundation. No slice in memory is longer than `isize::MAX` bytes.
fn index(length: usize) -> Index {
    Index::try_from(length).unwrap_or(Index::MAX)
}

/// A property list as Rust values. It can hold addresses: never log it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Text(String),
    Number(i64),
    List(Vec<Value>),
    Dict(BTreeMap<String, Value>),
    /// Another type, for example a flag, a number with a fraction, or a text that is not valid Unicode.
    Other,
}

impl From<&str> for Value {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

impl Value {
    pub fn from_cf(object: &Owned) -> Self {
        // SAFETY: `object` is a valid reference as long as it is borrowed.
        unsafe { Self::read(object.as_ptr()) }
    }

    /// # Safety
    /// `object` is null or a valid CoreFoundation object during the call. Each element of an array or a dictionary is one
    /// too: this is true for each property list.
    unsafe fn read(object: Ref) -> Self {
        if object.is_null() {
            return Self::Other;
        }
        // SAFETY: `object` is valid and not null. Each reader below runs only for its own type.
        unsafe {
            let kind = CFGetTypeID(object);
            if kind == CFStringGetTypeID() {
                read_text(object).map_or(Self::Other, Self::Text)
            } else if kind == CFNumberGetTypeID() {
                let mut number = 0_i64;
                let exact = CFNumberGetValue(object, SINT64, (&raw mut number).cast()) != 0;
                if exact { Self::Number(number) } else { Self::Other }
            } else if kind == CFArrayGetTypeID() {
                Self::List((0..CFArrayGetCount(object)).map(|place| Self::read(CFArrayGetValueAtIndex(object, place))).collect())
            } else if kind == CFDictionaryGetTypeID() {
                read_dict(object).map_or(Self::Other, Self::Dict)
            } else {
                Self::Other
            }
        }
    }

    /// The value of a key. `None` if the key is absent or if this is not a dictionary.
    pub fn get(&self, key: &str) -> Option<&Self> {
        if let Self::Dict(entries) = self { entries.get(key) } else { None }
    }

    /// The text of a key. `None` also for another type.
    pub fn dict_str(&self, key: &str) -> Option<&str> {
        if let Self::Text(text) = self.get(key)? { Some(text) } else { None }
    }

    /// The texts in the array of a key. `None` also if one element is not a text.
    pub fn dict_strings(&self, key: &str) -> Option<Vec<&str>> {
        let Self::List(values) = self.get(key)? else { return None };
        values.iter().map(|value| if let Self::Text(text) = value { Some(text.as_str()) } else { None }).collect()
    }
}

/// The text of a `CFString`, also with a NUL in it. `None` if a part of it is not valid Unicode.
///
/// # Safety
/// `string` is a valid `CFString`.
unsafe fn read_text(string: Ref) -> Option<String> {
    // SAFETY: `string` is a valid `CFString`.
    let length = unsafe { CFStringGetLength(string) };
    let size = CFStringGetMaximumSizeForEncoding(length, UTF8);
    let mut buffer = vec![0_u8; usize::try_from(size).ok()?];
    let mut used = 0;
    // SAFETY: the range is the full string, and the buffer has `size` bytes. Loss byte 0: the function stops at a part that
    // it cannot convert, and then returns a smaller number.
    let converted =
        unsafe { CFStringGetBytes(string, Range { location: 0, length }, UTF8, 0, 0, buffer.as_mut_ptr(), size, &raw mut used) };
    buffer.truncate(usize::try_from(used).ok()?);
    (converted == length).then(|| String::from_utf8(buffer).ok())?
}

/// `None` if a key is not a text.
///
/// # Safety
/// `dictionary` is a valid `CFDictionary`, and its keys and values are valid CoreFoundation objects.
unsafe fn read_dict(dictionary: Ref) -> Option<BTreeMap<String, Value>> {
    // SAFETY: `dictionary` is a valid `CFDictionary`.
    let count = usize::try_from(unsafe { CFDictionaryGetCount(dictionary) }).ok()?;
    let (mut keys, mut values) = (vec![ptr::null(); count], vec![ptr::null(); count]);
    // SAFETY: both arrays have room for `count` pointers. The dictionary keeps the objects alive during the call.
    unsafe {
        CFDictionaryGetKeysAndValues(dictionary, keys.as_mut_ptr(), values.as_mut_ptr());
        keys.into_iter()
            .zip(values)
            .map(|(key, value)| if let Value::Text(key) = Value::read(key) { Some((key, Value::read(value))) } else { None })
            .collect()
    }
}

fn string(text: &str) -> Option<Owned> {
    // SAFETY: the pointer and the length are of one valid `str`. The function copies the bytes. The result is a new reference.
    unsafe { Owned::new(CFStringCreateWithBytes(ptr::null(), text.as_ptr(), index(text.len()), UTF8, 0)) }
}

fn array(values: impl Iterator<Item = Option<Owned>>) -> Option<Owned> {
    let values: Vec<Owned> = values.collect::<Option<_>>()?;
    let pointers: Vec<Ref> = values.iter().map(Owned::as_ptr).collect();
    // SAFETY: `pointers` has valid objects, which `values` keeps alive. The array retains them. The result is a new reference.
    unsafe { Owned::new(CFArrayCreate(ptr::null(), pointers.as_ptr(), index(pointers.len()), &raw const kCFTypeArrayCallBacks)) }
}

fn strings(texts: &[&str]) -> Option<Owned> {
    array(texts.iter().map(|text| string(text)))
}

fn dictionary(entries: &[(Owned, Owned)]) -> Option<Owned> {
    let (keys, values): (Vec<Ref>, Vec<Ref>) = entries.iter().map(|(key, value)| (key.as_ptr(), value.as_ptr())).unzip();
    // SAFETY: both arrays have the same number of valid objects, which `entries` keeps alive. The dictionary retains them.
    // The result is a new reference.
    unsafe {
        Owned::new(CFDictionaryCreate(
            ptr::null(),
            keys.as_ptr(),
            values.as_ptr(),
            index(keys.len()),
            &raw const kCFTypeDictionaryKeyCallBacks,
            &raw const kCFTypeDictionaryValueCallBacks,
        ))
    }
}

/// Reads the XML text of a property list (DESIGN §5.6). `None` if the text is not a property list.
pub fn plist_from_xml(xml: &str) -> Option<Owned> {
    // SAFETY: the pointer and the length are of one valid `str`, and `CFDataCreate` copies the bytes. Option 0 gives an
    // object that cannot change. Null is permitted for the format and the error. Both results are new references.
    unsafe {
        let data = Owned::new(CFDataCreate(ptr::null(), xml.as_ptr(), index(xml.len())))?;
        Owned::new(CFPropertyListCreateWithData(ptr::null(), data.as_ptr(), 0, ptr::null_mut(), ptr::null_mut()))
    }
}

/// A serial dispatch queue. The daemon has one, `app.ombra.mac.events`, for all callbacks (DESIGN §4.2). It lives until
/// the process ends, so there is no drop.
#[derive(Clone, Copy)]
pub struct Queue(NonNull<c_void>);

// SAFETY: dispatch queues are made for use from each thread, and this one is never released.
unsafe impl Send for Queue {}
// SAFETY: as above.
unsafe impl Sync for Queue {}

impl Queue {
    pub fn new(label: &CStr) -> Result<Self, Error> {
        // SAFETY: `label` is a C string, which the function copies. Null attributes make a serial queue.
        let queue = unsafe { dispatch_queue_create(label.as_ptr(), ptr::null_mut()) };
        NonNull::new(queue).map(Self).ok_or(Error::new("dispatch_queue_create", 0))
    }

    /// The `dispatch_queue_t`, for the XPC shim and IOKit.
    pub fn as_ptr(self) -> *mut c_void {
        self.0.as_ptr()
    }
}

/// `Ok` if a function of SystemConfiguration returned true.
fn sc(step: &'static str, result: u8) -> Result<(), Error> {
    if result == 0 { Err(Error::new(step, SCError())) } else { Ok(()) }
}

const NO_MEMORY: Error = Error::new("CoreFoundation", libc::ENOMEM);

/// One session with the dynamic store of `configd`. Use it only in the thread that made it.
///
/// `configd` removes each key that the session wrote when the session ends, also after a crash (MT-13).
pub struct Store(Owned);

/// Each session asks for session keys. This changes nothing for a session that only reads.
fn options() -> Option<Owned> {
    // SAFETY: both constants are valid objects for the full life of the process.
    let option = unsafe { Owned::retain(kSCDynamicStoreUseSessionKeys).zip(Owned::retain(kCFBooleanTrue)) };
    dictionary(&[option?])
}

impl Store {
    pub fn open() -> Result<Self, Error> {
        // SAFETY: there is no callback.
        unsafe { Self::create(None, ptr::null_mut()) }
    }

    /// # Safety
    /// `info` stays valid for `callback` as long as the session lives.
    unsafe fn create(callback: Option<Callback>, info: *mut c_void) -> Result<Self, Error> {
        let (name, options) = string("ombrad").zip(options()).ok_or(NO_MEMORY)?;
        let mut context = Context { version: 0, info, retain: None, release: None, copy_description: None };
        // SAFETY: the name and the options have the right types. The function copies the context. The result is a new reference.
        let store = unsafe {
            Owned::new(SCDynamicStoreCreateWithOptions(ptr::null(), name.as_ptr(), options.as_ptr(), callback, &raw mut context))
        };
        store.map(Self).ok_or_else(|| Error::new("SCDynamicStoreCreate", SCError()))
    }

    /// All values of `keys`, and of each key that matches a regular expression of `patterns`, at one moment. An absent key
    /// is not in the map.
    pub fn get_many(&self, keys: &[&str], patterns: &[&str]) -> Result<BTreeMap<String, Value>, Error> {
        let (keys, patterns) = (strings(keys).ok_or(NO_MEMORY)?, strings(patterns).ok_or(NO_MEMORY)?);
        // SAFETY: the store and both arrays of strings are valid. The result is null or a new reference.
        let found = unsafe { Owned::new(SCDynamicStoreCopyMultiple(self.0.as_ptr(), keys.as_ptr(), patterns.as_ptr())) };
        match found.as_ref().map(Value::from_cf) {
            Some(Value::Dict(values)) => Ok(values),
            _ => Err(Error::new("SCDynamicStoreCopyMultiple", SCError())),
        }
    }

    /// Needs root. `value` comes from `plist_from_xml`.
    pub fn set(&self, key: &str, value: &Owned) -> Result<(), Error> {
        let key = string(key).ok_or(NO_MEMORY)?;
        // SAFETY: the store, the key and the property list are valid.
        sc("SCDynamicStoreSetValue", unsafe { SCDynamicStoreSetValue(self.0.as_ptr(), key.as_ptr(), value.as_ptr()) })
    }

    /// Needs root. An absent key is a success.
    pub fn remove(&self, key: &str) -> Result<(), Error> {
        let key = string(key).ok_or(NO_MEMORY)?;
        // SAFETY: the store and the key are valid.
        let removed = unsafe { SCDynamicStoreRemoveValue(self.0.as_ptr(), key.as_ptr()) };
        if removed == 0 && SCError() == NO_KEY { Ok(()) } else { sc("SCDynamicStoreRemoveValue", removed) }
    }
}

/// Calls `changed` on `queue`, `delay` after a change of one of `keys` or of a key that matches one of `patterns`
/// (DESIGN §5.8). All changes in the delay give one call, and no change is lost. `configd` also reports its own restart in
/// this way. The watch lives until the process ends. In `changed`, only copy data and send one message to the main thread.
pub fn watch<F: Fn(&Store) + Send + 'static>(
    keys: &[&str],
    patterns: &[&str],
    queue: Queue,
    delay: Duration,
    changed: F,
) -> Result<(), Error> {
    Watch::start(keys, patterns, queue, delay, changed).map(|_| ())
}

struct Watch<F> {
    queue: Queue,
    delay: i64,
    /// A call of `changed` waits in the queue.
    pending: AtomicBool,
    /// Set before the first callback. Only the queue uses it after that.
    store: OnceCell<Store>,
    changed: F,
}

impl<F: Fn(&Store) + Send + 'static> Watch<F> {
    fn start(keys: &[&str], patterns: &[&str], queue: Queue, delay: Duration, changed: F) -> Result<&'static Self, Error> {
        let (keys, patterns) = (strings(keys).ok_or(NO_MEMORY)?, strings(patterns).ok_or(NO_MEMORY)?);
        let delay = i64::try_from(delay.as_nanos()).unwrap_or(i64::MAX);
        // An error below costs these few bytes one time.
        let watch: &'static Self =
            Box::leak(Box::new(Self { queue, delay, pending: AtomicBool::new(false), store: OnceCell::new(), changed }));
        // SAFETY: `watch` is never freed, and `on_change` casts the pointer back to the same type.
        let store = unsafe { Store::create(Some(Self::on_change), ptr::from_ref(watch).cast_mut().cast()) }?;
        let store = watch.store.get_or_init(|| store).0.as_ptr();
        // SAFETY: the store, both arrays of strings and the queue are valid.
        unsafe {
            sc("SCDynamicStoreSetNotificationKeys", SCDynamicStoreSetNotificationKeys(store, keys.as_ptr(), patterns.as_ptr()))?;
            sc("SCDynamicStoreSetDispatchQueue", SCDynamicStoreSetDispatchQueue(store, queue.as_ptr()))?;
        }
        Ok(watch)
    }

    fn notify(&'static self) {
        if !self.pending.swap(true, Ordering::Relaxed) {
            let when = dispatch_time(0, self.delay); // 0: DISPATCH_TIME_NOW
            // SAFETY: the queue is valid, `self` is never freed, and `fire` casts the pointer back to the same type.
            unsafe { dispatch_after_f(when, self.queue.as_ptr(), ptr::from_ref(self).cast_mut().cast(), Self::fire) }
        }
    }

    /// # Safety
    /// `info` is the leaked `Self` of `start`.
    unsafe extern "C" fn on_change(_store: Ref, _changed_keys: Ref, info: *mut c_void) {
        // SAFETY: the contract of this function. No unique reference to the value exists.
        unsafe { &*info.cast::<Self>() }.notify();
    }

    /// # Safety
    /// `info` is the leaked `Self` of `start`, and this runs on its serial queue.
    unsafe extern "C" fn fire(info: *mut c_void) {
        // SAFETY: the contract of this function. No unique reference to the value exists.
        let watch = unsafe { &*info.cast::<Self>() };
        // Before the read in `changed`: a later change then gives one more call.
        watch.pending.store(false, Ordering::Relaxed);
        if let Some(store) = watch.store.get() {
            (watch.changed)(store);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Addresses</key><array><string>10.75.76.77</string></array>
  <key>InterfaceName</key><string>utun9</string>
  <key>OverridePrimary</key><integer>1</integer>
  <key>PrefixLength</key><array><integer>128</integer></array>
  <key>SupplementalMatchDomains</key><array><string></string></array>
  <key>Flag</key><true/>
  <key>Fraction</key><real>1.5</real>
  <key>Bytes</key><data>AAE=</data>
</dict></plist>"#;

    impl Value {
        /// `None` if the value contains `Other`.
        pub fn to_cf(&self) -> Option<Owned> {
            #[link(name = "CoreFoundation", kind = "framework")]
            unsafe extern "C" {
                fn CFNumberCreate(allocator: Ref, kind: Index, value: *const c_void) -> Ref;
            }
            match self {
                Self::Text(text) => string(text),
                // SAFETY: the pointer is to a valid `i64`, the type that `SINT64` names. The result is a new reference.
                Self::Number(number) => unsafe { Owned::new(CFNumberCreate(ptr::null(), SINT64, ptr::from_ref(number).cast())) },
                Self::List(values) => array(values.iter().map(Self::to_cf)),
                Self::Dict(entries) => {
                    dictionary(&entries.iter().map(|(key, value)| Some((string(key)?, value.to_cf()?))).collect::<Option<Vec<_>>>()?)
                }
                Self::Other => None,
            }
        }
    }

    fn parsed() -> Value {
        Value::from_cf(&plist_from_xml(XML).unwrap())
    }

    #[test]
    fn xml_text_becomes_a_dictionary_of_rust_values() {
        let dict = parsed();
        assert_eq!(dict.dict_str("InterfaceName"), Some("utun9"));
        assert_eq!(dict.dict_strings("Addresses"), Some(vec!["10.75.76.77"]));
        assert_eq!(dict.dict_strings("SupplementalMatchDomains"), Some(vec![""]));
        assert_eq!(dict.get("OverridePrimary"), Some(&Value::Number(1)));
        assert_eq!(dict.get("PrefixLength"), Some(&Value::List(vec![Value::Number(128)])));
        assert_eq!(dict.get("Flag"), Some(&Value::Other));
        assert_eq!(dict.get("Fraction"), Some(&Value::Other));
        assert_eq!(dict.get("Bytes"), Some(&Value::Other));
    }

    #[test]
    fn a_missing_key_and_a_wrong_type_give_nothing() {
        let dict = parsed();
        assert_eq!(dict.get("Router"), None);
        assert_eq!(dict.dict_str("Router"), None);
        assert_eq!(dict.dict_str("OverridePrimary"), None);
        assert_eq!(dict.dict_strings("InterfaceName"), None);
        assert_eq!(dict.dict_strings("PrefixLength"), None);
        assert_eq!(Value::from("text").get("InterfaceName"), None);
    }

    #[test]
    fn a_text_that_is_no_property_list_gives_nothing() {
        assert!(plist_from_xml("").is_none());
        assert!(plist_from_xml("<plist><dict><key>a</key></plist>").is_none());
    }

    #[test]
    fn rust_values_survive_the_way_to_core_foundation_and_back() {
        let inner = Value::Dict(BTreeMap::from([("é\0ü".to_owned(), Value::Number(i64::MIN)), (String::new(), Value::Number(0))]));
        let value = Value::Dict(BTreeMap::from([
            ("list".to_owned(), Value::List(vec!["a\0b".into(), "😀".into(), Value::Number(i64::MAX), inner])),
            ("empty".to_owned(), Value::List(vec![])),
        ]));
        assert_eq!(Value::from_cf(&value.to_cf().unwrap()), value);
        assert!(Value::List(vec![Value::Other]).to_cf().is_none());
    }

    #[test]
    fn a_string_that_is_not_valid_unicode_is_no_text() {
        #[link(name = "CoreFoundation", kind = "framework")]
        unsafe extern "C" {
            fn CFStringCreateWithCharacters(allocator: Ref, characters: *const u16, count: Index) -> Ref;
        }
        let characters = [u16::from(b'a'), 0xd800, u16::from(b'b')];
        // SAFETY: the pointer and the length are of one valid array. The result is a new reference.
        let broken = || unsafe { Owned::new(CFStringCreateWithCharacters(ptr::null(), characters.as_ptr(), 3)) }.unwrap();
        assert_eq!(Value::from_cf(&broken()), Value::Other);
        let as_value = dictionary(&[(string("key").unwrap(), broken())]).unwrap();
        assert_eq!(Value::from_cf(&as_value).get("key"), Some(&Value::Other));
        let as_key = dictionary(&[(broken(), string("value").unwrap())]).unwrap();
        assert_eq!(Value::from_cf(&as_key), Value::Other);
    }

    /// The names and types of the header, as `configd` gets them. That `configd` then removes the keys is [P6].
    #[test]
    fn each_session_asks_for_session_keys() {
        #[link(name = "CoreFoundation", kind = "framework")]
        unsafe extern "C" {
            fn CFEqual(one: Ref, other: Ref) -> u8;
        }
        let expected = plist_from_xml(r#"<plist version="1.0"><dict><key>UseSessionKeys</key><true/></dict></plist>"#).unwrap();
        let options = options().unwrap();
        // SAFETY: both objects are valid during the call.
        assert_eq!(unsafe { CFEqual(options.as_ptr(), expected.as_ptr()) }, 1);
    }

    #[test]
    fn a_result_of_0_is_an_error() {
        assert!(sc("test", 0).is_err() && sc("test", 1).is_ok());
    }

    #[test]
    fn the_live_store_answers_reads_without_root() {
        let store = Store::open().unwrap();
        assert_eq!(store.get_many(&["State:/Ombra/ThisKeyIsAbsent"], &["^State:/Ombra/Absent[0-9]$"]), Ok(BTreeMap::new()));
        // Each running Mac has the loopback interface.
        let interfaces = store.get_many(&["State:/Network/Interface"], &[]).unwrap();
        assert!(interfaces["State:/Network/Interface"].dict_strings("Interfaces").unwrap().contains(&"lo0"));
        // A pattern finds the same key.
        assert_eq!(store.get_many(&[], &["^State:/Network/Interface$"]), Ok(interfaces));
    }

    /// Calls the function that `configd` calls after a change.
    fn change<F: Fn(&Store) + Send + 'static>(watch: &'static Watch<F>) {
        // SAFETY: `watch` is the leaked value of `start`.
        unsafe { Watch::<F>::on_change(ptr::null(), ptr::null(), ptr::from_ref(watch).cast_mut().cast()) }
    }

    #[test]
    fn all_changes_in_the_delay_give_one_call_and_a_later_change_gives_one_more() {
        let queue = Queue::new(c"app.ombra.mac.test").unwrap();
        let (send, calls) = std::sync::mpsc::channel();
        let read = move |store: &Store| send.send(store.get_many(&["State:/Ombra/ThisKeyIsAbsent"], &[])).unwrap();
        let watch =
            Watch::start(&["State:/Ombra/ThisKeyIsAbsent"], &["^State:/Ombra/Absent[0-9]$"], queue, Duration::from_millis(50), read)
                .unwrap();
        for _ in 0..2 {
            (0..100).for_each(|_| change(watch));
            assert_eq!(calls.recv_timeout(Duration::from_secs(5)), Ok(Ok(BTreeMap::new())));
            assert!(calls.recv_timeout(Duration::from_millis(200)).is_err());
        }
    }
}
