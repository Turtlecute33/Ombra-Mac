//! The log of the daemon (DESIGN §5.11): `ombrad.log`, and `detailed.log` while the user wants it.
//!
//! `ombrad.log` never has an account number, an address or a name of a place, a network or a host. This module makes sure of it,
//! and not the code that writes an event: of the core it takes only an ID, and of the daemon only a fixed text, numbers and the
//! fields of `WORDS`. The events come from all threads.

use crate::protocol::{Settings, State, to_json};
use std::{
    fmt::{self, Write as _},
    fs::File,
    io::Write as _,
    mem, panic,
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tracing::{
    Event, Level, Metadata, Subscriber,
    field::{Field, Visit},
    level_filters::LevelFilter,
    span,
};

/// The largest `ombrad.log`. At the limit, a log file is made empty and starts again.
pub const LIMIT: u64 = 512 << 10;
/// The largest `detailed.log`.
pub const DETAILED_LIMIT: u64 = 2 << 20;
/// The early lines in memory. More than a start writes. With a wrong state folder there is never a file, and the first lines have
/// the reason. So the later ones are dropped.
const EARLY_LIMIT: usize = 64 << 10;
/// The longest line. The core can write a full list as one field.
const LINE_LIMIT: usize = 8 << 10;
/// The account number has 20 digits.
const NUMBER: usize = 20;

/// The fields of the daemon that can have a text in `ombrad.log`: only fixed words of our source, never a value of the user, the
/// network or the core. The one exception is `text`, an error of `pfctl` about our own rules (`sys/pf.rs`). In each other field
/// only a number or a bool shows.
const WORDS: [&str; 10] = ["code", "field", "label", "lock", "phase", "problem", "reason", "step", "text", "version"];

/// The two log files. No error of a file stops the daemon, and nobody hears of it (OR-19).
pub struct Log(Mutex<Outputs>);

struct Outputs {
    /// The lines from before `Log::open`.
    early: String,
    short: Option<File>,
    detailed: Option<File>,
}

/// Starts the log and sets the panic hook. `main` calls it one time, before all other work. The first lines stay in memory, because
/// the state folder is not known yet.
pub fn init() -> &'static Log {
    static LOG: Log = Log::new();
    // An error means that there is a subscriber already. The core makes one only in its `logging::init`, which nobody calls.
    let _ = tracing::subscriber::set_global_default(&LOG);
    // Only the place: the message of a panic can have an address or the account number in it.
    panic::set_hook(Box::new(|info| {
        let place = info.location().map_or_else(String::new, |place| format!(" panic {}:{}", place.file(), place.line()));
        LOG.write(Level::ERROR, Some(&place), Some(&place));
    }));
    &LOG
}

impl Log {
    const fn new() -> Self {
        Self(Mutex::new(Outputs { early: String::new(), short: None, detailed: None }))
    }

    /// Writes the early lines into the file of `Files::open_log`, and all later lines too.
    pub fn open(&self, file: File) {
        let mut outputs = self.outputs();
        append(&file, LIMIT, &mem::take(&mut outputs.early));
        outputs.short = Some(file);
    }

    /// Starts `detailed.log` with the file of `Files::open_detailed`, or ends it with `None`. Then call `Files::delete_detailed`.
    pub fn set_detailed(&self, file: Option<File>) {
        self.outputs().detailed = file;
    }

    /// The early lines, if no file has them: the state folder or the file is wrong. Else the text is empty. For the command `log`,
    /// which must also tell the reason of this fault.
    pub fn unsaved(&self) -> String {
        self.outputs().early.clone()
    }

    fn outputs(&self) -> MutexGuard<'_, Outputs> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Writes one line to each file that has a text here.
    fn write(&self, level: Level, short: Option<&str>, detailed: Option<&str>) {
        let time = time(SystemTime::now());
        let [short, detailed] = [short, detailed].map(|text| text.map(|text| line(&format!("{time} {level}{text}"))));
        let mut outputs = self.outputs();
        if let Some(line) = short {
            if let Some(file) = &outputs.short {
                append(file, LIMIT, &line);
            } else if outputs.early.len() + line.len() <= EARLY_LIMIT {
                outputs.early += &line;
            }
        }
        if let (Some(line), Some(file)) = (detailed, &outputs.detailed) {
            append(file, DETAILED_LIMIT, &line);
        }
    }
}

