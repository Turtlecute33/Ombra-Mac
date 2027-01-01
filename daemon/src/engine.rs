//! The core behind `trait Core` (DESIGN §5.1, §5.3). This part is the cut between `Control` and the core: the trait, and the values
//! that cross it. `Engine` is the real type, a list of scripted calls is the one of the tests (DESIGN §14.2).
//!
//! `Control` owns the wish, the settings and the system. The core owns the tunnel, the account, the pins and the lists. Only the
//! types below and the events of `control.rs` go from one to the other. `Status` of the core has the account number in it, so it
//! never leaves this file (OP-22).
//!
//! This file never uses the module `sys`, because the later split into two processes cuts here (F10). A test searches for it.

use crate::{
    account::account,
    bridge::Bridge,
    control::{Event, Events},
    machine::Sys,
    protocol::{
        Account, AccountNumber, BlockLists, City, Code, DnsMode, Host, Hosting, Phase, Place, Relay, Server, Settings, State, Traffic,
        Transport, Tunnel,
    },
};
use obscuravpn_api::{
    ClientError,
    cmd::{ApiErrorKind, ExitList},
    types::{AccountId, CityCode, CountryCode, OneExit, OneRelay},
};
use obscuravpn_client::{
    client_state::{ClientState, ClientStateHandle},
    config::{self, Config, ConfigLoadError, PinnedLocation},
    errors::{ApiError, ConfigDirtyOrApiError, ConnectErrorCode},
    exit_selection::ExitSelector,
    hosting::{of_exit, of_relay},
    manager::{Manager, Status, TunnelArgs, TunnelMode, VpnStatus},
    net::NetworkInterface,
    quicwg::{QuicWgConnPacketSender, TransportKind},
    relay_selection::RelaySelector,
    tunnel_state::retry_connect_now,
    wg_key_store::WgKeyStore,
};
use std::{
    cell::RefCell,
    collections::HashMap,
    path::Path,
    sync::Arc,
    time::{Duration, SystemTime},
};
use tokio::{
    sync::watch,
    task::{self, AbortHandle},
};

/// A list that is younger is not asked again (DESIGN §5.3.2).
const LIST_AGE: Duration = Duration::from_secs(60);
/// The referral of the Ombra developer (EX-108), the constant of `CoreController.kt` in the Ombra repo.
const REFERRAL_CODE: &str = "e22kby";

/// The core, as `Control` sees it.
///
/// Only `Control` calls it, always on the main thread and inside the tokio runtime, so a method can start a task. **No method
/// waits**, not for the network, not for the disk, and not for a task: else Disconnect would wait too (DESIGN §4.2, CI-5). So the
/// trait has no future and no error. A slow call goes through `start`, and its answer is an event.
///
/// A method that changes the core can show its effect in `view` some milliseconds later. An `Event::CoreChanged` then comes.
/// In recovery mode there is no value of this type at all (DESIGN §5.2.1).
pub trait Core {
    /// The packet sender that comes with each config: `QuicWgConnPacketSender` in the daemon, a plain value in a test. `Control`
    /// only moves it from `Event::Config` to `Want`, and `Machine` gives it to the `Link`.
    type Sender: Clone + Send + 'static;

    /// The newest values of the core. `Control` calls it for each new state, for example after `Event::CoreChanged`. Never the
    /// account number, also not in an error.
    fn view(&self) -> CoreView;

    /// The exits and the relays that the core has now, one entry for each server. An empty list: the core has none yet. It does
    /// not ask the service, `Call::Lists` does. `Control` calls it for `hello`, after `Event::ListsChanged`, and to check a change of the entry or the hosting rules.
    fn lists(&self) -> (Vec<Server>, Vec<Relay>);

    /// For a connect or an exit pin. Without an exit list each place is good.
    fn knows_exit(&self, place: &Place) -> bool;

    /// A relay pin needs a relay in the list.
    fn has_relay(&self, id: &str) -> bool;

    /// Gives the core its part of the settings, in this order: padding, small MTU, block lists, SNI host, key age (DESIGN
    /// §5.3.3). In the DNS modes `custom` and `system`, all block lists are off in the core. An empty SNI host is `None` there.
    /// `entry`, `transport`, `speed_mtu` and `hosting` go with `target`. The core has no switch for all other settings.
    ///
    /// `Control` calls it at the start, after each `set` that was accepted, and after each `Login`, `Create`, `Logout` and
    /// `Delete`, **also after an error**: the core forgets its settings at each change of the account (CI-4). `target` always
    /// comes directly after it. Equal values change nothing in the tunnel.
    fn settings(&self, settings: &Settings);

    /// Sets the choice and the wish in the core. `None` keeps the stored value. Always the last call of a push.
    ///
    /// | Reason | `args` | `on` |
    /// |---|---|---|
    /// | `connect` | `Some` | `Some(true)` |
    /// | `disconnect`, and before a log out | `None` | `Some(false)` |
    /// | `set` | `Some` | `None` |
    /// | the start, and after a change of the account | `Some` | `Some`, the wish |
    ///
    /// Other `args` reconnect at once, equal ones do nothing. If only the hosting rules change, a tunnel that obeys them stays. With
    /// the wish on, the core sends an `Event::Config` for each connect try. After `Some(false)` one more can come: `Control` answers
    /// `Err`, and it never waits for the core (SM-5).
    fn target(&self, args: Option<&Args>, on: Option<bool>);

    /// Adds the city at the end of the pinned exits or removes it, and gives the core the full list. A city that is already in
    /// the wanted state changes nothing. `Control` has checked the city. The pins of the relays are in `Settings`.
    fn pin(&self, city: &City, on: bool);

    /// A short command without an answer.
    fn act(&self, act: Act);

    /// The account number, `None` without a login. **The only way of the number out of the core.** `Control` calls it only for the
    /// command `accountNumber`, only after it compared the user of the request (DESIGN §7.3), and puts the value only into
    /// `Reply::Number`. No other value, event or log line can have it (DESIGN §5.10).
    fn number(&self) -> Option<AccountNumber>;

    /// The counters of this moment, `Traffic::default()` while not connected.
    fn traffic(&self) -> Traffic;

    /// Starts a slow call as a task and returns at once. The task sends exactly one `Event::Done` with this `id`, except after
    /// `stop`. `Control` never uses an `id` again. It has only one `Login`, `Create`, `Logout` or `Delete` at a time (DESIGN
    /// §7.6). The other calls can run next to it.
    fn start(&self, id: u64, call: Call);

    /// Drops the task: the limit of 65 s, or a log out during a login. The core writes a new account only at the end of a login,
    /// so nothing is half done. An `id` that is not known or has ended is no error. An answer that is already in the queue still
    /// comes, so `Control` ignores each `Event::Done` whose `id` it does not wait for.
    fn stop(&self, id: u64);
}

/// The choice of the user for a tunnel (`TunnelArgs` of the core). `Control` makes it from `Own::exit` and the settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Args {
    /// `Place::One` is the ID of a server.
    pub exit: Place,
    /// `Place::One` is the ID of a relay.
    pub entry: Place,
    pub transport: Transport,
    /// Always the value of the settings. The core gets it only for `Transport::Speed`, so that a change of it does not reconnect
    /// another tunnel.
    pub speed_mtu: u16,
    pub hosting: Hosting,
}

/// A command that the core does at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// Ends the wait between two connect tries (`tunnel_state::retry_connect_now`). For a `connect` with the same choice, and one
    /// time after a device is open again (DESIGN §5.3.5).
    RetryNow,
    /// The core sends its config again, also an equal one (`refresh_os_network_config`). After the `target` of a `connect`: the
    /// core does not know that an unlock closed the device.
    ApplyConfigAgain,
    /// The next request to the service makes a new connection (`forget_api_connections`). After the lock of a `connect`: its flush
    /// of the states makes `pf` refuse each TCP connection from before.
    ForgetConnections,
    /// A new WireGuard key for the next tunnel (`rotate_wg_key`). The tunnel in use keeps its key.
    RotateKey,
    /// The Mac woke up (`Manager::wake`): the core tests its tunnel, and a wait between two tries ends.
    Wake,
    /// The flow of a new account (`set_in_new_account_flow`). `endNewAccount` sends `false`.
    NewAccount(bool),
}

/// A call that waits for the network or the disk. `Err` in its `Event::Done` is one of the codes of the API in DESIGN §7.4.2, or
/// `SaveFailed`. `Timeout` never: only `Control` has the clock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Call {
    /// Logs in with a number that passed the local test. `Control` permits it only without an account. After it, `Control` starts
    /// `Account` and `Lists`.
    Login(AccountNumber),
    /// Makes a number, opens the flow of a new account and logs in (DESIGN §5.3.4). With `referral`, it also sends the referral
    /// code after the login, in the background: an error of this goes only to the log. If the call ends without an account, by
    /// an error or by `stop`, the implementation closes the flow again. After `SaveFailed` the account can exist, and then the
    /// flow stays open: the user must see the number (SE-16).
    Create { referral: bool },
    /// Deletes the account from the memory and the disk, and closes the flow of a new account. `SaveFailed`: the number is still on
    /// the disk, and a second call tries again. `Control` disconnects first.
    Logout,
    /// Asks the service to delete the account. Only this: after `Ok`, `Control` does all steps of a log out, with `Logout`. After an
    /// error nothing changed.
    Delete,
    /// Asks for the account. The answer comes with `CoreChanged` in `CoreView::account`, before `Event::Done`, or some
    /// milliseconds after it.
    Account,
    /// Asks for both lists, if they are older than 60 s or absent. A new list comes with `Event::ListsChanged`.
    Lists,
    /// Asks if a free trial is possible. It works without an account.
    Trial,
}

