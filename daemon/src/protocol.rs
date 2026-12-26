//! The IPC contract with the app (DESIGN §7.4 to §7.6). One message is one JSON text. `fixtures/ipc.json` has an example of
//! each message, for the tests of Rust and Swift. This file uses no other module of the daemon, and it does no work: it has the
//! types, their JSON, and the check of each value that comes in. From the core it takes only the predicate of the hosting rules.
//!
//! `cfg_attr(test, …)`: only the tests read a reply. The daemon has no parser for its own output.

use obscuravpn_client::hosting::HostingRules;
use serde::{Deserialize, Serialize, Serializer, de::DeserializeOwned};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    net::IpAddr,
    ops::RangeInclusive,
    slice,
};

/// The largest message to the daemon in bytes (DESIGN §7.6). The shim tests it first (DESIGN §7.2).
const MAX_MESSAGE: usize = 4096;
// The limits of the settings (DESIGN §7.4.4).
const SPEED_MTU: RangeInclusive<u16> = 1280..=1420;
const KEY_AGES: [u32; 3] = [30, 1, 0];
const MAX_DNS_SERVERS: usize = 8;
/// `Control` refuses one more pin of a relay with `invalidValue`.
pub const MAX_PINNED_RELAYS: usize = 64;

// ---- The values of both directions (DESIGN §7.4.1). ----

/// The choice of an exit or of an entry relay. Its position in a message says which list it means (N16). The codes are opaque:
/// the daemon compares them as they come. In JSON: `{}`, `{"country"}`, `{"country","city"}` or `{"id"}`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "PlaceJson", into = "PlaceJson")]
pub enum Place {
    /// Quick Connect as an exit, Fastest as an entry relay.
    #[default]
    Any,
    Country(String),
    City(City),
    /// One server or one relay, by its ID.
    One(String),
}

impl Place {
    /// Is the place in this list? `Any` always is, also in an empty list. The caller decides what an empty list means: for
    /// `connect` and `set` it is "no list yet", and then there is no check.
    pub fn is_in<H: Host>(&self, list: &[H]) -> bool {
        match self {
            Self::Any => true,
            Self::Country(country) => list.iter().any(|host| host.country() == country),
            Self::City(City { country, city }) => list.iter().any(|host| host.country() == country && host.city() == city),
            Self::One(id) => list.iter().any(|host| host.id() == id),
        }
    }
}

/// The JSON of `Place`. Each other combination of fields is refused.
#[derive(Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum PlaceJson {
    Any {},
    Country { country: String },
    City(City),
    One { id: String },
}

impl From<PlaceJson> for Place {
    fn from(json: PlaceJson) -> Self {
        match json {
            PlaceJson::Any {} => Self::Any,
            PlaceJson::Country { country } => Self::Country(country),
            PlaceJson::City(city) => Self::City(city),
            PlaceJson::One { id } => Self::One(id),
        }
    }
}

impl From<Place> for PlaceJson {
    fn from(place: Place) -> Self {
        match place {
            Place::Any => Self::Any {},
            Place::Country(country) => Self::Country { country },
            Place::City(city) => Self::City(city),
            Place::One(id) => Self::One { id },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct City {
    pub country: String,
    pub city: String,
}

/// One exit server, from `OneExit` of the API.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(Deserialize), serde(deny_unknown_fields))]
pub struct Server {
    pub id: String,
    pub country: String,
    pub city: String,
    /// The name of the city.
    pub name: String,
    /// The name of the server at its provider (`provider_id`).
    pub server: String,
    pub provider: String,
    /// The page of this server (`provider_url`). Text from the API: the app opens it only if it starts with `https://`.
    pub page: String,
    /// The page of the provider (`provider_homepage_url`). As `page`.
    pub home: String,
    /// The data centre.
    pub site: u32,
    pub tier: u8,
    /// The hosting company, from the table of the core. `None`: not known.
    pub hosting: Option<String>,
}

/// One entry relay, from `OneRelay` of the API. Its certificate and its `preferred_exits` stay in the daemon.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(Deserialize), serde(deny_unknown_fields))]
pub struct Relay {
    pub id: String,
    pub country: String,
    pub city: String,
    /// The name of the city.
    pub name: String,
    pub address: IpAddr,
    pub ports: Vec<u16>,
    /// As in `Server`.
    pub hosting: Option<String>,
}

/// What `Place` needs of a list entry. So one check is for exits and relays.
pub trait Host {
    fn id(&self) -> &str;
    fn country(&self) -> &str;
    fn city(&self) -> &str;
}

impl Host for Server {
    fn id(&self) -> &str {
        &self.id
    }
    fn country(&self) -> &str {
        &self.country
    }
    fn city(&self) -> &str {
        &self.city
    }
}

impl Host for Relay {
    fn id(&self) -> &str {
        &self.id
    }
    fn country(&self) -> &str {
        &self.country
    }
    fn city(&self) -> &str {
        &self.city
    }
}

/// The tunnel protocol that the user chose. The daemon never changes it by itself (EX-141).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Transport {
    /// WireGuard in QUIC.
    #[default]
    Stealth,
    /// Plain WireGuard over UDP.
    Speed,
    /// WireGuard in TLS over TCP.
    TcpTls,
}

// ---- Commands (DESIGN §7.4.2). ----

/// Which list a `Pin` is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Side {
    Exit,
    Entry,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum What {
    Account,
    Lists,
}

/// The 16 commands. The braces are necessary: for a variant without them, serde accepts unknown fields. `Debug` hides the
/// account number, but not a place or a DNS server: never log a request (DESIGN §5.11).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase", deny_unknown_fields)]
pub enum Request {
    Hello {},
    /// Without `exit`: the last used choice.
    Connect {
        exit: Option<Place>,
    },
    Disconnect {},
    Login {
        account: AccountNumber,
    },
    Logout {},
    CreateAccount {
        referral: bool,
    },
    EndNewAccount {},
    AccountNumber {},
    DeleteAccount {},
    /// Never empty. `Settings::with` checks the values.
    Set(Change),
    /// The kind of the place is not checked: a city for `Exit`, one relay for `Entry`, all else is `invalidValue`.
    Pin {
        side: Side,
        place: Place,
        on: bool,
    },
    Refresh {
        what: What,
    },
    RotateKey {},
    Traffic {},
    Trial {},
    Log {
        detailed: bool,
    },
}

impl Request {
    /// The only way to read a message. The account number of a `Login` that comes out has passed the local test, so a typing
    /// error makes no network call. The code is the reply for the app. The text of a wrong message never goes to the log.
    pub fn decode(json: &str) -> Result<Self, Code> {
        // serde also reads a command from a list, and there it finds no unknown field (IP-3).
        if json.len() > MAX_MESSAGE || !json.trim_start().starts_with('{') {
            return Err(Code::Other);
        }
        match serde_json::from_str(json).map_err(|_| Code::Other)? {
            Self::Login { account } if !account.is_valid() => Err(Code::InvalidAccount),
            Self::Set(change) if change == Change::default() => Err(Code::Other),
            request => Ok(request),
        }
    }
}

/// A secret (DESIGN §5.10). It has no `Display` and no `Serialize`, and `Debug` does not show it. Only `Reply::Number` writes it.
#[derive(Clone, PartialEq, Eq, Deserialize)]
pub struct AccountNumber(String);

impl AccountNumber {
    /// A new number for `createAccount` (DESIGN §5.3.4). `None`: the kernel gave no random bytes. Then make no account.
    pub fn random() -> Option<Self> {
        loop {
            let mut draw = [0; 8];
            // SAFETY: the kernel writes 8 bytes into the array, which has this size.
            if unsafe { libc::getentropy(draw.as_mut_ptr().cast(), draw.len()) } != 0 {
                return None;
            }
            if let Some(number) = Self::from_draw(u64::from_ne_bytes(draw)) {
                return Some(number);
            }
        }
    }

    /// 19 digits and their check digit. `None` for a draw of 10^19 or more, about each second one: a division would give some
    /// numbers a larger chance.
    fn from_draw(draw: u64) -> Option<Self> {
        if draw >= 10_u64.pow(19) {
            return None;
        }
        (0..10).map(|check| Self(format!("{draw:019}{check}"))).find(Self::is_valid)
    }

    /// Only for the call of the core that needs the number.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// 20 digits, and the last one is a Verhoeff check digit. Source: the text of `AccountId` in `src/types.rs`, and
    /// `examples/gen_id.rs`, of the crate `obscuravpn-api` at the revision that the core uses (e94483e).
    fn is_valid(&self) -> bool {
        self.0.len() == 20 && self.0.bytes().all(|byte| byte.is_ascii_digit()) && verhoeff(self.0.bytes().map(|byte| byte - b'0'))
    }
}

impl fmt::Debug for AccountNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AccountNumber(…)")
    }
}