/// Adds the text. If the file would be larger than its limit, it is made empty first.
fn append(mut file: &File, limit: u64, text: &str) {
    let fits = file.metadata().is_ok_and(|data| u64::try_from(text.len()).is_ok_and(|length| data.len() + length <= limit));
    if fits || file.set_len(0).is_ok() {
        let _ = file.write_all(text.as_bytes());
    }
}

/// One line for a file: no control character, so that no value can make a line of its own, and no run of digits that can be an
/// account number. The core hides the number in its types. This is the second net (N15).
fn line(text: &str) -> String {
    let (mut line, mut digits) = (String::with_capacity(text.len() + 1), 0);
    for c in text.chars() {
        digits = if c.is_ascii_digit() { digits + 1 } else { 0 };
        if digits == NUMBER {
            line.truncate(line.len() + 1 - NUMBER);
            line += "(number)";
        }
        if digits < NUMBER {
            line.push(if c.is_control() { ' ' } else { c });
        }
    }
    line.truncate(line.floor_char_boundary(LINE_LIMIT));
    line + "\n"
}

/// The time in UTC, as `2026-12-24T10:11:12.345Z`. Not from `libc`: it reads a file for this, and the profile denies it.
fn time(now: SystemTime) -> String {
    let now = now.duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO);
    let (days, second) = (now.as_secs() / 86_400, now.as_secs() % 86_400);
    // The years start on 1 March here, so that a leap day is the last day of its year. 719468 days are from 1 March of the year 0
    // to 1970, and 146097 days are 400 years.
    let (cycle, day) = ((days + 719_468) / 146_097, (days + 719_468) % 146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    // The five months from March to July have 153 days, and so have the next five.
    let month = (5 * day + 2) / 153;
    let day = day - (153 * month + 2) / 5 + 1;
    let (month, next) = if month < 10 { (month + 3, 0) } else { (month - 9, 1) };
    let (hour, minute, second, ms) = (second / 3600, second / 60 % 60, second % 60, now.subsec_millis());
    format!("{:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{ms:03}Z", 400 * cycle + year + next)
}

impl Subscriber for &'static Log {
    /// No span: the lines do not name them. No DEBUG and no TRACE: they come for each packet, and can have more than the types hide.
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.is_event() && *metadata.level() <= Level::INFO
    }

    fn max_level_hint(&self) -> Option<LevelFilter> {
        Some(LevelFilter::INFO)
    }

    fn event(&self, event: &Event<'_>) {
        let (level, target) = (*event.metadata().level(), event.metadata().target());
        let short = if target.split("::").next() == Some(env!("CARGO_CRATE_NAME")) {
            Some(Text::of(event, false))
        } else {
            // Of the core and its crates only the ID: each other field and the message can have an address.
            (level <= Level::WARN).then(|| format!(" {target} {}", Id::of(event)))
        };
        // In its own statement: the text comes from code of the core. It must not run while the files are locked.
        let detailed = self.outputs().detailed.is_some();
        let detailed = detailed.then(|| format!(" {target}{}", Text::of(event, true)));
        if short.is_some() || detailed.is_some() {
            self.write(level, short.as_deref(), detailed.as_deref());
        }
    }

    fn new_span(&self, _: &span::Attributes<'_>) -> span::Id {
        span::Id::from_u64(1)
    }

    fn record(&self, _: &span::Id, _: &span::Record<'_>) {}
    fn record_follows_from(&self, _: &span::Id, _: &span::Id) {}
    fn enter(&self, _: &span::Id) {}
    fn exit(&self, _: &span::Id) {}
}