/// The good end of a `Call`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    /// Only for `Call::Trial`: a free trial is possible.
    Trial(bool),
}

/// What the core knows, for `view`. Never the account number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreView {
    pub tunnel: CoreTunnel,
    pub logged_in: bool,
    /// The flow of a new account is open. The core stores it, so it survives a restart.
    pub new_account: bool,
    /// The last answer of the API, made by `account::account`. `None`: there was none for this account. The fields `logged_in`,
    /// `mine` and `new_account` in it do not count: `view` sets them.
    pub account: Option<Account>,
    /// The pinned cities of the exits, in the order of pinning.
    pub pins: Vec<City>,
    /// The last choice that worked. `connect` without `exit` uses it.
    pub last: Place,
    /// The last choice that worked and was not Quick Connect. Never `Some(Place::Any)`.
    pub last_chosen: Option<Place>,
    /// The exit of the stored target, also while the wish is off. `Control` reads it one time, at the start: so the tunnel goes to
    /// the same place after a crash (DESIGN §5.3.3).
    pub exit: Place,
}

/// The tunnel of the core. It knows nothing about the device on the Mac: `Sys::device` does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CoreTunnel {
    /// The wish is off in the core.
    Off,
    Connecting {
        /// Why the last try failed, `None` during the first one. After a failed try, a target that is not in the exit list of the
        /// core is one more fault, `UnknownExit`: only the core has both, and `view` gets no list. The more important code is
        /// here (DESIGN §7.5). Without a list, there is no such fault.
        error: Option<Code>,
        /// A tunnel that worked broke. Its device stays (DESIGN §6.4).
        reconnecting: bool,
    },
    /// Packets can go through the tunnel. The phase is `connected` only if the reader of the device also runs.
    Connected(Box<Tunnel>),
}

/// What `Control` knows about the network, for `view`. It comes from the last `control::Look`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Net {
    /// The Mac has a physical network with IPv4.
    pub online: bool,
    /// Another VPN is the primary service of the Mac.
    pub other_vpn: bool,
    /// Our DNS service was published 5 s ago or more, and it is not the primary one: `dnsFailed`, or `otherVpn` if another tunnel is
    /// primary (DESIGN §5.6). False while no DNS service of ours is wanted.
    pub dns_late: bool,
}

/// What only `Control` knows, for `view`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Own {
    /// The stored settings.
    pub settings: Settings,
    /// The exit of the last `Args`. The state shows it as `target` while the wish is on.
    pub exit: Place,
    /// The user of the last request is the one who logged in to the account (N14). False if no user is stored.
    pub mine: bool,
}

/// Makes the state for the app from all parts of the daemon. It is the only function that makes a `State` (DESIGN §4.4, §7.4.3). `core`
/// is `None` in recovery mode.
pub fn view(on: bool, core: Option<CoreView>, sys: &Sys, net: &Net, own: Own) -> State {
    // Control made these values for this state. Move their lists and strings into it.
    let has_core = core.is_some();
    let (status, last, last_chosen, pins, account) = match core {
        Some(core) => {
            let account = Account {
                logged_in: core.logged_in,
                mine: core.logged_in && own.mine,
                new_account: core.new_account,
                ..core.account.unwrap_or_default()
            };
            (core.tunnel, core.last, core.last_chosen, core.pins, Some(account))
        }
        None => (CoreTunnel::Off, Place::Any, None, Vec::new(), None),
    };
    let (mut tunnel, mut error, mut reconnecting, mut no_device) = (None, None, false, false);
    match status {
        CoreTunnel::Off => {}
        _ if !on => {}
        // The core does not see a dead device, and it does not know that strict rules stop the VPN (DESIGN §5.3.5, §5.7.6).
        CoreTunnel::Connected(_) if !sys.device => no_device = true,
        CoreTunnel::Connected(_) if sys.blocked => {}
        CoreTunnel::Connected(connected) => tunnel = Some(*connected),
        CoreTunnel::Connecting { error: last, reconnecting: again } => (error, reconnecting) = (last, again),
    }
    // In the phase `off` the other codes name a connection that does not exist (AP-8).
    let problems = [
        (!has_core, Code::ServiceFault),
        (sys.unlock_failed, Code::UnlockFailed),
        (on && sys.blocked, Code::LockFailed),
        (on && net.other_vpn, Code::OtherVpn),
        (on && (sys.setup_failed || no_device), Code::SetupFailed),
        (on && (sys.dns_failed || net.dns_late), Code::DnsFailed),
    ];
    State {
        phase: match (on, &tunnel) {
            (false, _) => Phase::Off,
            (true, Some(_)) => Phase::Connected,
            (true, None) => Phase::Connecting,
        },
        reconnecting,
        online: net.online,
        lock: sys.lock,
        old_flows: sys.old_flows,
        // The smallest code is the most important one.
        problem: problems.into_iter().filter_map(|(is_true, code)| is_true.then_some(code)).chain(error).min(),
        target: (on && has_core).then_some(own.exit),
        tunnel,
        last,
        last_chosen,
        pins,
        settings: own.settings,
        account,
    }
}

/// The core of Ombra (DESIGN §5.3). It lives until the process ends: the tasks of the core hold it.
///
/// At a log in and a log out, the core holds the lock of its config while it writes `config.json`. A method that comes in this time
/// waits for this one write. No method waits for the network.
pub struct Engine {
    manager: Arc<Manager>,
    /// The settings, the account and the lists of the core: `cs` in DESIGN §5.3.
    state: ClientStateHandle,
    status: watch::Receiver<Status>,
    events: Events,
    /// The calls of `start` that can still run. Only the main thread uses it.
    tasks: RefCell<HashMap<u64, AbortHandle>>,
}

impl Engine {
    /// Starts the core with an inactive tunnel: only the daemon owns the wish. `dir` is the folder `core`, which exists. Call it
    /// inside the tokio runtime, after the rustls provider is installed (DESIGN §5.2 step 9). `Err` is a fault: recovery mode.
    pub fn new(dir: &Path, bridge: Arc<Bridge>, network: watch::Receiver<Option<NetworkInterface>>, events: Events) -> Result<Self, Code> {
        let user_agent = concat!("Ombra-Mac/", env!("CARGO_PKG_VERSION")).to_owned();
        // The arguments: `manager.rs:202`, CB-1. `None`: no key for the file, because it would lie next to the file (F8), and no log
        // file of the core. `true`: a start with an inactive tunnel.
        let manager = Manager::new(dir.to_owned(), WgKeyStore::Plaintext, None, user_agent, bridge, network, None, true);
        let manager = manager.map_err(|error| {
            // The core has its own log line for each other error.
            let code = if let ConfigLoadError::ReadError(error) = error { error.raw_os_error() } else { None };
            tracing::warn!(step = "start of the core", code = code.unwrap_or(0), "failed");
            Code::ServiceFault
        })?;
        let mut state = None;
        // The closure runs at once, so `state` is always there (`manager.rs:452`).
        let _ = manager.run_on_client_state(|handle| state = Some(handle.clone()));
        let state = state.ok_or(Code::ServiceFault)?;
        if !is_logged_in(&state) {
            // A damaged config that the core moved away can hold the account number (CI-11).
            config::delete_backups(dir);
        }
        let changes = state.subscribe();
        let lists = list_versions(&changes.borrow());
        tokio::spawn(follow(manager.subscribe(), changes, lists, events.clone()));
        Ok(Self { status: manager.subscribe(), manager, state, events, tasks: RefCell::default() })
    }
}

impl Core for Engine {
    type Sender = QuicWgConnPacketSender;

    fn view(&self) -> CoreView {
        // A copy, so that this thread never holds the two locks at the same time: a task of the core takes both (`manager.rs:319`).
        let status = self.status.borrow().vpn_status.clone();
        core_view(&status, self.state.borrow().config())
    }

    fn lists(&self) -> (Vec<Server>, Vec<Relay>) {
        let (exits, relays) = (self.state.get_cached_exit_list(), self.state.get_cached_relay_list());
        (
            exits.map(|list| list.value.exits.iter().map(server).collect()).unwrap_or_default(),
            relays.map(|list| list.value.iter().map(relay).collect()).unwrap_or_default(),
        )
    }

    fn knows_exit(&self, place: &Place) -> bool {
        // Use the current list even when the event about it still waits in Control.
        *place == Place::Any
            || self.state.get_cached_exit_list().is_none_or(|list| {
                let exits = &list.value.exits;
                exits.is_empty() || place.is_in(exits)
            })
    }