/// True if the last digit is the Verhoeff check digit of the digits before it. From the right, the digit at place `n` goes `n`
/// times through `STEP`. The results are then multiplied in the group of the turns (0 to 4) and mirrors (5 to 9) of a
/// pentagon. The product must be 0.
fn verhoeff(digits: impl DoubleEndedIterator<Item = u8>) -> bool {
    const STEP: [u8; 10] = [1, 5, 7, 6, 2, 8, 3, 0, 9, 4];
    let multiply = |a: u8, b: u8| match (a < 5, b < 5) {
        (true, true) => (a + b) % 5,
        (true, false) => 5 + (a + b) % 5,
        (false, true) => 5 + (a - b) % 5,
        (false, false) => (5 + a - b) % 5,
    };
    let product = digits
        .rev()
        .enumerate()
        .fold(0, |product, (place, digit)| multiply(product, (0..place).fold(digit, |digit, _| STEP[usize::from(digit)])));
    product == 0
}

// ---- Settings (DESIGN §7.4.4, §5.9). ----

/// The settings of the user. The daemon is their only owner. It is also the content of `settings.json`. The defaults are those
/// of the official app: open local network, no strict mode.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(Deserialize), serde(deny_unknown_fields))]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub entry: Place,
    pub transport: Transport,
    /// Only for Stealth, as `small_mtu`.
    pub padding: bool,
    pub small_mtu: bool,
    /// Only for Speed.
    pub speed_mtu: u16,
    pub hosting: Hosting,
    /// Local network access. It has no effect in strict mode.
    pub lan: bool,
    pub strict: bool,
    /// The wish survives a restart of the Mac (DESIGN §4.4.2).
    pub kill_switch: bool,
    /// Only the app reads it.
    pub connect_at_launch: bool,
    pub dns: Dns,
    pub detailed_log: bool,
    /// Empty: the default of the core (N17).
    pub sni_host: String,
    /// The age limit of the WireGuard key in days. 0: a new key at each connect.
    pub key_age: u32,
    /// IDs of relays, in the order of pinning. Only `pin` changes them.
    pub pinned_relays: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            entry: Place::Any,
            transport: Transport::Stealth,
            padding: true,
            small_mtu: false,
            speed_mtu: *SPEED_MTU.start(),
            hosting: Hosting::default(),
            lan: true,
            strict: false,
            kill_switch: false,
            connect_at_launch: false,
            dns: Dns::default(),
            detailed_log: false,
            sni_host: String::new(),
            key_age: KEY_AGES[0],
            pinned_relays: Vec::new(),
        }
    }
}

/// The fields of one `set`: those of `Settings` without `pinned_relays`. `None` does not change its setting.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Change {
    pub entry: Option<Place>,
    pub transport: Option<Transport>,
    pub padding: Option<bool>,
    pub small_mtu: Option<bool>,
    pub speed_mtu: Option<u16>,
    /// Always the full value.
    pub hosting: Option<Hosting>,
    pub lan: Option<bool>,
    pub strict: Option<bool>,
    pub kill_switch: Option<bool>,
    pub connect_at_launch: Option<bool>,
    pub dns: Option<Dns>,
    pub detailed_log: Option<bool>,
    pub sni_host: Option<String>,
    pub key_age: Option<u32>,
}

/// Which hosting companies the entry relay and the exit can be at (EX-203, patch P53 of the core). The core enforces it, and a
/// server with no known company does not pass a rule of its hop. The default is no rule.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Hosting {
    /// The two hops must be at two different companies.
    pub different: bool,
    pub excluded_entry: BTreeSet<String>,
    pub excluded_exit: BTreeSet<String>,
}