/// The message, then each field as ` name=value`.
struct Text {
    /// For `detailed.log`. Else a text that is not in `WORDS` is hidden.
    all: bool,
    text: String,
}

impl Text {
    fn of(event: &Event<'_>, all: bool) -> String {
        let mut text = Self { all, text: String::new() };
        event.record(&mut text);
        text.text
    }

    /// Adds one field. The error of a `Debug` code leaves a part of its text.
    fn add(&mut self, field: &Field, value: fmt::Arguments<'_>) {
        let _ = write!(self.text, " {field}={value}");
    }
}

impl Visit for Text {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        if field.name() == "message" {
            let _ = write!(self.text, " {value:?}");
        } else if self.all || WORDS.contains(&field.name()) {
            self.add(field, format_args!("{value:?}"));
        } else {
            self.add(field, format_args!("(hidden)"));
        }
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        // Without quotation marks.
        self.record_debug(field, &format_args!("{value}"));
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        self.add(field, format_args!("{value}"));
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.add(field, format_args!("{value}"));
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        self.add(field, format_args!("{value}"));
    }
}

/// The `message_id` of an event of the core: a unique string in its source.
struct Id(Option<String>);

impl Id {
    /// Without a `message_id`: the name of the event, which has its source file and line.
    fn of(event: &Event<'_>) -> String {
        let mut id = Self(None);
        event.record(&mut id);
        id.0.unwrap_or_else(|| event.metadata().name().to_owned())
    }
}

impl Visit for Id {
    fn record_debug(&mut self, _: &Field, _: &dyn fmt::Debug) {}

    fn record_str(&mut self, field: &Field, value: &str) {
        // The core has IDs of 8 and 9 letters and digits. So no address and no account number passes here.
        if field.name() == "message_id" && matches!(value.len(), 1..=10) && value.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
            self.0 = Some(value.to_owned());
        }
    }
}

/// In place of the detailed log, for a user who must not read it (N14, N15). It starts as the part that `Files::read_log` adds.
pub const NOT_YOURS: &str = "\ndetailed.log\nonly the user who logged in to the account can read it\n";