    fn has_relay(&self, id: &str) -> bool {
        self.state.get_cached_relay_list().is_some_and(|list| list.value.iter().any(|relay| relay.id == id))
    }

    fn settings(&self, settings: &Settings) {
        // The names of the flags: `config/feature_flags.rs:51`.
        self.state.set_feature_flag("quicFramePadding", settings.padding);
        self.state.set_feature_flag("forceSmallMtu", settings.small_mtu);
        // The core uses the lists only for its own servers, and the stored values stay for the mode `obscura` (DESIGN §5.6).
        let block = if settings.dns.mode == DnsMode::Obscura { settings.dns.block } else { BlockLists::default() };
        // The fields of `DnsContentBlock` are private, so it comes from JSON (`network_config.rs:96`). A test proves the names.
        let lists = serde_json::json!({
            "ad": block.ads, "tracker": block.trackers, "malware": block.malware,
            "adult": block.adult, "gambling": block.gambling, "socialMedia": block.social,
        });
        self.state.set_dns_content_block(serde_json::from_value(lists).unwrap_or_default());
        self.state.set_sni_relay(Some(settings.sni_host.clone()).filter(|host| !host.is_empty()));
        self.state.set_wg_key_max_age(u64::from(settings.key_age) * 24 * 60 * 60);
    }

    fn target(&self, args: Option<&Args>, on: Option<bool>) {
        self.state.set_tunnel_target_state(args.map(tunnel_args), on);
    }

    fn pin(&self, city: &City, on: bool) {
        let is_city = |pin: &PinnedLocation| pin.country_code == city.country && pin.city_code == city.city;
        let mut pins = self.state.borrow().config().pinned_locations.clone();
        if pins.iter().any(is_city) == on {
            return;
        }
        if on {
            let City { country: country_code, city: city_code } = city.clone();
            pins.push(PinnedLocation { country_code, city_code, pinned_at: SystemTime::now() });
        } else {
            pins.retain(|pin| !is_city(pin));
        }
        self.state.set_pinned_exits(pins);
    }

    fn act(&self, act: Act) {
        match act {
            Act::RetryNow => retry_connect_now(),
            Act::ApplyConfigAgain => self.state.refresh_os_network_config(),
            Act::ForgetConnections => self.state.forget_api_connections(),
            Act::RotateKey => self.state.rotate_wg_key(),
            Act::Wake => {
                // It sends a packet, and the main thread never runs packet code (DESIGN §4.2).
                let manager = self.manager.clone();
                tokio::spawn(async move { manager.wake() });
            }
            Act::NewAccount(is_open) => self.state.set_in_new_account_flow(is_open),
        }
    }

    fn number(&self) -> Option<AccountNumber> {
        let state = self.state.borrow();
        // `AccountNumber` has no function that takes a text of the core, so serde makes it.
        serde_json::from_value(state.config().account_id.as_ref()?.as_str().into()).ok()
    }

    fn traffic(&self) -> Traffic {
        if !matches!(self.status.borrow().vpn_status, VpnStatus::Connected { .. }) {
            return Traffic::default();
        }
        let stats = self.manager.traffic_stats();
        Traffic {
            connection: Some(stats.conn_id.to_string()),
            ms: stats.connected_ms,
            up: stats.tx_bytes,
            down: stats.rx_bytes,
            // 0 until the first answer to a probe (`quicwg.rs:216`).
            latency_ms: Some(stats.latest_latency_ms).filter(|ms| *ms > 0),
        }
    }

    fn start(&self, id: u64, call: Call) {
        let (manager, state, events) = (self.manager.clone(), self.state.clone(), self.events.clone());
        let task = tokio::spawn(async move {
            let step = call.step();
            let result = run(manager, state, call).await;
            if let Err(reason) = result {
                tracing::warn!(step, ?reason, "failed");
            }
            let _ = events.send(Event::Done(id, result));
        });
        let mut tasks = self.tasks.borrow_mut();
        tasks.retain(|_, task| !task.is_finished());
        tasks.insert(id, task.abort_handle());
    }

    fn stop(&self, id: u64) {
        if let Some(task) = self.tasks.borrow_mut().remove(&id) {
            task.abort();
        }
    }
}

impl Call {
    /// The name in the log.
    fn step(&self) -> &'static str {
        match self {
            Self::Login(_) => "login",
            Self::Create { .. } => "new account",
            Self::Logout => "logout",
            Self::Delete => "delete of the account",
            Self::Account => "account info",
            Self::Lists => "lists",
            Self::Trial => "service status",
        }
    }
}

/// The work of one task of `start`.
async fn run(manager: Arc<Manager>, state: ClientStateHandle, call: Call) -> Result<Outcome, Code> {
    match call {
        Call::Login(number) => login(&manager, &number).await?,
        Call::Create { referral } => create(&manager, &state, referral).await?,
        Call::Logout => {
            // It writes the disk before it returns (`client_state.rs:240`), and the worker must not wait. A second call after an error
            // writes the file again (CI-4).
            let result = task::spawn_blocking(move || manager.logout()).await;
            state.set_in_new_account_flow(false);
            result.map_err(|_| Code::Other)?.map_err(|_| Code::SaveFailed)?;
        }
        Call::Delete => {
            manager.delete_account().await?;
        }
        Call::Account => {
            manager.get_account_info().await?;
        }
        Call::Lists => {
            manager.maybe_update_exits(LIST_AGE).await?;
            manager.maybe_update_relays(LIST_AGE).await?;
        }
        Call::Trial => return Ok(Outcome::Trial(manager.get_service_status().await?.free_trial.available)),
    }
    Ok(Outcome::Done)
}

/// Asks the service for a token, and only then stores the account (`manager.rs:244`). The worker waits here for the write of the
/// file. This stops no packet: without an account there is no tunnel.
async fn login(manager: &Manager, number: &AccountNumber) -> Result<(), Code> {
    Ok(manager.login(AccountId::from_string_unchecked(number.as_str().to_owned()), true).await?)
}

async fn create(manager: &Arc<Manager>, state: &ClientStateHandle, referral: bool) -> Result<(), Code> {
    /// Ends the flow if the call ends without an account, by an error or by `stop`.
    struct Flow<'a>(&'a ClientStateHandle);
    impl Drop for Flow<'_> {
        fn drop(&mut self) {
            if !is_logged_in(self.0) {
                self.0.set_in_new_account_flow(false);
            }
        }
    }
    let number = AccountNumber::random().ok_or(Code::Other)?;
    let _flow = Flow(state);
    state.set_in_new_account_flow(true);
    // The service makes the account at the first login (BH-33).
    let result = login(manager, &number).await;
    // Also after `SaveFailed`: the account exists.
    if referral && is_logged_in(state) {
        let manager = manager.clone();
        tokio::spawn(async move {
            if let Err(error) = manager.use_referral_code(REFERRAL_CODE.to_owned()).await {
                tracing::warn!(step = "referral code", reason = ?Code::from(error), "failed");
            }
        });
    }
    result
}

/// Tells `Control` each change of the core. `Status` has no list, so a second watch looks at their versions (DESIGN §5.3.1). It runs
/// until the process ends.
async fn follow(
    mut status: watch::Receiver<Status>,
    mut state: watch::Receiver<ClientState>,
    mut lists: [Option<Vec<u8>>; 2],
    events: Events,
) {
    loop {
        let event = tokio::select! {
            changed = status.changed() => changed.map(|()| Some(Event::CoreChanged)),
            changed = state.changed() => changed.map(|()| {
                let new = list_versions(&state.borrow_and_update());
                (new != lists).then(|| {
                    lists = new;
                    Event::ListsChanged
                })
            }),
        };
        let Ok(event) = event else { return };
        if let Some(event) = event {
            let _ = events.send(event);
        }
    }
}

fn list_versions(state: &ClientState) -> [Option<Vec<u8>>; 2] {
    let Config { cached_exits: exits, cached_relays: relays, .. } = state.config();
    [exits.as_ref().map(|list| list.version_bytes().to_vec()), relays.as_ref().map(|list| list.version_bytes().to_vec())]
}

fn is_logged_in(state: &ClientStateHandle) -> bool {
    state.borrow().config().account_id.is_some()
}

// ---- The types of the core as those of the protocol, field by field. ----

/// `VpnStatus` comes from the status, all else from the config, which has each change at once.
fn core_view(status: &VpnStatus, config: &Config) -> CoreView {
    CoreView {
        tunnel: core_tunnel(status, config.cached_exits.as_ref().map(|list| &*list.value)),
        logged_in: config.account_id.is_some(),
        new_account: config.in_new_account_flow,
        account: config.cached_account_status.as_ref().map(|status| account(&status.account_info, status.last_updated_sec)),
        pins: config.pinned_locations.iter().map(|pin| City { country: pin.country_code.clone(), city: pin.city_code.clone() }).collect(),
        last: place(&config.last_exit_selector),
        last_chosen: Some(place(&config.last_chosen_exit_selector)).filter(|place| *place != Place::Any),
        exit: place(&config.tunnel_args.exit),
    }
}