/// The DNS choice (DESIGN §5.6). The servers and the lists keep their values in each mode, and only one mode uses each of them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dns {
    pub mode: DnsMode,
    pub servers: Vec<IpAddr>,
    pub block: BlockLists,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DnsMode {
    /// The servers of the core, with the block lists.
    #[default]
    Obscura,
    /// `Dns::servers`.
    Custom,
    /// No server of ours: a DNS profile of the user answers.
    System,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlockLists {
    pub ads: bool,
    pub trackers: bool,
    pub malware: bool,
    pub adult: bool,
    pub gambling: bool,
    pub social: bool,
}

impl Settings {
    /// These settings with the change. `Err(Code::InvalidValue)`: one value is not permitted, and nothing changes. An empty
    /// `relays` means that no list exists: then each `entry` is good. The stored `entry` is not checked again, because the service
    /// can remove a relay, and a change of another field must still work.
    ///
    /// A stricter hosting rule needs both lists and a route that is left, so nobody can exclude all companies. A looser one is
    /// always good: it is the way out when new lists leave no route.
    pub fn with(&self, change: &Change, exits: &[Server], relays: &[Relay]) -> Result<Self, Code> {
        let entry_is_known = change.entry.as_ref().is_none_or(|entry| relays.is_empty() || entry.is_in(relays));
        // Without `..`: a new field of `Change` does not compile until it is here.
        let Change {
            entry,
            transport,
            padding,
            small_mtu,
            speed_mtu,
            hosting,
            lan,
            strict,
            kill_switch,
            connect_at_launch,
            dns,
            detailed_log,
            sni_host,
            key_age,
        } = change.clone();
        let new = Self {
            entry: entry.unwrap_or_else(|| self.entry.clone()),
            transport: transport.unwrap_or(self.transport),
            padding: padding.unwrap_or(self.padding),
            small_mtu: small_mtu.unwrap_or(self.small_mtu),
            speed_mtu: speed_mtu.unwrap_or(self.speed_mtu),
            hosting: hosting.unwrap_or_else(|| self.hosting.clone()),
            lan: lan.unwrap_or(self.lan),
            strict: strict.unwrap_or(self.strict),
            kill_switch: kill_switch.unwrap_or(self.kill_switch),
            connect_at_launch: connect_at_launch.unwrap_or(self.connect_at_launch),
            dns: dns.unwrap_or_else(|| self.dns.clone()),
            detailed_log: detailed_log.unwrap_or(self.detailed_log),
            sni_host: sni_host.unwrap_or_else(|| self.sni_host.clone()),
            key_age: key_age.unwrap_or(self.key_age),
            pinned_relays: self.pinned_relays.clone(),
        };
        let good = entry_is_known
            && SPEED_MTU.contains(&new.speed_mtu)
            && new.hosting.is_good()
            && (new.hosting.is_within(&self.hosting) || new.hosting.has_route(&new.entry, exits, relays))
            && new.dns.is_good()
            && is_sni_host(&new.sni_host)
            && KEY_AGES.contains(&new.key_age);
        if good { Ok(new) } else { Err(Code::InvalidValue) }
    }

    /// Reads the text of `settings.json`, each field by itself (DESIGN §5.9). The list has the names of the bad fields, for the
    /// log: `"all"` if the text is no JSON object. A bad field gets its default. An absent field is not bad, and an unknown one is
    /// ignored. **If `strict` or `lan` or the full text is bad, `strict` is on and `lan` is off** (N18): damage opens nothing.
    pub fn read(json: &[u8]) -> (Self, Vec<&'static str>) {
        let default = Self::default();
        let Ok(fields) = serde_json::from_slice(json) else {
            return (Self { strict: true, lan: false, ..default }, vec!["all"]);
        };
        let mut file = SettingsFile { fields, bad: Vec::new() };
        let mut settings = Self {
            entry: file.field("entry", default.entry, |_| true),
            transport: file.field("transport", default.transport, |_| true),
            padding: file.field("padding", default.padding, |_| true),
            small_mtu: file.field("smallMtu", default.small_mtu, |_| true),
            speed_mtu: file.field("speedMtu", default.speed_mtu, |mtu| SPEED_MTU.contains(mtu)),
            hosting: file.field("hosting", default.hosting, Hosting::is_good),
            lan: file.field("lan", default.lan, |_| true),
            strict: file.field("strict", default.strict, |_| true),
            kill_switch: file.field("killSwitch", default.kill_switch, |_| true),
            connect_at_launch: file.field("connectAtLaunch", default.connect_at_launch, |_| true),
            dns: file.field("dns", default.dns, Dns::is_good),
            detailed_log: file.field("detailedLog", default.detailed_log, |_| true),
            sni_host: file.field("sniHost", default.sni_host, |host| is_sni_host(host)),
            key_age: file.field("keyAge", default.key_age, |days| KEY_AGES.contains(days)),
            pinned_relays: file.field("pinnedRelays", default.pinned_relays, |ids| ids.len() <= MAX_PINNED_RELAYS),
        };
        if file.bad.contains(&"strict") || file.bad.contains(&"lan") {
            (settings.strict, settings.lan) = (true, false);
        }
        (settings, file.bad)
    }

    /// The settings after a log out (EX-125): the defaults, but `strict`, `lan` and `hosting` stay. A log out must not weaken a
    /// protection.
    pub fn after_logout(&self) -> Self {
        Self { strict: self.strict, lan: self.lan, hosting: self.hosting.clone(), ..Self::default() }
    }
}

/// The JSON object of `settings.json`, and the names of the fields that were bad.
struct SettingsFile {
    fields: BTreeMap<String, serde_json::Value>,
    bad: Vec<&'static str>,
}

impl SettingsFile {
    fn field<T: DeserializeOwned>(&mut self, name: &'static str, default: T, is_good: impl FnOnce(&T) -> bool) -> T {
        let Some(value) = self.fields.remove(name) else { return default };
        serde_json::from_value(value).ok().filter(is_good).unwrap_or_else(|| {
            self.bad.push(name);
            default
        })
    }
}

impl Hosting {
    /// The type of the core, which has the predicate.
    pub fn rules(&self) -> HostingRules {
        let Self { different, excluded_entry, excluded_exit } = self.clone();
        HostingRules { different, excluded_entry, excluded_exit }
    }

    /// No name is blank. The size has the limit of its message (DESIGN §7.6), because a change always has the full value.
    fn is_good(&self) -> bool {
        self.excluded_entry.iter().chain(&self.excluded_exit).all(|name| !name.trim().is_empty())
    }

    /// True if these rules refuse no route that `old` permits.
    fn is_within(&self, old: &Self) -> bool {
        (!self.different || old.different)
            && self.excluded_entry.is_subset(&old.excluded_entry)
            && self.excluded_exit.is_subset(&old.excluded_exit)
    }

    /// Is one relay of the choice and one exit left? A choice that is not in the list counts as Fastest, as in the app. The exit is
    /// no setting, so each one counts.
    fn has_route(&self, entry: &Place, exits: &[Server], relays: &[Relay]) -> bool {
        let rules = self.rules();
        let is_known = entry.is_in(relays);
        relays
            .iter()
            .filter(|relay| !is_known || entry.is_in(slice::from_ref(*relay)))
            .any(|relay| exits.iter().any(|exit| rules.allows(relay.hosting.as_deref(), exit.hosting.as_deref())))
    }
}

impl Dns {
    /// The rule of DESIGN §7.4.4. The servers are checked in each mode, because a later change of the mode uses them.
    fn is_good(&self) -> bool {
        // `::ffff:10.0.0.1` is 10.0.0.1.
        let servers: Vec<_> = self.servers.iter().map(IpAddr::to_canonical).collect();
        servers.len() <= MAX_DNS_SERVERS
            && (self.mode != DnsMode::Custom || !servers.is_empty())
            && servers.iter().enumerate().all(|(place, server)| can_answer(server) && !servers[..place].contains(server))
    }
}

/// False for an address that can never answer through the tunnel, or whose query would leave on Wi-Fi without a lock (N4). The
/// local ranges are those of part L of the rules (DESIGN §5.7.3).
fn can_answer(server: &IpAddr) -> bool {
    let is_local = match server {
        IpAddr::V4(server) => server.is_private() || server.is_link_local() || server.is_broadcast(),
        IpAddr::V6(server) => server.is_unique_local() || server.is_unicast_link_local(),
    };
    !(is_local || server.is_loopback() || server.is_unspecified() || server.is_multicast())
}

/// Empty, or a host name with the rules of `isHostName` in `ui/settings/Addresses.kt` of Ombra Android (RFC 1123): two or more
/// labels, and no IP address.
fn is_sni_host(text: &str) -> bool {
    let labels: Vec<&str> = text.strip_suffix('.').unwrap_or(text).split('.').collect();
    let is_label = |label: &&str| {
        (1..=63).contains(&label.len())
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    };
    let is_number = |label: &&str| label.bytes().all(|byte| byte.is_ascii_digit());
    text.is_empty() || text.len() <= 253 && labels.len() >= 2 && labels.iter().all(is_label) && !labels.last().is_some_and(is_number)
}

// ---- Replies and pushes (DESIGN §7.4.2, §7.4.3). ----

/// The answer to one request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(Deserialize), serde(deny_unknown_fields))]
#[serde(untagged)]
pub enum Reply {
    /// Make it with `Reply::hello`.
    Hello {
        ok: bool,
        version: String,
        state: Box<State>,
        exits: Vec<Server>,
        relays: Vec<Relay>,
    },
    /// The one way of the account number out of the daemon (DESIGN §5.10). Only for the user of the account (§7.3).
    Number {
        #[serde(serialize_with = "number_text")]
        number: AccountNumber,
    },
    Traffic(Traffic),
    Trial {
        available: bool,
    },
    /// The text has no account number, no address and no place, except with the detailed log (DESIGN §5.11).
    Log {
        text: String,
    },
    /// `Reply::from(Ok(()))`.
    Done {
        ok: bool,
    },
    /// `Reply::from(Err(code))`.
    Error {
        error: Code,
    },
}

/// Not `Serialize` of the type: then each state could hold a number.
fn number_text<S: Serializer>(number: &AccountNumber, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(number.as_str())
}

impl Reply {
    /// The answer to `hello`. An empty list means that the core has none yet: a push brings it.
    pub fn hello(state: State, exits: Vec<Server>, relays: Vec<Relay>) -> Self {
        Self::Hello { ok: true, version: env!("CARGO_PKG_VERSION").to_owned(), state: Box::new(state), exits, relays }
    }
}

impl From<Result<(), Code>> for Reply {
    fn from(result: Result<(), Code>) -> Self {
        result.map_or_else(|error| Self::Error { error }, |()| Self::Done { ok: true })
    }
}

/// A message that the daemon sends by itself: the state after each change, a list when it changes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(Deserialize), serde(deny_unknown_fields))]
#[serde(untagged)]
#[expect(clippy::large_enum_variant, reason = "there is only one push at a time")]
pub enum Push {
    State { state: State },
    Exits { exits: Vec<Server> },
    Relays { relays: Vec<Relay> },
}

/// The JSON text of a reply or a push. JSON writes a NUL as `\u0000`, so the text has no NUL for C.
pub fn to_json(message: &impl Serialize) -> String {
    // These types cannot fail: no map, no own serializer that gives an error. The text for an error is a valid reply.
    serde_json::to_string(message).unwrap_or_else(|_| r#"{"error":"other"}"#.to_owned())
}

/// The counters of the session (DESIGN §7.4.5). The default is "not connected". The app computes the rates.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(Deserialize), serde(deny_unknown_fields))]
#[serde(rename_all = "camelCase")]
pub struct Traffic {
    /// The ID of the session. It stays the same over reconnects. `None`: not connected.
    pub connection: Option<String>,
    /// The connected time.
    pub ms: u64,
    /// Bytes from this Mac.
    pub up: u64,
    pub down: u64,
    pub latency_ms: Option<u16>,
}

/// All that the app shows (DESIGN §7.4.3). Only `engine::view` makes it. Each field is always in the JSON, with `null` for
/// nothing. It has no account number and no network key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(Deserialize), serde(deny_unknown_fields))]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub phase: Phase,
    /// A working tunnel broke, and the core makes a new one.
    pub reconnecting: bool,
    /// The Mac has a network with IPv4 (DESIGN §5.8).
    pub online: bool,
    pub lock: Lock,
    /// User-space flows from before the lock can be open (DESIGN §6.11).
    pub old_flows: bool,
    /// The most important one. In the phase `Off` only `ServiceFault` and `UnlockFailed`.
    pub problem: Option<Code>,
    /// The choice of the running connect or tunnel. `None` in the phase `Off` and in recovery mode.
    pub target: Option<Place>,
    /// Only in the phase `Connected`.
    pub tunnel: Option<Tunnel>,
    /// The last choice that worked.
    pub last: Place,
    /// The last one that was not Quick Connect.
    pub last_chosen: Option<Place>,
    /// The pinned cities of the exits, in the order of pinning.
    pub pins: Vec<City>,
    pub settings: Settings,
    /// `None` in recovery mode: then no core knows it.
    pub account: Option<Account>,
}

/// DESIGN §4.4.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(Deserialize))]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    /// The user does not want the VPN.
    Off,
    /// The user wants it, and it does not carry the traffic now.
    Connecting,
    /// The core has a tunnel, and the reader of the device runs.
    Connected,
}