/// The lines before the text of `Files::read_log` in the answer to the command `log`. It has no account number, address or place, and
/// of the settings that can name one only if they have their default.
pub fn head(state: &State) -> String {
    fn word(value: &impl serde::Serialize) -> String {
        to_json(value).trim_matches('"').to_owned()
    }
    let (settings, default) = (&state.settings, Settings::default());
    let changed = |same| if same { "default" } else { "changed" };
    [
        ("ombrad", env!("CARGO_PKG_VERSION").to_owned()),
        ("phase", word(&state.phase)),
        ("lock", word(&state.lock)),
        ("problem", word(&state.problem)),
        ("oldFlows", word(&state.old_flows)),
        ("online", word(&state.online)),
        ("strict", word(&settings.strict)),
        ("transport", word(&settings.transport)),
        ("entry", changed(settings.entry == default.entry).to_owned()),
        ("dns", changed(settings.dns == default.dns).to_owned()),
        ("sniHost", changed(settings.sni_host == default.sni_host).to_owned()),
    ]
    .iter()
    .map(|(name, value)| format!("{name} {value}\n"))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        files::{
            Files,
            tests::{Temp, user},
        },
        sys::fake::log_of,
    };
    use std::{
        env, fs,
        net::{IpAddr, Ipv4Addr},
        path::Path,
        process::Command,
        thread,
    };
    use tracing::{debug, error, info, warn};

    /// Made up, with the right check digit.
    const ACCOUNT: &str = "12345678901234567895";
    const ACCOUNT_AS_NUMBER: u64 = 12_345_678_901_234_567_895;
    const ADDRESS: IpAddr = IpAddr::V4(Ipv4Addr::new(198, 51, 100, 7));
    const PLACE: &str = "Gothenburg";
    const HOST: &str = "cdn.example.org";

    /// A log that only this thread uses.
    fn new_log() -> &'static Log {
        // Makes the second subscriber, without which another thread can turn an event off for this one.
        log_of(|| ());
        Box::leak(Box::new(Log::new()))
    }

    fn write_to<T>(log: &'static Log, body: impl FnOnce() -> T) -> T {
        tracing::subscriber::with_default(log, body)
    }

    /// The lines without their time.
    fn lines(text: &str) -> Vec<&str> {
        assert!(text.ends_with('\n'));
        text.lines()
            .map(|line| {
                let (time, line) = line.split_once(' ').unwrap();
                assert!(time.len() == 24 && time.starts_with("20") && time.ends_with('Z'), "{time}");
                line
            })
            .collect()
    }

    /// Each kind of event, with an account number, an address, a place and a host in each part that can have a text.
    fn write_each_kind() {
        const CORE: &str = "obscuravpn_client::quicwg";
        // The daemon. A formatted message is refused by the search below, so it only has the number here.
        info!(n = 7, packets = -1, strict = true, reason = "start", "lock");
        warn!(step = "pf_load", code = 5, account = ACCOUNT, address = %ADDRESS, place = PLACE, host = ?HOST, "failed");
        error!(number = ACCOUNT_AS_NUMBER, problem = ?crate::protocol::Code::NoRelay, "number {ACCOUNT}");
        info!(text = "line\nWARN false line\u{1b}[31m");
        // The core and its crates.
        warn!(target: CORE, message_id = "W6fhvnSf", account = ACCOUNT, address = %ADDRESS, place = PLACE, host = ?HOST, "{ACCOUNT} {ADDRESS}");
        error!(target: "quinn_proto::connection", address = %ADDRESS, "no answer of {ADDRESS} for {ACCOUNT}");
        for id in [ACCOUNT, "2001:db8::", "", "Gothenburg1"] {
            error!(target: CORE, message_id = id, "{ADDRESS}");
        }
        info!(target: CORE, message_id = "rrnKY3lZ", address = %ADDRESS, "connected to {PLACE}\nas {ACCOUNT}{ACCOUNT}");
        debug!(target: CORE, message_id = "aaaaaaaa", "{ADDRESS}");
        // A name that only starts as ours.
        warn!(target: "ombrad2::x", message_id = "bbbbbbbb", step = PLACE, "{ADDRESS}");
        tracing::info_span!("span", address = %ADDRESS).in_scope(|| info!(target: "ombrad", "in a span"));
    }

    #[test]
    fn the_log_has_no_address_no_name_and_no_account_number_of_any_event() {
        let temp = Temp::new();
        let (files, log) = (temp.open().unwrap(), new_log());
        log.open(files.open_log().unwrap());
        write_to(log, write_each_kind);
        let text = files.read_log(true);
        for private in [ACCOUNT, "198.51", "2001:", PLACE, HOST, "1234567890"] {
            assert!(!text.contains(private), "{private}: {text}");
        }
        let lines = lines(&text);
        let without_id = |line: &str, target: &str| {
            line.strip_prefix(&format!("ERROR {target} event src/log.rs:")).is_some_and(|number| number.parse::<u32>().is_ok())
        };
        assert_eq!(
            lines[..5],
            [
                "INFO lock n=7 packets=-1 strict=true reason=start",
                "WARN failed step=pf_load code=5 account=(hidden) address=(hidden) place=(hidden) host=(hidden)",
                "ERROR number (number) number=(number) problem=NoRelay",
                "INFO text=line WARN false line [31m",
                "WARN obscuravpn_client::quicwg W6fhvnSf",
            ]
        );
        assert!(without_id(lines[5], "quinn_proto::connection"), "{}", lines[5]);
        assert!(lines[6..10].iter().all(|line| without_id(line, "obscuravpn_client::quicwg")), "{lines:?}");
        assert_eq!(lines[10..], ["WARN ombrad2::x bbbbbbbb", "INFO in a span"]);
    }

    #[test]
    fn the_detailed_log_has_all_fields_from_info_on_but_never_the_account_number() {
        let temp = Temp::new();
        let (files, log) = (temp.open().unwrap(), new_log());
        write_to(log, || info!("before"));
        log.set_detailed(Some(files.open_detailed().unwrap()));
        write_to(log, write_each_kind);
        let text = fs::read_to_string(temp.file("detailed.log")).unwrap();
        assert!(!text.contains("1234567890"), "{text}");
        let lines = lines(&text);
        assert_eq!(lines.len(), 13, "{lines:?}");
        assert_eq!(
            [lines[1], lines[2], lines[4], lines[10]],
            [
                "WARN ombrad::log::tests failed step=pf_load code=5 account=(number) address=198.51.100.7 place=Gothenburg host=\"cdn.example.org\"",
                "ERROR ombrad::log::tests number (number) number=(number) problem=NoRelay",
                "WARN obscuravpn_client::quicwg (number) 198.51.100.7 message_id=W6fhvnSf account=(number) address=198.51.100.7 \
                 place=Gothenburg host=\"cdn.example.org\"",
                "INFO obscuravpn_client::quicwg connected to Gothenburg as (number) message_id=rrnKY3lZ address=198.51.100.7",
            ]
        );

        // Off: no line more, and the file can go.
        log.set_detailed(None);
        write_to(log, write_each_kind);
        assert_eq!(fs::read_to_string(temp.file("detailed.log")).unwrap(), text);
        files.delete_detailed().unwrap();
        write_to(log, write_each_kind);
        assert!(!temp.file("detailed.log").exists());
    }

    #[test]
    fn the_early_lines_stay_in_memory_until_the_file_is_open_and_the_first_ones_win() {
        let temp = Temp::new();
        let (files, log) = (temp.open().unwrap(), new_log());
        files.open_log().unwrap().write_all(b"2026-12-24T10:11:12.345Z old\n").unwrap();
        write_to(log, || {
            warn!(step = "first", "failed");
            for n in 0..2000 {
                info!(n, "early");
            }
        });
        let early = log.unsaved();
        assert!(early.len() <= EARLY_LIMIT && early.len() > EARLY_LIMIT - 100);
        assert_eq!(lines(&early)[0], "WARN failed step=first");
        log.open(files.open_log().unwrap());
        write_to(log, || info!("late"));
        assert_eq!(log.unsaved(), "");
        let text = files.read_log(false);
        assert_eq!(text.strip_prefix("2026-12-24T10:11:12.345Z old\n").unwrap().split_at(early.len()).0, early);
        assert_eq!(lines(&text).last(), Some(&"INFO late"));
    }

    /// The limit counts what is in the file already.
    #[test]
    fn at_its_limit_a_log_file_starts_again() {
        for (name, limit) in [("ombrad.log", 512 << 10), ("detailed.log", 2 << 20)] {
            let temp = Temp::new();
            let (files, log) = (temp.open().unwrap(), new_log());
            fs::write(temp.file(name), vec![b'x'; limit - 300]).unwrap();
            match name {
                "ombrad.log" => log.open(files.open_log().unwrap()),
                _ => log.set_detailed(Some(files.open_detailed().unwrap())),
            }
            let size = || usize::try_from(fs::metadata(temp.file(name)).unwrap().len()).unwrap();
            let line = "y".repeat(100);
            write_to(log, || info!(text = line, "one"));
            assert!(size() > limit - 300 && size() <= limit);
            write_to(log, || (info!(text = line, "two"), info!(text = line, "three")));
            let text = fs::read_to_string(temp.file(name)).unwrap();
            assert!(!text.contains("xx") && text.contains(" three text=yyy") && text.len() < 400, "{}", text.len());

            // A line is never longer than the limit of a line, also with characters of more than one byte.
            write_to(log, || info!(text = "\u{20ac}".repeat(1 << 20), "long"));
            assert!(size() < 400 + LINE_LIMIT + 1, "{}", size());
            assert!(fs::read_to_string(temp.file(name)).unwrap().ends_with("\u{20ac}\n"));
        }
    }

    #[test]
    fn a_file_that_cannot_be_written_changes_nothing() {
        let temp = Temp::new();
        let (files, log) = (temp.open().unwrap(), new_log());
        files.open_log().unwrap();
        log.open(File::open(temp.file("ombrad.log")).unwrap());
        write_to(log, || warn!("lost"));
        assert_eq!(files.read_log(false), "");
    }

    #[test]
    fn a_run_of_20_digits_is_no_text_of_a_line() {
        for (text, clean) in [
            ("1234567890123456789", "1234567890123456789"),
            ("a12345678901234567895b", "a(number)b"),
            ("12345678901234567895", "(number)"),
            ("123456789012345678951234", "(number)"),
            ("\u{e8}12345678901234567895 1234567890 12345678901234567895", "\u{e8}(number) 1234567890 (number)"),
            ("https://example.com/#12345678901234567895?x=1", "https://example.com/#(number)?x=1"),
        ] {
            assert_eq!(line(text), format!("{clean}\n"));
        }
    }

    #[test]
    fn the_time_is_utc_and_knows_the_leap_years() {
        for (seconds, text) in [
            (0, "1970-01-01T00:00:00.000Z"),
            (68_169_599, "1972-02-28T23:59:59.000Z"),
            (68_169_600, "1972-02-29T00:00:00.000Z"),
            (68_256_000, "1972-03-01T00:00:00.000Z"),
            (951_782_400, "2000-02-29T00:00:00.000Z"),
            (1_798_107_072, "2026-12-24T10:11:12.000Z"),
            (1_798_761_599, "2026-12-31T23:59:59.000Z"),
            (4_107_542_400, "2100-03-01T00:00:00.000Z"),
        ] {
            assert_eq!(time(UNIX_EPOCH + Duration::from_secs(seconds)), text);
        }
        assert_eq!(time(UNIX_EPOCH + Duration::from_micros(1_798_107_072_345_999)), "2026-12-24T10:11:12.345Z");
        assert_eq!(time(UNIX_EPOCH - Duration::from_secs(1)), "1970-01-01T00:00:00.000Z");
        // Each day of 140 years comes after the day before it, and no month has a day that `date` does not have.
        let days: Vec<_> = (0..51_135).map(|day| time(UNIX_EPOCH + Duration::from_secs(day * 86_400))[..10].to_owned()).collect();
        assert!(days.is_sorted() && days.last().unwrap() == "2110-01-01");
        assert!(days.windows(2).all(|two| two[0] != two[1]));
    }

    const CHILD: &str = "OMBRAD_TEST_LOG_FOLDER";

    /// Only a child of the next test does something here, because the subscriber and the hook are for the full process.
    #[test]
    fn a_child_process_starts_the_log_and_panics() {
        /// The core can write an event while the text of another one is made.
        struct Noisy;
        impl fmt::Debug for Noisy {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                warn!(step = "inner");
                f.write_str("noisy")
            }
        }
        let Some(folder) = env::var_os(CHILD) else { return };
        let files = Files::open(Path::new(&folder), user()).unwrap();
        let log = init();
        info!("early");
        log.open(files.open_log().unwrap());
        log.set_detailed(Some(files.open_detailed().unwrap()));
        thread::spawn(|| info!("thread")).join().unwrap();
        info!(value = ?Noisy, "outer");
        panic!("{ACCOUNT} {ADDRESS}");
    }

    #[test]
    fn all_threads_write_to_the_log_and_a_panic_gives_only_its_place() {
        let temp = Temp::new();
        let output = Command::new(env::current_exe().unwrap())
            .args(["--exact", "log::tests::a_child_process_starts_the_log_and_panics"])
            .env(CHILD, temp.state())
            .output()
            .unwrap();
        assert!(!output.status.success());
        let output = String::from_utf8([output.stdout, output.stderr].concat()).unwrap();
        assert!(!output.contains(ACCOUNT) && !output.contains("198.51"), "{output}");
        let texts = ["ombrad.log", "detailed.log"].map(|name| fs::read_to_string(temp.file(name)).unwrap());
        let [short, detailed] = texts.each_ref().map(|text| lines(text));
        assert_eq!(short[..2], ["INFO early", "INFO thread"]);
        assert!(short.contains(&"WARN step=inner") && short.contains(&"INFO outer value=(hidden)"), "{short:?}");
        assert!(detailed.contains(&"INFO ombrad::log::tests outer value=noisy"), "{detailed:?}");
        for last in [short.last(), detailed.last()] {
            let line = last.unwrap().strip_prefix("ERROR panic src/log.rs:").unwrap();
            assert!(line.parse::<u32>().is_ok(), "{line}");
        }
    }

    /// The text of `head` for each state of the fixture, which has places, addresses, servers and hosts.
    #[test]
    fn the_first_lines_of_the_answer_have_no_value_of_a_setting_that_names_something() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!("../../fixtures/ipc.json")).unwrap();
        let state = |name: &str| -> State { serde_json::from_value(fixture["states"][name].clone()).unwrap() };
        let start = format!("ombrad {}\n", env!("CARGO_PKG_VERSION"));
        assert_eq!(
            head(&state("connecting")),
            start.clone()
                + "phase connecting\nlock ok\nproblem noRelay\noldFlows false\nonline true\nstrict true\ntransport speed\n\
                   entry changed\ndns changed\nsniHost changed\n"
        );
        assert_eq!(
            head(&state("off")),
            start
                + "phase off\nlock off\nproblem null\noldFlows false\nonline true\nstrict false\ntransport stealth\n\
                   entry default\ndns default\nsniHost default\n"
        );
        for name in fixture["states"].as_object().unwrap().keys() {
            let text = head(&state(name));
            assert_eq!(text.lines().count(), 11);
            for private in ["relay-1", "exit-1", "192.0.2", "2001:", "198.51", "example", "SE", "got", "1798"] {
                assert!(!text.contains(private), "{name}: {text}");
            }
        }
    }

    /// `ombrad.log` takes the message of the daemon as it is. So no message of our source can have a value in it: each value is a
    /// field, and `WORDS` decides. The macros have their full name, so that this search finds each one.
    ///
    /// The text of a message of the app must not be such a value, because `line` hides only a full account number (AN-7). So the two
    /// files that have this text write no line, and only `sys/pf.rs` uses the word `text`.
    #[test]
    fn each_message_of_the_daemon_is_a_fixed_text() {
        let mut folders = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
        let (mut events, mut texts) = (0, 0);
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                    continue;
                }
                let source = fs::read_to_string(&path).unwrap();
                let source = source.split("#[cfg(test)]\nmod tests").next().unwrap();
                let source = source.split("#[cfg(test)]\npub mod tests").next().unwrap();
                for (at, name) in ["error!(", "warn!(", "info!(", "event!("].iter().flat_map(|name| source.match_indices(name)) {
                    let (before, after) = (&source[..at], &source[at + name.len()..]);
                    assert!(before.ends_with("tracing::"), "{}: {name}", path.display());
                    assert!(!path.ends_with("src/ipc.rs") && !path.ends_with("src/protocol.rs"), "{}: {name}", path.display());
                    let mut depth = 1;
                    let end = after.find(|c| {
                        depth += i32::from(c == '(') - i32::from(c == ')');
                        depth == 0
                    });
                    let arguments = &after[..end.unwrap()];
                    assert!(!arguments.contains('{'), "{}: {arguments}", path.display());
                    // Without the fixed texts between quotation marks. Also a value with this name, in each other field.
                    let mut names = arguments.split('"').step_by(2).flat_map(|part| part.split(|c: char| !c.is_alphanumeric() && c != '_'));
                    if names.any(|name| name == "text") {
                        assert!(path.ends_with("sys/pf.rs"), "{}: {arguments}", path.display());
                        texts += 1;
                    }
                    events += 1;
                }
            }
        }
        assert!(events > 5 && texts == 1, "{events} {texts}");
    }
}