fn core_tunnel(status: &VpnStatus, exits: Option<&ExitList>) -> CoreTunnel {
    match status {
        VpnStatus::Disconnected {} => CoreTunnel::Off,
        VpnStatus::Connecting { tunnel_args, connect_error, reconnecting } => {
            // The core has no own code for a place that is not in its list (CI-9). `Any` is in each list that is not empty.
            let is_unknown =
                exits.is_some_and(|list| !list.exits.is_empty() && !list.exits.iter().any(|exit| tunnel_args.exit.matches(exit)));
            let error = connect_error.map(connect_code).map(|code| if is_unknown { code.min(Code::UnknownExit) } else { code });
            CoreTunnel::Connecting { error, reconnecting: *reconnecting }
        }
        VpnStatus::Connected { exit, relay: entry, client_public_key, exit_public_key, transport, .. } => {
            CoreTunnel::Connected(Box::new(Tunnel {
                exit: server(exit),
                relay: relay(entry),
                transport: match transport {
                    TransportKind::Quic => Transport::Stealth,
                    TransportKind::WireguardUdp => Transport::Speed,
                    TransportKind::TcpTls => Transport::TcpTls,
                },
                exit_key: exit_public_key.to_string(),
                own_key: client_public_key.to_string(),
            }))
        }
    }
}

fn tunnel_args(args: &Args) -> TunnelArgs {
    let (mode, udp_mtu) = match args.transport {
        Transport::Stealth => (TunnelMode::Quic, None),
        // Only here: it is part of the target, so a change of it would connect another tunnel again.
        Transport::Speed => (TunnelMode::WireguardUdp, Some(args.speed_mtu)),
        Transport::TcpTls => (TunnelMode::TcpTls, None),
    };
    let country = |code: &String| CountryCode(code.clone());
    let city = |City { country: code, city }: &City| CityCode { country_code: country(code), city_code: city.clone() };
    TunnelArgs {
        exit: match &args.exit {
            Place::Any => ExitSelector::Any {},
            Place::Country(code) => ExitSelector::Country { country_code: country(code) },
            Place::City(place) => ExitSelector::City { city_code: city(place) },
            Place::One(id) => ExitSelector::Exit { id: id.clone() },
        },
        relay: match &args.entry {
            Place::Any => RelaySelector::Any {},
            Place::Country(code) => RelaySelector::Country { country_code: country(code) },
            Place::City(place) => RelaySelector::City { city_code: city(place) },
            Place::One(id) => RelaySelector::Relay { id: id.clone() },
        },
        mode,
        udp_mtu,
        hosting: args.hosting.rules(),
    }
}

fn place(exit: &ExitSelector) -> Place {
    match exit {
        ExitSelector::Any {} => Place::Any,
        ExitSelector::Country { country_code } => Place::Country(country_code.0.clone()),
        ExitSelector::City { city_code } => {
            Place::City(City { country: city_code.country_code.0.clone(), city: city_code.city_code.clone() })
        }
        ExitSelector::Exit { id } => Place::One(id.clone()),
    }
}

/// The same check as for a Server, without a copy of the list or a lookup of each hosting provider.
impl Host for OneExit {
    fn id(&self) -> &str {
        &self.id
    }
    fn country(&self) -> &str {
        &self.city_code.country_code.0
    }
    fn city(&self) -> &str {
        &self.city_code.city_code
    }
}

fn server(exit: &OneExit) -> Server {
    Server {
        id: exit.id.clone(),
        country: exit.city_code.country_code.0.clone(),
        city: exit.city_code.city_code.clone(),
        name: exit.city_name.clone(),
        server: exit.provider_id.clone(),
        provider: exit.provider_name.clone(),
        page: exit.provider_url.clone(),
        home: exit.provider_homepage_url.clone(),
        site: exit.datacenter_id,
        tier: exit.tier,
        hosting: of_exit(exit).map(str::to_owned),
    }
}

fn relay(relay: &OneRelay) -> Relay {
    Relay {
        id: relay.id.clone(),
        country: relay.city_code.country_code.0.clone(),
        city: relay.city_code.city_code.clone(),
        name: relay.city_name.clone(),
        address: relay.ip_v4.into(),
        ports: relay.ports.clone(),
        hosting: of_relay(relay).map(str::to_owned),
    }
}

/// Why the last connect failed (`errors.rs:27` of the core), as a problem of DESIGN §7.5.
fn connect_code(error: ConnectErrorCode) -> Code {
    match error {
        ConnectErrorCode::AccountExpired => Code::AccountExpired,
        ConnectErrorCode::ApiError => Code::ApiError,
        ConnectErrorCode::ApiRateLimitExceeded => Code::RateLimited,
        ConnectErrorCode::ApiUnreachable => Code::ApiUnreachable,
        ConnectErrorCode::InvalidAccountId => Code::InvalidAccount,
        ConnectErrorCode::NoAllowedServer => Code::NoAllowedServer,
        ConnectErrorCode::NoInternet => Code::NoInternet,
        ConnectErrorCode::NoLongerSupported => Code::TooOld,
        ConnectErrorCode::NoRelay => Code::NoRelay,
        ConnectErrorCode::NoSlotsLeft => Code::NoSlotsLeft,
        ConnectErrorCode::NotLoggedIn => Code::NotLoggedIn,
        ConnectErrorCode::Other => Code::Other,
        ConnectErrorCode::UdpHandshakeFailed => Code::UdpBlocked,
    }
}

/// The error of a request to the service, with the rules that the core has for its own commands (`manager_cmd.rs:93`). The text of the
/// error stays here: it can hold what the service sent.
impl From<ApiError> for Code {
    fn from(error: ApiError) -> Self {
        let ApiError::ApiClient(error) = error else { return Self::NotLoggedIn };
        match error {
            ClientError::ApiError(answer) => match answer.body.error {
                ApiErrorKind::InvalidAccountId {} => Self::InvalidAccount,
                ApiErrorKind::NoLongerSupported {} => Self::TooOld,
                ApiErrorKind::RateLimitExceeded { .. } => Self::RateLimited,
                ApiErrorKind::SignupLimitExceeded { .. } => Self::SignupLimit,
                _ => Self::ApiError,
            },
            ClientError::ProofOfWork(_) | ClientError::ProofOfWorkTimeout => Self::RateLimited,
            ClientError::RequestExecError(_) => Self::ApiUnreachable,
            ClientError::ResponseTooLarge | ClientError::InvalidHeaderValue | ClientError::Other(_) | ClientError::ProtocolError(_) => {
                Self::ApiError
            }
        }
    }
}