/// The last self-test (DESIGN §5.7.5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(Deserialize))]
#[serde(rename_all = "camelCase")]
pub enum Lock {
    /// Not locked, or no result yet.
    #[default]
    Off,
    Ok,
    Broken,
}

/// The tunnel in use.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(Deserialize), serde(deny_unknown_fields))]
#[serde(rename_all = "camelCase")]
pub struct Tunnel {
    pub exit: Server,
    pub relay: Relay,
    pub transport: Transport,
    /// The public WireGuard key of the exit, in base64.
    pub exit_key: String,
    /// The public WireGuard key of this Mac, in base64. Never the private one.
    pub own_key: String,
}

/// The account without its number (DESIGN §7.4.6). All times are Unix seconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(Deserialize), serde(deny_unknown_fields))]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub logged_in: bool,
    /// The user of the last request is the one who logged in (N14).
    pub mine: bool,
    /// The creation flow is open.
    pub new_account: bool,
    /// The time of the last answer of the API.
    pub checked: Option<u64>,
    /// False only if the service said that the account has no time left. True while nobody knows.
    pub active: bool,
    pub plan: Option<Plan>,
    /// Only for `Plan::PaymentFailed`.
    pub store: Option<Store>,
    /// The end of the time, the end of the credit, or the next payment.
    pub until: Option<i64>,
    pub renews: bool,
    pub funding: Option<Funding>,
    /// Only for `Plan::Renewing`: the end of the top-up credit, if it is after `until` (N10).
    pub credit_until: Option<i64>,
    pub free_month: bool,
    /// Top-up credit in the future.
    pub has_credit: bool,
    pub apple_active: bool,
}

impl Default for Account {
    /// Logged out, or no answer of the API yet: `active` is true, because nobody said the opposite.
    fn default() -> Self {
        Self {
            logged_in: false,
            mine: false,
            new_account: false,
            checked: None,
            active: true,
            plan: None,
            store: None,
            until: None,
            renews: false,
            funding: None,
            credit_until: None,
            free_month: false,
            has_credit: false,
            apple_active: false,
        }
    }
}

/// The result of the rules in `accountPaymentState.ts` of the official client (BH-38).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(Deserialize))]
#[serde(rename_all = "camelCase")]
pub enum Plan {
    NotStarted,
    Expired,
    PaymentFailed,
    FreeTrial,
    Renewing,
    Cancelled,
    SubscriptionAfterTopUp,
    Expires,
    Active,
}

/// Where the subscription is whose payment failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(Deserialize))]
#[serde(rename_all = "camelCase")]
pub enum Store {
    Apple,
    Google,
    Stripe,
}

/// What pays for the account now (`primary_funding`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(Deserialize))]
#[serde(rename_all = "camelCase")]
pub enum Funding {
    FreeTrial,
    TopUp,
    Stripe,
    Apple,
    Google,
}

/// Command errors and problems, in the order of DESIGN §7.5, which has the source of each one. The most important code is the
/// smallest one, so `min` finds the problem to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[cfg_attr(test, derive(Deserialize))]
#[serde(rename_all = "camelCase")]
pub enum Code {
    ServiceFault,
    UnlockFailed,
    LockFailed,
    OtherVpn,
    SetupFailed,
    NotLoggedIn,
    InvalidAccount,
    AccountExpired,
    NoSlotsLeft,
    TooOld,
    UnknownExit,
    NoAllowedServer,
    UdpBlocked,
    NoInternet,
    NoRelay,
    ApiUnreachable,
    ApiError,
    RateLimited,
    DnsFailed,
    SignupLimit,
    Timeout,
    InvalidValue,
    SaveFailed,
    Other,
}

#[cfg(test)]
mod tests {
    use super::*;
    use obscuravpn_client::local_network::{LAN_V4, LAN_V6};
    use serde_json::{Map, Value, json};
    use std::iter;

    /// Not a real number: the digits in order, and their check digit.
    const NUMBER: &str = "12345678901234567895";

    fn all_examples() -> Value {
        serde_json::from_str(include_str!("../../fixtures/ipc.json")).unwrap()
    }

    fn fixture(part: &str) -> Map<String, Value> {
        all_examples()[part].as_object().unwrap().clone()
    }

    fn decode(request: &Value) -> Result<Request, Code> {
        Request::decode(&request.to_string())
    }

    /// The change of a `set` with these fields.
    fn change(mut fields: Value) -> Change {
        fields["cmd"] = "set".into();
        match decode(&fields) {
            Ok(Request::Set(change)) => change,
            other => panic!("{fields}: {other:?}"),
        }
    }

    fn with(fields: Value) -> Result<Settings, Code> {
        Settings::default().with(&change(fields), &[], &[])
    }

    fn city(country: &str, city: &str) -> City {
        City { country: country.into(), city: city.into() }
    }

    fn names(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    fn hosting(different: bool, entry: &[&str], exit: &[&str]) -> Hosting {
        Hosting { different, excluded_entry: names(entry), excluded_exit: names(exit) }
    }

    /// The lists of the example of `hello`.
    fn lists() -> (Vec<Server>, Vec<Relay>) {
        let hello = fixture("replies")["hello"].clone();
        (serde_json::from_value(hello["exits"].clone()).unwrap(), serde_json::from_value(hello["relays"].clone()).unwrap())
    }

    fn server(id: &str, country: &str, city: &str) -> Server {
        let [name, server, provider, page, home] = Default::default();
        Server {
            id: id.into(),
            country: country.into(),
            city: city.into(),
            name,
            server,
            provider,
            page,
            home,
            site: 1,
            tier: 1,
            hosting: None,
        }
    }

    fn relay(id: &str, country: &str, city: &str) -> Relay {
        let (name, address) = (String::new(), [192, 0, 2, 7].into());
        Relay { id: id.into(), country: country.into(), city: city.into(), name, address, ports: vec![443], hosting: None }
    }

    fn is_valid(number: &str) -> bool {
        AccountNumber(number.to_owned()).is_valid()
    }

    /// Reads each example of a part as `T` and writes it again. Nothing may change.
    fn round_trip<T: DeserializeOwned + Serialize>(part: &str, count: usize) {
        let examples = fixture(part);
        assert_eq!(examples.len(), count);
        for (name, example) in examples {
            let value: T = serde_json::from_value(example.clone()).unwrap_or_else(|error| panic!("{part}.{name}: {error}"));
            assert_eq!(serde_json::from_str::<Value>(&to_json(&value)).unwrap(), example, "{part}.{name}");
        }
    }

    #[test]
    fn each_request_of_the_fixture_is_decoded() {
        let block = BlockLists { ads: true, trackers: true, ..BlockLists::default() };
        let servers = vec!["192.0.2.53".parse().unwrap(), "2001:db8::53".parse().unwrap()];
        let all = Change {
            entry: Some(Place::One("relay-1".into())),
            transport: Some(Transport::Speed),
            padding: Some(false),
            small_mtu: Some(true),
            speed_mtu: Some(1400),
            hosting: Some(hosting(true, &["Sample Hosting"], &["Other Hosting", "Test Hosting"])),
            lan: Some(false),
            strict: Some(true),
            kill_switch: Some(true),
            connect_at_launch: Some(true),
            dns: Some(Dns { mode: DnsMode::Custom, servers, block }),
            detailed_log: Some(true),
            sni_host: Some("cdn.example.org".into()),
            key_age: Some(0),
        };
        let none = Change::default;
        let expected = [
            ("hello", Request::Hello {}),
            ("connect", Request::Connect { exit: None }),
            ("connectQuick", Request::Connect { exit: Some(Place::Any) }),
            ("connectCountry", Request::Connect { exit: Some(Place::Country("SE".into())) }),
            ("connectCity", Request::Connect { exit: Some(Place::City(city("SE", "got"))) }),
            ("connectServer", Request::Connect { exit: Some(Place::One("exit-1".into())) }),
            ("disconnect", Request::Disconnect {}),
            ("login", Request::Login { account: AccountNumber(NUMBER.to_owned()) }),
            ("logout", Request::Logout {}),
            ("createAccount", Request::CreateAccount { referral: true }),
            ("endNewAccount", Request::EndNewAccount {}),
            ("accountNumber", Request::AccountNumber {}),
            ("deleteAccount", Request::DeleteAccount {}),
            ("setAll", Request::Set(all)),
            ("setFastest", Request::Set(Change { entry: Some(Place::Any), ..none() })),
            ("setStealth", Request::Set(Change { transport: Some(Transport::Stealth), ..none() })),
            ("setLan", Request::Set(Change { lan: Some(false), ..none() })),
            ("setDefaultSni", Request::Set(Change { sni_host: Some(String::new()), ..none() })),
            ("setAllProviders", Request::Set(Change { hosting: Some(Hosting::default()), ..none() })),
            ("setSystemDns", Request::Set(Change { dns: Some(Dns { mode: DnsMode::System, ..Dns::default() }), ..none() })),
            ("pinCity", Request::Pin { side: Side::Exit, place: Place::City(city("SE", "got")), on: true }),
            ("unpinRelay", Request::Pin { side: Side::Entry, place: Place::One("relay-1".into()), on: false }),
            ("refreshAccount", Request::Refresh { what: What::Account }),
            ("refreshLists", Request::Refresh { what: What::Lists }),
            ("rotateKey", Request::RotateKey {}),
            ("traffic", Request::Traffic {}),
            ("trial", Request::Trial {}),
            ("log", Request::Log { detailed: false }),
            ("detailedLog", Request::Log { detailed: true }),
        ];
        let examples = fixture("requests");
        assert_eq!(examples.len(), expected.len());
        for (name, request) in expected {
            assert_eq!(decode(&examples[name]), Ok(request), "{name}");
        }
    }

    #[test]
    fn each_wrong_request_of_the_fixture_gets_its_code() {
        let examples = fixture("wrongRequests");
        assert_eq!(examples.len(), 22);
        for (name, example) in examples {
            let code = serde_json::from_value(example["error"].clone()).unwrap();
            assert_eq!(decode(&example["message"]), Err(code), "{name}");
        }
    }

    #[test]
    fn each_wrong_value_of_the_fixture_is_decoded_and_then_refused() {
        let (exits, relays) = lists();
        let examples = fixture("wrongValues");
        assert_eq!(examples.len(), 21);
        for (name, example) in examples {
            assert_eq!(Settings::default().with(&change(example), &exits, &relays), Err(Code::InvalidValue), "{name}");
        }
        let all = change(fixture("requests")["setAll"].clone());
        assert!(Settings::default().with(&all, &exits, &relays).is_ok());
    }

    /// Without the braces of its variant, a command accepts it.
    #[test]
    fn each_command_refuses_an_unknown_field() {
        for (name, mut request) in fixture("requests") {
            request["unknown"] = true.into();
            assert_eq!(decode(&request), Err(Code::Other), "{name}");
        }
        for part in ["/dns", "/dns/block", "/entry", "/hosting"] {
            let mut request = fixture("requests")["setAll"].clone();
            request.pointer_mut(part).unwrap()["unknown"] = true.into();
            assert_eq!(decode(&request), Err(Code::Other), "{part}");
        }
    }

    #[test]
    fn a_text_that_is_not_one_object_is_refused() {
        let wrong = [
            "",
            "{",
            "null",
            "[]",
            r#"["disconnect"]"#,
            r#" ["set",null,null,true]"#,
            "\"hello\"",
            "{}",
            &r#"{"cmd":"hello"} "#.repeat(2),
            r#"{"cmd":"connect","cmd":"disconnect"}"#,
        ];
        for text in wrong {
            assert_eq!(Request::decode(text), Err(Code::Other), "{text}");
        }
    }

    #[test]
    fn a_message_has_at_most_4096_bytes() {
        let message = |length: usize| format!("{:<length$}", r#"{"cmd":"hello"}"#);
        assert_eq!(Request::decode(&message(4096)), Ok(Request::Hello {}));
        assert_eq!(Request::decode(&message(4097)), Err(Code::Other));
    }

    #[test]
    fn each_state_reply_and_push_of_the_fixture_has_the_same_fields_in_rust() {
        round_trip::<State>("states", 10);
        round_trip::<Reply>("replies", 10);
        round_trip::<Push>("pushes", 4);
    }

    /// The fixture does not have each of them.
    #[test]
    fn the_words_are_those_of_the_tables() {
        fn words<T: Serialize>(values: &[T]) -> Value {
            serde_json::to_value(values).unwrap()
        }
        assert_eq!(words(&[Phase::Off, Phase::Connecting, Phase::Connected]), json!(["off", "connecting", "connected"]));
        assert_eq!(words(&[Lock::Off, Lock::Ok, Lock::Broken]), json!(["off", "ok", "broken"]));
        assert_eq!(words(&[Transport::Stealth, Transport::Speed, Transport::TcpTls]), json!(["stealth", "speed", "tcpTls"]));
        assert_eq!(words(&[DnsMode::Obscura, DnsMode::Custom, DnsMode::System]), json!(["obscura", "custom", "system"]));
        assert_eq!(words(&[Store::Apple, Store::Google, Store::Stripe]), json!(["apple", "google", "stripe"]));
        let funding = [Funding::FreeTrial, Funding::TopUp, Funding::Stripe, Funding::Apple, Funding::Google];
        assert_eq!(words(&funding), json!(["freeTrial", "topUp", "stripe", "apple", "google"]));
        let used = [Plan::NotStarted, Plan::Expired, Plan::PaymentFailed, Plan::FreeTrial, Plan::Renewing, Plan::Cancelled];
        assert_eq!(words(&used), json!(["notStarted", "expired", "paymentFailed", "freeTrial", "renewing", "cancelled"]));
        let paid = [Plan::SubscriptionAfterTopUp, Plan::Expires, Plan::Active];
        assert_eq!(words(&paid), json!(["subscriptionAfterTopUp", "expires", "active"]));
    }

    #[test]
    fn a_reply_is_made_from_a_result() {
        let replies = fixture("replies");
        assert_eq!(serde_json::to_value(Reply::from(Ok(()))).unwrap(), replies["done"]);
        assert_eq!(serde_json::to_value(Reply::from(Err(Code::InvalidAccount))).unwrap(), replies["invalidAccount"]);
        assert_eq!(serde_json::to_value(Reply::Traffic(Traffic::default())).unwrap(), replies["noTraffic"]);
        let state: State = serde_json::from_value(fixture("states")["off"].clone()).unwrap();
        assert_eq!(serde_json::to_value(Reply::hello(state, vec![], vec![])).unwrap(), replies["helloNoLists"]);
    }

    #[test]
    fn the_codes_have_the_names_and_the_order_of_the_table() {
        let codes: Vec<Code> = serde_json::from_value(all_examples()["codes"].clone()).unwrap();
        assert_eq!(codes.len(), 24);
        assert!(codes.is_sorted_by(|a, b| a < b));
        assert_eq!((codes[0], codes[23]), (Code::ServiceFault, Code::Other));
    }

    #[test]
    fn the_defaults_are_those_of_the_table_and_an_unknown_account_is_active() {
        let state = &fixture("states")["loggedOut"];
        assert_eq!(serde_json::to_value(Settings::default()).unwrap(), state["settings"]);
        assert_eq!(serde_json::to_value(Account::default()).unwrap(), state["account"]);
    }

    /// The same table for exits and relays (N16).
    #[test]
    fn a_place_must_name_an_entry_of_its_list() {
        fn check<H: Host>(list: &[H]) {
            let country = |country: &str| Place::Country(country.into());
            let one = |id: &str| Place::One(id.into());
            for place in [Place::Any, country("SE"), Place::City(city("SE", "got")), Place::City(city("DE", "ber")), one("two")] {
                assert!(place.is_in(list), "{place:?}");
            }
            // The codes are opaque: also another case is another code. A city belongs to its country.
            for place in [country("NO"), country("se"), Place::City(city("SE", "ber")), Place::City(city("NO", "got")), one("SE"), one("")]
            {
                assert!(!place.is_in(list), "{place:?}");
            }
            assert!(Place::Any.is_in::<H>(&[]) && !country("SE").is_in::<H>(&[]));
        }
        check(&[server("one", "SE", "got"), server("two", "DE", "ber")]);
        check(&[relay("one", "SE", "got"), relay("two", "DE", "ber")]);
    }

    #[test]
    fn a_place_has_four_forms_and_all_others_are_refused() {
        let forms = [
            (Place::Any, json!({})),
            (Place::Country("SE".into()), json!({"country": "SE"})),
            (Place::City(city("SE", "got")), json!({"country": "SE", "city": "got"})),
            (Place::One("exit-1".into()), json!({"id": "exit-1"})),
        ];
        for (place, json) in forms {
            assert_eq!(serde_json::to_value(&place).unwrap(), json);
            assert_eq!(serde_json::from_value::<Place>(json).unwrap(), place);
        }
        let wrong = [
            json!({"city": "got"}),
            json!({"country": "SE", "id": "exit-1"}),
            json!({"country": "SE", "city": "got", "id": "exit-1"}),
            json!({"country": "SE", "server": "1"}),
            json!({"id": null}),
            json!({"id": 1}),
            json!("SE"),
            json!(null),
        ];
        for json in wrong {
            assert!(serde_json::from_value::<Place>(json.clone()).is_err(), "{json}");
        }
    }

    #[test]
    fn a_change_replaces_only_its_own_fields() {
        let (exits, relays) = lists();
        let old = Settings { pinned_relays: vec!["relay-1".into()], kill_switch: true, speed_mtu: 1400, ..Settings::default() };
        assert_eq!(old.with(&Change::default(), &[], &[]), Ok(old.clone()));
        let all = change(fixture("requests")["setAll"].clone());
        let new = old.with(&all, &exits, &relays).unwrap();
        let mut expected = fixture("requests")["setAll"].clone();
        expected.as_object_mut().unwrap().remove("cmd");
        expected["pinnedRelays"] = json!(["relay-1"]);
        assert_eq!(serde_json::to_value(&new).unwrap(), expected);
        assert_eq!(new.with(&change(json!({"sniHost": ""})), &[], &[]), Ok(Settings { sni_host: String::new(), ..new }));
    }

    #[test]
    fn an_entry_must_be_in_the_list_if_a_list_exists() {
        let relays = [relay("relay-1", "DE", "fra")];
        let entry = |place: Value, relays: &[Relay]| Settings::default().with(&change(json!({"entry": place})), &[], relays).is_ok();
        for good in [json!({}), json!({"country": "DE"}), json!({"country": "DE", "city": "fra"}), json!({"id": "relay-1"})] {
            assert!(entry(good.clone(), &relays) && entry(good, &[]));
        }
        for bad in [json!({"country": "SE"}), json!({"country": "DE", "city": "ber"}), json!({"id": "relay-2"})] {
            assert!(!entry(bad.clone(), &relays) && entry(bad, &[]));
        }
        // The service removed the stored relay. All other switches must still work.
        let old = Settings { entry: Place::One("gone".into()), ..Settings::default() };
        assert_eq!(old.with(&change(json!({"lan": false})), &[], &relays), Ok(Settings { lan: false, ..old }));
    }

    /// The table of the fixture is the one that the app checks too. Here it comes from the predicate of the core.
    #[test]
    fn the_hosting_rules_permit_the_pairs_of_the_table() {
        let table = all_examples()["hosting"].as_array().unwrap().clone();
        assert_eq!(table.len(), 8);
        let companies = [Some("A"), Some("B"), None];
        for example in table {
            let hosting: Hosting = serde_json::from_value(example["rules"].clone()).unwrap();
            let pairs = companies.iter().flat_map(|entry| companies.iter().map(move |exit| (*entry, *exit)));
            let allowed: Vec<_> = pairs.filter(|(entry, exit)| hosting.rules().allows(*entry, *exit)).collect();
            assert_eq!(serde_json::to_value(allowed).unwrap(), example["pairs"], "{hosting:?}");
        }
    }

    /// The daemon has the last word: also a second app or an old page cannot take the last route away.
    #[test]
    fn a_stricter_hosting_rule_needs_both_lists_and_a_route_and_a_looser_one_needs_nothing() {
        let host = |name: &str| (name != "?").then(|| name.to_owned());
        let exits: Vec<_> = ["A", "B", "A", "?"].map(|name| Server { hosting: host(name), ..server("exit", "SE", "got") }).into();
        let relays: Vec<_> =
            [("ra", "A"), ("rb", "B"), ("ru", "?")].map(|(id, name)| Relay { hosting: host(name), ..relay(id, "DE", id) }).into();
        const SETS: [&[&str]; 4] = [&[], &["A"], &["B"], &["A", "B"]];
        let all: Vec<_> = [false, true]
            .into_iter()
            .flat_map(|different| SETS.iter().flat_map(move |entry| SETS.iter().map(move |exit| hosting(different, entry, exit))))
            .collect();
        let one = |id: &str| Place::One(id.into());
        for entry in [Place::Any, Place::City(city("DE", "rb")), one("ra"), one("ru"), one("gone")] {
            for (old, new) in all.iter().flat_map(|old| all.iter().map(move |new| (old, new))) {
                let settings = Settings { entry: entry.clone(), hosting: old.clone(), ..Settings::default() };
                let change = Change { hosting: Some(new.clone()), ..Change::default() };
                let is_looser = (old.different || !new.different)
                    && new.excluded_entry.iter().all(|name| old.excluded_entry.contains(name))
                    && new.excluded_exit.iter().all(|name| old.excluded_exit.contains(name));
                let chosen = |relay: &&Relay| match &entry {
                    Place::One(id) if id != "gone" => relay.id == *id,
                    Place::City(city) => relay.city == city.city,
                    _ => true,
                };
                let has_route = relays
                    .iter()
                    .filter(chosen)
                    .any(|relay| exits.iter().any(|exit| new.rules().allows(relay.hosting.as_deref(), exit.hosting.as_deref())));
                let expected =
                    |good: bool| if good { Ok(Settings { hosting: new.clone(), ..settings.clone() }) } else { Err(Code::InvalidValue) };
                assert_eq!(settings.with(&change, &exits, &relays), expected(is_looser || has_route), "{entry:?} {old:?} {new:?}");
                // Without a list, nobody knows if a route is left.
                assert_eq!(settings.with(&change, &[], &relays), expected(is_looser));
                assert_eq!(settings.with(&change, &exits, &[]), expected(is_looser));
                // Rules without a route do not stop another field.
                let other = Change { lan: Some(false), ..Change::default() };
                assert_eq!(settings.with(&other, &exits, &relays), Ok(Settings { lan: false, ..settings.clone() }));
            }
        }
        // The rule and another entry relay can come together.
        let settings = Settings { entry: one("ra"), ..Settings::default() };
        let excluded = Change { hosting: Some(hosting(false, &["A"], &[])), ..Change::default() };
        assert_eq!(settings.with(&excluded, &exits, &relays), Err(Code::InvalidValue));
        assert!(settings.with(&Change { entry: Some(Place::Any), ..excluded }, &exits, &relays).is_ok());
    }

    #[test]
    fn the_names_of_the_hosting_companies_have_one_order_and_none_is_blank() {
        let json = json!({"different": false, "excludedEntry": ["b", "a", "b"], "excludedExit": []});
        let settings = Settings::default().with(&change(json!({"hosting": json})), &[], &[]);
        assert_eq!(settings, Err(Code::InvalidValue), "no list");
        let stored: Hosting = serde_json::from_value(json).unwrap();
        assert_eq!(serde_json::to_value(stored).unwrap()["excludedEntry"], json!(["a", "b"]));
        for bad in ["", " ", "\t"] {
            assert!(!hosting(false, &[bad], &[]).is_good() && !hosting(false, &[], &["a", bad]).is_good());
        }
    }

    #[test]
    fn numbers_have_limits() {
        for (good, bad) in [(json!({"speedMtu": 1280}), json!({"speedMtu": 1279})), (json!({"speedMtu": 1420}), json!({"speedMtu": 1421}))]
        {
            assert!(with(good).is_ok() && with(bad) == Err(Code::InvalidValue));
        }
        assert!([30, 1, 0].into_iter().all(|days| with(json!({"keyAge": days})).is_ok()));
        assert!([2, 29, 31, u32::MAX].into_iter().all(|days| with(json!({"keyAge": days})) == Err(Code::InvalidValue)));
    }

    fn dns(mode: &str, servers: &[&str]) -> Value {
        let block = json!({"ads": true, "trackers": false, "malware": false, "adult": false, "gambling": false, "social": false});
        json!({"mode": mode, "servers": servers, "block": block})
    }

    // The addresses are those of the Android app (`AddressesTest.kt`), except that a local one is refused here (N4).
    #[test]
    fn a_custom_dns_server_is_a_public_address() {
        let good = |servers: &[&str]| with(json!({"dns": dns("custom", servers)})).is_ok();
        let public = ["9.9.9.9", "2620:fe::fe", "::ffff:9.9.9.9", "64:ff9b::1.1.1.1", "1::", "223.255.255.255", "172.32.0.1", "fec0::1"];
        assert!(public.iter().all(|server| good(&[server])));
        let refused = ["127.0.0.53", "::1", "::ffff:127.0.0.1", "0.0.0.0", "::", "::ffff:0.0.0.0", "224.0.0.251", "239.255.255.250"];
        let local = ["ff02::fb", "10.0.0.1", "::ffff:192.168.1.1", "::ffff:169.254.1.1", "255.255.255.255", "fdff::1", "febf::1"];
        assert!(refused.iter().chain(&local).all(|server| !good(&[server]) && !good(&["9.9.9.9", server])));
        assert!(!good(&["2001:db8::1", "2001:DB8:0:0::1"]) && !good(&["9.9.9.9", "::ffff:9.9.9.9"]));
    }

    /// `LAN_V4` and `LAN_V6` are also the ranges of part L (DESIGN §5.7.3).
    #[test]
    fn each_local_range_of_the_rules_is_refused_as_a_dns_server() {
        let v4 = LAN_V4.iter().flat_map(|range| [range.network(), range.broadcast()]).map(IpAddr::V4);
        let v6 = LAN_V6.iter().flat_map(|range| [range.network(), range.broadcast()]).map(IpAddr::V6);
        for server in v4.chain(v6) {
            assert!(!can_answer(&server), "{server}");
        }
    }

    #[test]
    fn a_dns_choice_has_up_to_8_servers_and_custom_needs_one() {
        let servers: Vec<String> = (1..=9).map(|n| format!("192.0.2.{n}")).collect();
        let servers: Vec<&str> = servers.iter().map(String::as_str).collect();
        for mode in ["obscura", "custom", "system"] {
            let good = |servers: &[&str]| with(json!({"dns": dns(mode, servers)})).is_ok();
            assert!(good(&servers[..1]) && good(&servers[..8]) && !good(&servers));
            assert_eq!(good(&[]), mode != "custom");
            // The next change of the mode would use it.
            assert!(!good(&["127.0.0.1"]));
        }
    }

    // The names are those of the Android app (`AddressesTest.kt`).
    #[test]
    fn an_sni_host_is_empty_or_a_host_name() {
        for good in ["", "example.com", "cdn.example.org", "a-b.example.co.uk", "EXAMPLE.com", "example.com."] {
            assert!(with(json!({"sniHost": good})).is_ok(), "{good}");
        }
        let label = "a".repeat(63);
        assert!(is_sni_host(&format!("{label}.{label}.{label}.{}.d", &label[..59])), "253 characters");
        for bad in [
            ".",
            "localhost",
            "192.0.2.1",
            "2001:db8::1",
            "-a.example.com",
            "a-.example.com",
            "a_b.example.com",
            "example..com",
            "example.com..",
            "https://example.com",
            "example.com/path",
            "exämple.com",
            " example.com",
            "example.com\n",
            &format!("{label}a.com"),
            &format!("{label}.{label}.{label}.{}.d", &label[..60]),
        ] {
            assert_eq!(with(json!({"sniHost": bad})), Err(Code::InvalidValue), "{bad}");
        }
    }

    /// A file with another value in each field, and `strict` on.
    fn stored() -> Value {
        let mut file = fixture("states")["connecting"]["settings"].clone();
        file["transport"] = "tcpTls".into();
        file
    }

    #[test]
    fn stored_settings_come_back_and_absent_fields_are_the_defaults() {
        let (settings, bad) = Settings::read(stored().to_string().as_bytes());
        assert_eq!((serde_json::to_value(&settings).unwrap(), bad), (stored(), vec![]));
        assert_eq!(Settings::read(b"{}"), (Settings::default(), vec![]));
        // An old version did not have the other fields, and a new one can have more.
        let kept = Settings { transport: Transport::TcpTls, ..Settings::default() };
        assert_eq!(Settings::read(br#"{"transport":"tcpTls","new":{"a":1}}"#), (kept, vec![]));
    }

    /// N18: `strict` on and `lan` off, although the default is the opposite.
    #[test]
    fn a_text_that_is_no_json_object_opens_nothing() {
        let closed = Settings { strict: true, lan: false, ..Settings::default() };
        let text = stored().to_string();
        let cut = (0..text.len()).map(|end| &text.as_bytes()[..end]);
        for damaged in cut.chain([&b"\xff\xfe\0"[..], b"[]", b"null", b"{} {}"]) {
            assert_eq!(Settings::read(damaged), (closed.clone(), vec!["all"]), "{}", String::from_utf8_lossy(damaged));
        }
    }

    #[test]
    fn a_bad_field_gets_its_default_and_all_others_stay() {
        let defaults = serde_json::to_value(Settings::default()).unwrap();
        for name in defaults.as_object().unwrap().keys() {
            for wrong in [json!(null), json!(-1), json!({"unknown": 1}), json!("no such value")] {
                let mut file = stored();
                file[name] = wrong;
                let (settings, bad) = Settings::read(file.to_string().as_bytes());
                file[name] = defaults[name].clone();
                if name == "strict" || name == "lan" {
                    (file["strict"], file["lan"]) = (true.into(), false.into());
                }
                assert_eq!((serde_json::to_value(settings).unwrap(), bad), (file, vec![name.as_str()]), "{name}");
            }
        }
    }

    /// An upgrade with a stricter check must not turn strict mode off (SE-4).
    #[test]
    fn the_values_of_the_file_are_checked_again_and_strict_mode_stays() {
        let too_many: Vec<String> = iter::repeat_n("relay-1".to_owned(), MAX_PINNED_RELAYS + 1).collect();
        let wrong = [
            ("dns", dns("custom", &["192.168.1.1"])),
            ("dns", dns("custom", &[])),
            ("speedMtu", json!(1500)),
            ("hosting", json!({"different": true, "excludedEntry": [""], "excludedExit": []})),
            ("hosting", json!({"different": true})),
            ("keyAge", json!(7)),
            ("sniHost", json!("localhost")),
            ("pinnedRelays", json!(too_many)),
        ];
        for (name, value) in wrong {
            let mut file = stored();
            file[name] = value;
            let (settings, bad) = Settings::read(file.to_string().as_bytes());
            assert_eq!((settings.strict, settings.lan, bad), (true, false, vec![name]));
        }
    }

    #[test]
    fn a_log_out_keeps_only_strict_and_lan_and_the_hosting_rules() {
        let (settings, _) = Settings::read(stored().to_string().as_bytes());
        let hosting = settings.hosting.clone();
        assert_ne!(hosting, Hosting::default());
        assert_eq!(settings.after_logout(), Settings { strict: true, lan: false, hosting, ..Settings::default() });
        let open = Settings { lan: true, strict: false, hosting: Hosting::default(), ..settings };
        assert_eq!(open.after_logout(), Settings::default());
    }

    // The numbers and the short vectors are those of the Android app (`AccountNumberTest.kt`), made with the upstream code.
    #[test]
    fn numbers_with_a_correct_check_digit_pass() {
        assert!([NUMBER, "55550123456780554337", "00000000000000000004", "99999999999999999995"].into_iter().all(is_valid));
        assert!(["2363", "123451", "1428570"].iter().all(|number| verhoeff(number.bytes().map(|byte| byte - b'0'))));
    }

    #[test]
    fn each_wrong_digit_and_each_swap_of_neighbours_is_found() {
        for place in 0..20 {
            for digit in b'0'..=b'9' {
                let mut wrong = NUMBER.as_bytes().to_vec();
                wrong[place] = digit;
                let wrong = String::from_utf8(wrong).unwrap();
                assert_eq!(is_valid(&wrong), wrong == NUMBER, "{wrong}");
            }
        }
        for place in 0..19 {
            let mut swapped = NUMBER.as_bytes().to_vec();
            swapped.swap(place, place + 1);
            assert!(!is_valid(&String::from_utf8(swapped).unwrap()));
        }
    }

    #[test]
    fn a_number_has_exactly_20_ascii_digits() {
        for wrong in
            ["", "0", "1234567890123456789", "123456789012345678950", " 2345678901234567895", "1234 5678 9012 3456 7895", "١٢٣٤٥٦٧٨٩٠"]
        {
            assert!(!is_valid(wrong), "{wrong}");
        }
    }

    #[test]
    fn a_new_number_has_19_random_digits_and_the_check_digit() {
        let made = |draw| AccountNumber::from_draw(draw).map(|number| number.0);
        assert_eq!(made(0).unwrap(), "00000000000000000004");
        assert_eq!(made(1_234_567_890_123_456_789).unwrap(), NUMBER);
        assert_eq!(made(9_999_999_999_999_999_999).unwrap(), "99999999999999999995");
        // These would make some numbers more likely.
        assert_eq!((made(10_000_000_000_000_000_000), made(u64::MAX)), (None, None));

        let mut numbers: Vec<_> = iter::repeat_with(|| AccountNumber::random().unwrap()).take(1000).collect();
        assert!(numbers.iter().all(AccountNumber::is_valid));
        numbers.sort_by(|a, b| a.0.cmp(&b.0));
        numbers.dedup();
        assert_eq!(numbers.len(), 1000);
    }

    #[test]
    fn the_account_number_is_not_in_the_debug_text() {
        let request = decode(&fixture("requests")["login"]).unwrap();
        let reply = Reply::Number { number: AccountNumber(NUMBER.to_owned()) };
        assert!(!format!("{request:?} {reply:?}").contains("1234"));
        assert_eq!(serde_json::to_value(reply).unwrap(), fixture("replies")["number"]);
    }

    /// It does not compile if the number gets `Serialize` or `Display`: then two of the implementations fit, and the compiler does
    /// not know the type of `_`. So no state and no push can hold a number by mistake.
    #[test]
    fn the_account_number_has_no_other_way_to_a_text() {
        trait Neither<Reason> {
            fn check() {}
        }
        struct IsSerialize;
        struct IsDisplay;
        impl<T> Neither<()> for T {}
        impl<T: Serialize> Neither<IsSerialize> for T {}
        impl<T: fmt::Display> Neither<IsDisplay> for T {}
        <AccountNumber as Neither<_>>::check();
    }
}