impl From<ConfigDirtyOrApiError> for Code {
    fn from(error: ConfigDirtyOrApiError) -> Self {
        match error {
            ConfigDirtyOrApiError::ApiError(error) => error.into(),
            // The core has the account, and its file does not.
            ConfigDirtyOrApiError::ConfigDirty(_) => Self::SaveFailed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        protocol::{Dns, Lock, Plan, to_json},
        sys::fake::{Line, log_of},
    };
    use obscuravpn_client::network_config::OsNetworkConfig;
    use serde_json::{Value, json};
    use std::{
        collections::BTreeMap,
        env, fs,
        io::{BufRead, BufReader, Read, Write},
        net::TcpListener,
        os::unix::fs::PermissionsExt,
        path::PathBuf,
        sync::{
            Mutex,
            atomic::{AtomicU32, Ordering},
        },
        thread,
    };
    use tokio::{sync::mpsc, time::timeout};

    /// Not a real number.
    const NUMBER: &str = "12345678901234567895";
    const LIMIT: Duration = Duration::from_secs(5);

    fn number() -> AccountNumber {
        serde_json::from_value(NUMBER.into()).unwrap()
    }

    fn city(country: &str, city: &str) -> City {
        City { country: country.into(), city: city.into() }
    }

    // ---- `view` ----

    struct Parts {
        on: bool,
        core: Option<CoreView>,
        sys: Sys,
        net: Net,
        own: Own,
    }

    impl Parts {
        fn view(&self) -> State {
            view(self.on, self.core.clone(), &self.sys, &self.net, self.own.clone())
        }

        /// The parts of a daemon that connects and has no problem.
        fn connecting() -> Self {
            let tunnel = CoreTunnel::Connecting { error: None, reconnecting: false };
            let sys = Sys { device: true, lock: Lock::Ok, ..Sys::default() };
            let own = Own { settings: Settings::default(), exit: Place::Country("SE".into()), mine: true };
            Self { on: true, core: Some(core(tunnel)), sys, net: Net { online: true, ..Net::default() }, own }
        }

        fn connected() -> Self {
            Self { core: Some(core(CoreTunnel::Connected(Box::new(states()["connected"].tunnel.clone().unwrap())))), ..Self::connecting() }
        }
    }

    fn core(tunnel: CoreTunnel) -> CoreView {
        let (last, exit) = (Place::Any, Place::Any);
        CoreView { tunnel, logged_in: true, new_account: false, account: None, pins: Vec::new(), last, last_chosen: None, exit }
    }

    fn states() -> BTreeMap<String, State> {
        let mut fixture: Value = serde_json::from_str(include_str!("../../fixtures/ipc.json")).unwrap();
        serde_json::from_value(fixture["states"].take()).unwrap()
    }

    #[test]
    fn view_makes_each_state_of_the_contract() {
        for (name, state) in states() {
            let is = |code| state.problem == Some(code);
            let error = state.problem.filter(|code| [Code::NoRelay, Code::NoInternet, Code::AccountExpired].contains(code));
            let tunnel = match (&state.tunnel, state.phase) {
                (Some(tunnel), _) => CoreTunnel::Connected(Box::new(tunnel.clone())),
                (None, Phase::Off) => CoreTunnel::Off,
                (None, _) => CoreTunnel::Connecting { error, reconnecting: state.reconnecting },
            };
            let parts = Parts {
                on: state.phase != Phase::Off,
                core: state.account.map(|account| CoreView {
                    logged_in: account.logged_in,
                    new_account: account.new_account,
                    // The three fields that `view` sets do not come from here.
                    account: Some(Account { logged_in: false, mine: false, new_account: false, ..account }),
                    pins: state.pins.clone(),
                    last: state.last.clone(),
                    last_chosen: state.last_chosen.clone(),
                    ..core(tunnel)
                }),
                sys: Sys { lock: state.lock, old_flows: state.old_flows, device: true, ..Sys::default() },
                net: Net { online: state.online, other_vpn: is(Code::OtherVpn), dns_late: false },
                own: Own {
                    settings: state.settings.clone(),
                    exit: state.target.clone().unwrap_or_default(),
                    mine: state.account.is_some_and(|account| account.mine),
                },
            };
            assert_eq!(parts.view(), state, "{name}");
        }
    }

    #[test]
    fn the_phase_is_connected_only_with_a_tunnel_and_a_reader_and_rules_that_let_it_work() {
        let state = Parts::connected().view();
        assert_eq!((state.phase, state.problem, state.tunnel.is_some()), (Phase::Connected, None, true));

        // The core still says "connected" in the next three cases.
        let mut dead = Parts::connected();
        dead.sys.device = false;
        let mut blocked = Parts::connected();
        blocked.sys.blocked = true;
        let mut off = Parts::connected();
        off.on = false;
        for (parts, phase, problem) in [
            (dead, Phase::Connecting, Some(Code::SetupFailed)),
            (blocked, Phase::Connecting, Some(Code::LockFailed)),
            (off, Phase::Off, None),
        ] {
            let state = parts.view();
            assert_eq!((state.phase, state.problem, state.tunnel), (phase, problem, None));
        }

        // The core did not see the wish yet, or does not know yet that it is gone.
        let mut late = Parts::connecting();
        late.core = Some(core(CoreTunnel::Off));
        assert_eq!((late.view().phase, late.view().problem), (Phase::Connecting, None));
        late.core = Some(core(CoreTunnel::Connecting { error: Some(Code::NoRelay), reconnecting: true }));
        assert_eq!((late.view().reconnecting, late.view().target), (true, Some(Place::Country("SE".into()))));
        late.on = false;
        let state = late.view();
        assert_eq!((state.phase, state.problem, state.reconnecting, state.target), (Phase::Off, None, false, None));
    }

    #[test]
    fn the_most_important_problem_shows_and_in_the_phase_off_only_two_exist() {
        fn error(parts: &mut Parts, code: Code) {
            if let Some(core) = &mut parts.core {
                core.tunnel = CoreTunnel::Connecting { error: Some(code), reconnecting: false };
            }
        }
        type Cause = (Code, fn(&mut Parts));
        let causes: [Cause; 16] = [
            (Code::ServiceFault, |parts| parts.core = None),
            (Code::UnlockFailed, |parts| parts.sys.unlock_failed = true),
            (Code::LockFailed, |parts| parts.sys.blocked = true),
            (Code::OtherVpn, |parts| parts.net.other_vpn = true),
            (Code::SetupFailed, |parts| parts.sys.setup_failed = true),
            (Code::DnsFailed, |parts| parts.sys.dns_failed = true),
            (Code::DnsFailed, |parts| parts.net.dns_late = true),
            (Code::NotLoggedIn, |parts| error(parts, Code::NotLoggedIn)),
            (Code::AccountExpired, |parts| error(parts, Code::AccountExpired)),
            (Code::UnknownExit, |parts| error(parts, Code::UnknownExit)),
            (Code::NoAllowedServer, |parts| error(parts, Code::NoAllowedServer)),
            (Code::UdpBlocked, |parts| error(parts, Code::UdpBlocked)),
            (Code::NoInternet, |parts| error(parts, Code::NoInternet)),
            (Code::ApiUnreachable, |parts| error(parts, Code::ApiUnreachable)),
            (Code::RateLimited, |parts| error(parts, Code::RateLimited)),
            (Code::Other, |parts| error(parts, Code::Other)),
        ];
        assert_eq!(Parts::connecting().view().problem, None);
        for (place, (first, cause)) in causes.iter().enumerate() {
            // The core has only one error, so the causes after the seventh do not come together.
            for (second, other) in causes.iter().take(7).chain([&causes[place]]) {
                let mut parts = Parts::connecting();
                other(&mut parts);
                cause(&mut parts);
                assert_eq!(parts.view().problem, Some(*first.min(second)), "{first:?} {second:?}");
                parts.on = false;
                let expected = Some(*first.min(second)).filter(|code| *code <= Code::UnlockFailed);
                assert_eq!(parts.view().problem, expected, "off, {first:?} {second:?}");
            }
        }
    }

    #[test]
    fn mine_is_true_only_for_the_user_who_logged_in() {
        let mine = |logged_in, mine| {
            let mut parts = Parts::connecting();
            parts.core = Some(CoreView { logged_in, ..core(CoreTunnel::Off) });
            parts.own.mine = mine;
            parts.view().account.unwrap()
        };
        assert!(mine(true, true).mine && !mine(true, false).mine && !mine(false, true).mine);
        // Before the first answer of the API, nobody says that the account is not active.
        assert!(mine(true, true).active && mine(true, true).plan.is_none());
    }

    // ---- The types of the core ----

    fn exit_json() -> Value {
        json!({
            "id": "exit-1", "country_code": "SE", "city_code": "got", "city_name": "Gothenburg", "provider_id": "se-got-wg-001",
            "provider_name": "Example VPN", "provider_url": "https://example.com/servers/se-got-wg-001",
            "provider_homepage_url": "https://example.com", "datacenter_id": 3, "tier": 1,
        })
    }

    fn relay_json() -> Value {
        json!({
            "id": "relay-1", "country_code": "DE", "city_code": "fra", "city_name": "Frankfurt", "preferred_exits": [{"id": "exit-1"}],
            "ip_v4": "198.51.100.7", "ports": [443, 50000], "tls_cert": "AAEC",
        })
    }

    /// The tunnel of the contract as the core gives it. The table of the core has a company for the block `se-got-wg-0`, and none
    /// for a documentation address.
    fn tunnel_of_the_core() -> Tunnel {
        let mut tunnel = states()["connected"].tunnel.clone().unwrap();
        tunnel.exit.hosting = of_exit(&serde_json::from_value(exit_json()).unwrap()).map(str::to_owned);
        assert!(tunnel.exit.hosting.is_some());
        tunnel.relay.hosting = None;
        tunnel
    }

    #[test]
    fn a_connected_status_gives_the_tunnel_of_the_contract_in_each_transport() {
        for (kind, transport) in [("quic", Transport::Stealth), ("wireguardUdp", Transport::Speed), ("tcpTls", Transport::TcpTls)] {
            let status = json!({"connected": {
                "tunnelArgs": {"exit": {"any": {}}}, "exit": exit_json(), "relay": relay_json(), "transport": kind,
                "exitPublicKey": "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE=",
                "clientPublicKey": "AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI=",
            }});
            let expected = Tunnel { transport, ..tunnel_of_the_core() };
            let status = serde_json::from_value(status).unwrap();
            assert_eq!(core_tunnel(&status, None), CoreTunnel::Connected(Box::new(expected)));
        }
    }

    #[test]
    fn each_error_of_a_connect_has_its_code_and_an_unknown_exit_counts_only_after_a_failed_try() {
        let connecting = |error: Option<&str>, exit: Value, exits: Option<Value>| {
            let status = json!({"connecting": {"tunnelArgs": {"exit": exit}, "connectError": error, "reconnecting": false}});
            let exits: Option<ExitList> = exits.map(|exits| serde_json::from_value(json!({"exits": exits})).unwrap());
            match core_tunnel(&serde_json::from_value(status).unwrap(), exits.as_ref()) {
                CoreTunnel::Connecting { error, reconnecting: false } => error,
                other => panic!("{other:?}"),
            }
        };
        for (name, code) in [
            ("accountExpired", Code::AccountExpired),
            ("apiError", Code::ApiError),
            ("apiRateLimitExceeded", Code::RateLimited),
            ("apiUnreachable", Code::ApiUnreachable),
            ("invalidAccountId", Code::InvalidAccount),
            ("noAllowedServer", Code::NoAllowedServer),
            ("noInternet", Code::NoInternet),
            ("noLongerSupported", Code::TooOld),
            ("noRelay", Code::NoRelay),
            ("noSlotsLeft", Code::NoSlotsLeft),
            ("notLoggedIn", Code::NotLoggedIn),
            ("other", Code::Other),
            ("udpHandshakeFailed", Code::UdpBlocked),
        ] {
            assert_eq!(connecting(Some(name), json!({"any": {}}), None), Some(code), "{name}");
            // The place is gone from the list: the more important code shows.
            let gone = connecting(Some(name), json!({"country": {"country_code": "CH"}}), Some(json!([exit_json()])));
            assert_eq!(gone, Some(code.min(Code::UnknownExit)), "{name}");
        }
        let list = || Some(json!([exit_json()]));
        for exit in [
            json!({"any": {}}),
            json!({"country": {"country_code": "SE"}}),
            json!({"city": {"country_code": "SE", "city_code": "got"}}),
            json!({"exit": {"id": "exit-1"}}),
        ] {
            assert_eq!(connecting(Some("other"), exit, list()), Some(Code::Other));
        }
        assert_eq!(connecting(Some("other"), json!({"exit": {"id": "exit-9"}}), list()), Some(Code::UnknownExit));
        // No error yet, no list yet, an empty list.
        assert_eq!(connecting(None, json!({"exit": {"id": "exit-9"}}), list()), None);
        assert_eq!(connecting(Some("other"), json!({"exit": {"id": "exit-9"}}), None), Some(Code::Other));
        assert_eq!(connecting(Some("other"), json!({"exit": {"id": "exit-9"}}), Some(json!([]))), Some(Code::Other));
    }

    // ---- The real core, with a service on this Mac ----

    /// The answer of a path: a status and a JSON text.
    type Answer = (u16, String);
    /// In place of a status: no answer comes, or the connection closes without one.
    const NEVER: u16 = 0;
    const CLOSED: u16 = 1;

    /// The API on this Mac. Each path always answers. So the client of the core never tries the backup host, which would be the real one.
    struct Service {
        url: String,
        answers: Arc<Mutex<HashMap<String, Answer>>>,
        /// `METHOD /path` and the body.
        requests: Arc<Mutex<Vec<(String, String)>>>,
    }

    impl Service {
        fn new() -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}/", listener.local_addr().unwrap());
            let service = Self { url, answers: Arc::default(), requests: Arc::default() };
            service.answer("POST /token2", 200, json!({"auth_token": "token-1", "url_override": null}));
            service.answer("GET /exits2", 200, json!({"exits": [exit_json()]}));
            service.answer("GET /relays", 200, json!([relay_json()]));
            service.answer("GET /status", 200, status_json(true));
            service.answer("GET /account", 200, info_json());
            for path in ["DELETE /account", "POST /referral/use", "POST /cache_wg_key"] {
                service.answer(path, 200, json!({}));
            }
            let (answers, requests) = (service.answers.clone(), service.requests.clone());
            thread::spawn(move || {
                for stream in listener.incoming() {
                    let (answers, requests, mut stream) = (answers.clone(), requests.clone(), stream.unwrap());
                    thread::spawn(move || {
                        let mut reader = BufReader::new(stream.try_clone().unwrap());
                        let (mut head, mut length) = (String::new(), 0);
                        reader.read_line(&mut head).unwrap();
                        loop {
                            let mut line = String::new();
                            reader.read_line(&mut line).unwrap();
                            let line = line.trim().to_ascii_lowercase();
                            if let Some(value) = line.strip_prefix("content-length:") {
                                length = value.trim().parse().unwrap();
                            }
                            if line.is_empty() {
                                break;
                            }
                        }
                        let mut body = vec![0; length];
                        reader.read_exact(&mut body).unwrap();
                        let path = head.trim_end_matches(" HTTP/1.1\r\n").to_owned();
                        let (status, answer) = answers.lock().unwrap()[&path].clone();
                        requests.lock().unwrap().push((path, String::from_utf8(body).unwrap()));
                        match status {
                            NEVER => thread::sleep(Duration::from_secs(60)),
                            CLOSED => {}
                            _ => {
                                let head = format!("HTTP/1.1 {status} \r\ncontent-type: application/json\r\nconnection: close");
                                write!(stream, "{head}\r\ncontent-length: {}\r\n\r\n{answer}", answer.len()).unwrap();
                            }
                        }
                    });
                }
            });
            service
        }

        fn answer(&self, path: &str, status: u16, body: Value) {
            self.answers.lock().unwrap().insert(path.to_owned(), (status, body.to_string()));
        }

        fn error(&self, path: &str, kind: Value) {
            // Some services repeat what they got.
            self.answer(path, 400, json!({"error": kind, "msg": format!("no account {NUMBER}")}));
        }

        fn requests(&self, path: &str) -> Vec<String> {
            self.requests.lock().unwrap().iter().filter(|(head, _)| head == path).map(|(_, body)| body.clone()).collect()
        }
    }

    fn status_json(available: bool) -> Value {
        let nnn = json!({"claimed_months_target": 0, "claimed_months_total": 0, "submissions_open": false});
        json!({"free_trial": {"available": available}, "nnn": nnn})
    }

    fn info_json() -> Value {
        json!({
            "id": NUMBER, "active": true, "has_paid": true, "auto_renews": null, "current_expiry": 1_798_761_600, "nnn": null,
            "primary_funding": "top_up", "top_up": null, "apple_subscription": null, "google_subscription": null,
            "stripe_subscription": null, "free_trial": null, "free_month_on_next_payment": false, "has_referrer": false,
            "received_free_months": 0, "referral_code": "abc", "monero_pending_payments": [],
        })
    }

    /// The folder `core` of one test.
    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let path = env::temp_dir().join(format!("ombrad-core-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        /// The texts of all files.
        fn texts(&self) -> String {
            fs::read_dir(&self.0).unwrap().map(|entry| fs::read_to_string(entry.unwrap().path()).unwrap()).collect()
        }

        /// A full disk: with `false`, each write fails.
        fn permit_writes(&self, on: bool) {
            fs::set_permissions(&self.0, fs::Permissions::from_mode(if on { 0o700 } else { 0o500 })).unwrap();
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            self.permit_writes(true);
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    /// The engine with the real core, and what `Control` gets from it. The Mac has no network, so the core contacts no relay.
    struct Daemon {
        engine: Engine,
        events: mpsc::UnboundedReceiver<Event<QuicWgConnPacketSender>>,
        /// The core stops to follow the network when this one goes away.
        _network: watch::Sender<Option<NetworkInterface>>,
        configs: Vec<OsNetworkConfig>,
        lists_changed: u32,
        last_id: u64,
    }

    impl Daemon {
        fn start(folder: &Folder) -> Result<Self, Code> {
            let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
            let (sender, events) = mpsc::unbounded_channel();
            let (network, interface) = watch::channel(None);
            let engine = Engine::new(&folder.0, Bridge::new(sender.clone()).0, interface, sender)?;
            Ok(Self { engine, events, _network: network, configs: Vec::new(), lists_changed: 0, last_id: 0 })
        }

        /// The next event. It answers each config, as `Control` does.
        async fn next(&mut self) -> Event<QuicWgConnPacketSender> {
            let event = timeout(LIMIT, self.events.recv()).await.expect("an event in 5 s").unwrap();
            match event {
                Event::ListsChanged => self.lists_changed += 1,
                Event::Config(config, _, reply) => {
                    self.configs.push(config);
                    let _ = reply.send(Ok(()));
                    return Event::CoreChanged;
                }
                _ => {}
            }
            event
        }

        async fn call(&mut self, call: Call) -> Result<Outcome, Code> {
            self.last_id += 1;
            self.engine.start(self.last_id, call);
            loop {
                if let Event::Done(id, result) = self.next().await {
                    assert_eq!(id, self.last_id);
                    return result;
                }
            }
        }

        /// Waits until the view has this property. It looks only after an event, so this also proves that the change sends one.
        async fn until(&mut self, condition: impl Fn(&CoreView) -> bool) {
            while !condition(&self.engine.view()) {
                self.next().await;
            }
        }

        fn config(&self) -> Config {
            self.engine.state.borrow().config().clone()
        }
    }

    /// Runs the work on one thread, and gives its log. **So for each of these tests: the account number is in no line, also in none of the
    /// core and its crates**, and the core never used the network.
    fn log_of_work(work: impl Future<Output = ()>) -> Vec<Line> {
        // The end of the runtime also ends the core and the thread that writes its file.
        let ((), lines) = log_of(|| tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(work));
        for line in &lines {
            assert!(!line.text.contains(NUMBER), "{line:?}");
            // "trying again with alternative hosts" in `client.rs` of the API crate.
            assert!(!line.text.contains("XfTLkg6w"), "{line:?}");
        }
        lines
    }

    /// The same with the parts that most tests need.
    fn with_daemon(test: impl AsyncFnOnce(Daemon, &Service, &Folder)) -> Vec<Line> {
        let (folder, service) = (Folder::new(), Service::new());
        fs::write(folder.0.join("config.json"), json!({"api_url": service.url}).to_string()).unwrap();
        log_of_work(async { test(Daemon::start(&folder).unwrap(), &service, &folder).await })
    }

    fn steps(lines: &[Line]) -> Vec<&str> {
        lines.iter().filter_map(|line| line.step.as_deref()).collect()
    }

    /// The full life of an account. The number is in no value that leaves the engine, except the one of `number`.
    #[test]
    fn a_login_gives_the_account_and_the_lists_and_only_number_gives_the_number() {
        let lines = with_daemon(async |mut daemon, service, folder| {
            let mut texts = Vec::new();
            let mut look = |daemon: &Daemon| {
                let core = daemon.engine.view();
                let own = Own { settings: Settings::default(), exit: core.exit.clone(), mine: true };
                let state = view(true, Some(core.clone()), &Sys::default(), &Net::default(), own);
                texts.extend([format!("{core:?} {state:?} {:?} {:?}", daemon.engine.number(), daemon.engine.lists()), to_json(&state)]);
                core
            };
            assert!(!look(&daemon).logged_in && daemon.engine.number().is_none());
            assert_eq!(daemon.call(Call::Account).await, Err(Code::NotLoggedIn));

            assert_eq!(daemon.call(Call::Login(number())).await, Ok(Outcome::Done));
            assert!(look(&daemon).logged_in && look(&daemon).account.is_none());
            assert_eq!(daemon.engine.number(), Some(number()));
            daemon.until(|core| core.logged_in).await;

            daemon.call(Call::Account).await.unwrap();
            let account = look(&daemon).account.unwrap();
            assert_eq!((account.plan, account.until, account.active), (Some(Plan::Expires), Some(1_798_761_600), true));
            assert!(account.checked.is_some_and(|checked| checked > 1_700_000_000));

            assert_eq!((daemon.engine.lists(), daemon.lists_changed), ((vec![], vec![]), 0));
            daemon.call(Call::Lists).await.unwrap();
            let connected = tunnel_of_the_core();
            assert_eq!(daemon.engine.lists(), (vec![connected.exit], vec![connected.relay]));
            while daemon.lists_changed == 0 {
                daemon.next().await;
            }
            // A second call in the same minute asks nobody.
            daemon.call(Call::Lists).await.unwrap();
            assert_eq!((service.requests("GET /exits2").len(), service.requests("GET /relays").len()), (1, 1));

            assert_eq!(daemon.engine.traffic(), Traffic::default());
            assert_eq!(daemon.call(Call::Trial).await, Ok(Outcome::Trial(true)));
            service.error("DELETE /account", json!({"InternalError": {}}));
            assert_eq!(daemon.call(Call::Delete).await, Err(Code::ApiError));
            assert!(look(&daemon).logged_in);
            service.answer("DELETE /account", 200, json!({}));
            assert_eq!(daemon.call(Call::Delete).await, Ok(Outcome::Done));

            assert!(folder.texts().contains(NUMBER));
            assert_eq!(daemon.call(Call::Logout).await, Ok(Outcome::Done));
            assert_eq!((look(&daemon), daemon.engine.number()), (CoreView { logged_in: false, ..core(CoreTunnel::Off) }, None));
            assert!(!folder.texts().contains(NUMBER));
            // One event for each list at most, and one when the log out deletes both.
            daemon.until(|core| !core.logged_in).await;
            assert!((2..=3).contains(&daemon.lists_changed), "{}", daemon.lists_changed);

            texts.push(format!("{:?}", Call::Login(number())));
            for text in texts {
                assert!(!text.contains(NUMBER), "{text}");
            }
            assert!(service.requests("POST /token2")[0].contains(NUMBER));
        });
        assert_eq!(steps(&lines), ["account info", "delete of the account"]);
        assert!(lines.iter().any(|line| line.text == "failed step=delete of the account reason=ApiError"));
    }

    #[test]
    fn each_error_of_the_service_has_its_code() {
        with_daemon(async |mut daemon, service, _| {
            for (kind, code) in [
                (json!({"InvalidAccountId": {}}), Code::InvalidAccount),
                (json!({"NoLongerSupported": {}}), Code::TooOld),
                (json!({"RateLimitExceeded": {"pow_challenge": null}}), Code::RateLimited),
                (json!({"SignupLimitExceeded": {"pow_challenge": null}}), Code::SignupLimit),
                (json!({"AccountExpired": {}}), Code::ApiError),
                (json!({"InternalError": {}}), Code::ApiError),
                (json!({"NewError": {}}), Code::ApiError),
            ] {
                service.error("GET /status", kind.clone());
                service.error("POST /token2", kind);
                assert_eq!(daemon.call(Call::Trial).await, Err(code));
                assert_eq!(daemon.call(Call::Login(number())).await, Err(code));
            }
            service.answer("GET /status", 200, json!({"other": NUMBER}));
            assert_eq!(daemon.call(Call::Trial).await, Err(Code::ApiError));
            service.answer("GET /status", CLOSED, json!({}));
            assert_eq!(daemon.call(Call::Trial).await, Err(Code::ApiUnreachable));
            service.answer("GET /status", 200, status_json(false));
            assert_eq!(daemon.call(Call::Trial).await, Ok(Outcome::Trial(false)));
            assert!(!daemon.engine.view().logged_in);
            // The service asked for a proof of work, and this Mac was too slow.
            assert_eq!(Code::from(ApiError::ApiClient(ClientError::ProofOfWorkTimeout)), Code::RateLimited);
        });
    }

    #[test]
    fn a_new_account_opens_the_flow_and_sends_the_referral_only_if_the_user_wants_it() {
        for referral in [false, true] {
            with_daemon(async |mut daemon, service, _| {
                // An error of the referral does not reach the user.
                service.error("POST /referral/use", json!({"AlreadyReferred": {}}));
                assert_eq!(daemon.call(Call::Create { referral }).await, Ok(Outcome::Done));
                daemon.until(|core| core.logged_in && core.new_account).await;
                let made = daemon.engine.number().unwrap();
                assert!(service.requests("POST /token2")[0].contains(made.as_str()));
                timeout(LIMIT, async {
                    while service.requests("POST /referral/use").len() < usize::from(referral) {
                        tokio::time::sleep(Duration::from_millis(1)).await;
                    }
                })
                .await
                .unwrap();
                daemon.engine.act(Act::NewAccount(false));
                daemon.until(|core| !core.new_account).await;
                assert_eq!(daemon.engine.number(), Some(made));
                let sent = service.requests("POST /referral/use");
                assert_eq!(sent, if referral { vec![json!({"code": REFERRAL_CODE}).to_string()] } else { vec![] });
            });
        }
    }

    #[test]
    fn a_new_account_that_fails_or_stops_closes_the_flow() {
        with_daemon(async |mut daemon, service, _| {
            service.error("POST /token2", json!({"SignupLimitExceeded": {"pow_challenge": null}}));
            assert_eq!(daemon.call(Call::Create { referral: true }).await, Err(Code::SignupLimit));
            assert!(!daemon.engine.view().new_account);

            service.answer("POST /token2", NEVER, json!({}));
            for (id, call) in [(100, Call::Create { referral: true }), (101, Call::Login(number()))] {
                let is_new = call != Call::Login(number());
                let sent = service.requests("POST /token2").len();
                daemon.engine.start(id, call);
                while service.requests("POST /token2").len() == sent {
                    tokio::time::sleep(Duration::from_millis(1)).await;
                }
                assert_eq!(daemon.engine.view().new_account, is_new);
                daemon.engine.stop(id);
                daemon.until(|core| !core.new_account).await;
            }
            // The two calls are gone, and the engine works.
            daemon.engine.stop(101);
            daemon.engine.stop(999);
            assert_eq!(daemon.call(Call::Trial).await, Ok(Outcome::Trial(true)));
            assert!(!daemon.engine.view().logged_in && service.requests("POST /referral/use").is_empty());
        });
    }

    #[test]
    fn a_disk_that_does_not_write_gives_save_failed_and_a_second_logout_deletes_the_number() {
        with_daemon(async |mut daemon, _, folder| {
            folder.permit_writes(false);
            assert_eq!(daemon.call(Call::Create { referral: false }).await, Err(Code::SaveFailed));
            // The account exists, so the user must see its number (SE-16).
            let core = daemon.engine.view();
            assert!(core.logged_in && core.new_account);
            let made = daemon.engine.number().unwrap();

            folder.permit_writes(true);
            daemon.call(Call::Logout).await.unwrap();
            assert_eq!(daemon.call(Call::Login(made.clone())).await, Ok(Outcome::Done));
            folder.permit_writes(false);
            assert_eq!(daemon.call(Call::Logout).await, Err(Code::SaveFailed));
            assert!(!daemon.engine.view().logged_in && !daemon.engine.view().new_account);
            assert!(folder.texts().contains(made.as_str()));
            folder.permit_writes(true);
            assert_eq!(daemon.call(Call::Logout).await, Ok(Outcome::Done));
            assert!(!folder.texts().contains(made.as_str()));
        });
    }

    #[test]
    fn the_settings_push_reaches_the_core_and_a_login_makes_it_necessary() {
        with_daemon(async |mut daemon, _, _| {
            let block = BlockLists { ads: true, trackers: false, malware: true, adult: false, gambling: true, social: true };
            let settings = Settings {
                small_mtu: true,
                sni_host: "cdn.example.org".into(),
                key_age: 1,
                dns: Dns { block, ..Dns::default() },
                ..Settings::default()
            };
            let pushed = |daemon: &Daemon| {
                let Config { feature_flags, dns_content_block, sni_relay, wg_key_max_age_secs, .. } = daemon.config();
                let flags = [feature_flags.quic_frame_padding, feature_flags.force_small_mtu].map(|flag| flag == Some(true));
                (flags, serde_json::to_value(dns_content_block).unwrap(), sni_relay, wg_key_max_age_secs)
            };
            let lists = |on: [bool; 6]| {
                let names = ["ad", "tracker", "malware", "adult", "gambling", "socialMedia"];
                Value::Object(names.into_iter().map(str::to_owned).zip(on.map(Value::from)).collect())
            };
            let expected =
                || ([true, true], lists([true, false, true, false, true, true]), Some("cdn.example.org".to_owned()), Some(86_400));
            daemon.engine.settings(&settings);
            assert_eq!(pushed(&daemon), expected());

            // The core forgets all of it at a change of the account, so `Control` pushes again (CI-4).
            daemon.call(Call::Login(number())).await.unwrap();
            assert_eq!(pushed(&daemon), ([false, false], lists([false; 6]), None, None));
            daemon.engine.settings(&settings);
            assert_eq!(pushed(&daemon), expected());

            for mode in [DnsMode::Custom, DnsMode::System] {
                let settings = Settings {
                    dns: Dns { mode, ..settings.dns.clone() },
                    key_age: 0,
                    padding: false,
                    sni_host: String::new(),
                    ..settings.clone()
                };
                daemon.engine.settings(&settings);
                assert_eq!(pushed(&daemon), ([false, true], lists([false; 6]), None, Some(0)));
            }
        });
    }

    #[test]
    fn the_target_reaches_the_core_with_each_kind_of_place_and_the_rules_and_the_mtu_only_for_speed() {
        with_daemon(async |daemon, _, _| {
            let sent = || serde_json::to_value(daemon.config().tunnel_args).unwrap();
            let hosting = states()["connecting"].settings.hosting.clone();
            let args =
                |place: Place, transport| Args { exit: place.clone(), entry: place, transport, speed_mtu: 1400, hosting: hosting.clone() };
            let code = json!({"country_code": "SE", "city_code": "got"});
            for (place, exit, relay) in [
                (Place::Any, json!({"any": {}}), json!({"any": {}})),
                (Place::Country("SE".into()), json!({"country": {"country_code": "SE"}}), json!({"country": {"country_code": "SE"}})),
                (Place::City(city("SE", "got")), json!({"city": code}), json!({"city": code})),
                (Place::One("x-1".into()), json!({"exit": {"id": "x-1"}}), json!({"relay": {"id": "x-1"}})),
            ] {
                for (transport, mode, mtu) in [
                    (Transport::Stealth, "quic", Value::Null),
                    (Transport::Speed, "wireguardUdp", json!(1400)),
                    (Transport::TcpTls, "tcpTls", Value::Null),
                ] {
                    daemon.engine.target(Some(&args(place.clone(), transport)), None);
                    let hosting =
                        json!({"different": true, "excludedEntry": ["Sample Hosting"], "excludedExit": ["Other Hosting", "Test Hosting"]});
                    assert_eq!(sent(), json!({"exit": exit, "relay": relay, "mode": mode, "udpMtu": mtu, "hosting": hosting}));
                    assert_eq!(daemon.engine.view().exit, place);
                }
            }
            let last = sent();
            assert!(!daemon.config().tunnel_active);
            daemon.engine.target(None, Some(true));
            assert!(daemon.config().tunnel_active);
            daemon.engine.target(None, None);
            assert!(daemon.config().tunnel_active && sent() == last);
            daemon.engine.target(None, Some(false));
            assert!(!daemon.config().tunnel_active);
        });
    }

    #[test]
    fn pins_keep_their_order_and_a_pin_that_is_there_already_changes_nothing() {
        with_daemon(async |mut daemon, _, _| {
            let cities = [city("SE", "got"), city("DE", "ber"), city("SE", "sto")];
            for city in &cities {
                daemon.engine.pin(city, true);
            }
            daemon.engine.pin(&cities[0], true);
            daemon.until(|core| core.pins == cities).await;
            daemon.engine.pin(&cities[1], false);
            daemon.engine.pin(&cities[1], false);
            daemon.until(|core| core.pins == [city("SE", "got"), city("SE", "sto")]).await;
        });
    }

    #[test]
    fn the_core_asks_control_for_the_device_and_its_error_shows_in_the_view() {
        with_daemon(async |mut daemon, _, _| {
            assert_eq!(daemon.engine.view().tunnel, CoreTunnel::Off);
            let exit = Place::Country("SE".into());
            let (entry, transport, hosting) = (Place::Any, Transport::Stealth, Hosting::default());
            daemon.engine.target(Some(&Args { exit, entry, transport, speed_mtu: 1280, hosting }), Some(true));
            daemon.until(|core| core.tunnel == CoreTunnel::Connecting { error: Some(Code::NoInternet), reconnecting: false }).await;
            while daemon.configs.is_empty() {
                daemon.next().await;
            }
            assert_eq!(daemon.configs, [OsNetworkConfig::dummy(Default::default(), false)]);
            assert_eq!(daemon.engine.traffic(), Traffic::default());
            // None of them has an answer, and without a network they change nothing.
            for act in [Act::RetryNow, Act::ApplyConfigAgain, Act::ForgetConnections, Act::Wake] {
                daemon.engine.act(act);
            }
            daemon.engine.target(None, Some(false));
            daemon.until(|core| core.tunnel == CoreTunnel::Off).await;
        });
    }

    #[test]
    fn a_new_key_is_another_key() {
        with_daemon(async |mut daemon, _, _| {
            daemon.call(Call::Login(number())).await.unwrap();
            daemon.engine.act(Act::RotateKey);
            let first = daemon.config().wireguard_key_cache;
            daemon.engine.act(Act::RotateKey);
            assert!(daemon.config().wireguard_key_cache != first);
        });
    }

    #[test]
    fn a_config_that_cannot_be_read_is_a_fault_and_a_damaged_one_leaves_no_copy_of_the_number() {
        let folder = Folder::new();
        fs::create_dir(folder.0.join("config.json")).unwrap();
        let lines = log_of_work(async { assert_eq!(Daemon::start(&folder).err(), Some(Code::ServiceFault)) });
        assert!(lines.iter().any(|line| line.text == format!("failed step=start of the core code={}", libc::EISDIR)), "{lines:?}");

        fs::remove_dir(folder.0.join("config.json")).unwrap();
        fs::write(folder.0.join("config.json"), format!("{{\"account_id\": \"{NUMBER}\"")).unwrap();
        log_of_work(async {
            let daemon = Daemon::start(&folder).unwrap();
            assert!(!daemon.engine.view().logged_in);
            assert!(!folder.texts().contains(NUMBER));
        });
    }

    // ---- Source search (DESIGN §5.1) ----

    /// The files of `src/` with their paths.
    fn sources(folder: &Path) -> Vec<(PathBuf, String)> {
        let entries = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
        entries
            .flat_map(|path| if path.is_dir() { sources(&path) } else { vec![(path.clone(), fs::read_to_string(path).unwrap())] })
            .collect()
    }

    #[test]
    fn no_file_uses_a_way_of_the_core_that_sends_the_number_to_another_host_or_runs_a_program() {
        let sources = sources(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")));
        assert!(sources.len() >= 15);
        // In two parts, because this file is one of them.
        let words = [["Manager", "Cmd"], ["set_api", "_url"], ["set_api", "_host_alternate"], ["debug", "_bundle"], ["term", "inate"]];
        for (path, text) in sources {
            for word in words {
                assert!(!text.contains(&word.concat()), "{word:?} in {path:?}");
            }
        }
    }

    /// The code of each file without its tests and comments (F10, SC-5).
    #[test]
    fn the_files_of_the_core_side_use_only_the_packet_helpers_of_sys() {
        for (text, uses) in [
            (include_str!("engine.rs"), vec![]),
            (include_str!("account.rs"), vec![]),
            (include_str!("bridge.rs"), vec!["sys::utun::{MAX_PENDING, Read, keep, read, set_pending, would_block, write},"]),
        ] {
            let product = text.split("#[cfg(test)]").next().unwrap().lines().map(str::trim);
            let lines: Vec<_> = product.filter(|line| !line.starts_with("//") && line.contains("sys::")).collect();
            assert_eq!(lines, uses);
        }
    }
}
