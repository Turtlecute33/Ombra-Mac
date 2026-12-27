//! The best network service of the Mac, and the network generation (DESIGN §5.8).
//!
//! `read` and `watch` only read the dynamic store. The decisions use only a `Snapshot`, and `choose` also asks for the index of
//! an interface name.

use super::{
    DNS_SERVICE, Error,
    cf::{self, Queue, Store, Value},
    dns,
};
use std::{collections::BTreeMap, ffi::CString, fmt, time::Duration};

const SETUP: &str = "Setup:/Network/Global/IPv4";
const GLOBAL: &str = "State:/Network/Global/IPv4";
/// The list of all interfaces. It changes when a `utun` comes or goes.
const INTERFACES: &str = "State:/Network/Interface";
/// The pattern of `State:/Network/Service/<ID>/IPv4`.
const SERVICES: &str = "^State:/Network/Service/[^/]+/IPv4$";

/// The values of `SETUP`, `GLOBAL` and `SERVICES` at one moment. They hold addresses, so there is no `Debug`: never log it.
pub struct Snapshot(BTreeMap<String, Value>);

/// The best physical network. `Control` makes the `NetworkInterface` of the core from the name, the index and the generation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Phys {
    pub name: String,
    pub index: u32,
    pub key: Key,
}

/// Service ID, address, router and signature of a network. `Debug` does not show it (DESIGN §5.8).
#[derive(Clone, PartialEq, Eq)]
pub struct Key([String; 4]);

impl Key {
    /// `last` is the same service, address and router, and it had no signature yet.
    fn only_adds_signature(&self, last: &Self) -> bool {
        last.0[3].is_empty() && self.0[..3] == last.0[..3]
    }
}

#[cfg(test)]
impl Key {
    /// The network number `n` of a test. The same number gives an equal key.
    pub fn fake(n: u8) -> Self {
        Self(["service", "address", "router", "signature"].map(|part| format!("{part} {n}")))
    }

    /// The same network before macOS stored its signature.
    pub fn without_signature(mut self) -> Self {
        self.0[3].clear();
        self
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Key(…)")
    }
}

/// The network generation, `network_handle` of the core. It goes up when the key differs from the last key. A signature that comes
/// after the address is no other network: macOS adds it later, and the tunnel must not move two times for one change.
#[derive(Default)]
pub struct Generation {
    number: u64,
    last: Option<Key>,
}

impl Generation {
    /// `None` changes nothing, so a network that comes back has the same number.
    pub fn update(&mut self, phys: Option<&Phys>) -> u64 {
        if let Some(phys) = phys
            && self.last.as_ref() != Some(&phys.key)
        {
            if !self.last.as_ref().is_some_and(|last| phys.key.only_adds_signature(last)) {
                self.number += 1;
            }
            self.last = Some(phys.key.clone());
        }
        // A network that went away before its signature came: the next one with the same address can be another network.
        if phys.is_none() && self.last.as_ref().is_some_and(|last| last.0[3].is_empty()) {
            self.last = None;
        }
        self.number
    }
}

fn is_tunnel(interface: &str) -> bool {
    ["utun", "ipsec", "ppp"].iter().any(|kind| interface.starts_with(kind))
}

/// The first service of `ServiceOrder` that has an address, a router and an interface that is no tunnel.
///
/// An interface without an index is gone, and 0 would unbind the sockets of the core, so it is no choice. A network with
/// only IPv6 has no IPv4 service data and gives `None`: the relay sockets are IPv4 (CB-17).
pub fn choose(snapshot: &Snapshot) -> Option<Phys> {
    choose_with(snapshot, index)
}

/// Pure. `index` gives the index of an interface name, or 0.
fn choose_with(Snapshot(values): &Snapshot, index: impl Fn(&str) -> u32) -> Option<Phys> {
    values.get(SETUP)?.dict_strings("ServiceOrder")?.into_iter().find_map(|id| {
        let service = values.get(&format!("State:/Network/Service/{id}/IPv4"))?;
        let name = service.dict_str("InterfaceName").filter(|name| !is_tunnel(name))?;
        let index = Some(index(name)).filter(|index| *index != 0)?;
        let address = *service.dict_strings("Addresses")?.first()?;
        let key = [id, address, service.dict_str("Router")?, service.dict_str("NetworkSignature").unwrap_or_default()];
        Some(Phys { name: name.to_owned(), index, key: Key(key.map(str::to_owned)) })
    })
}

/// 0: there is no such interface.
fn index(name: &str) -> u32 {
    // SAFETY: the pointer is to a C string that lives during the call.
    CString::new(name).map_or(0, |name| unsafe { libc::if_nametoindex(name.as_ptr()) })
}

/// True if the primary interface is a tunnel and the primary service is not ours (DESIGN §6.13). Pure. The name of the device
/// does not count: after a disconnect another VPN can get our number. Directly after a disconnect the last snapshot can still
/// name our service, and this is no other VPN.
pub fn other_vpn(Snapshot(values): &Snapshot) -> bool {
    let Some(global) = values.get(GLOBAL) else { return false };
    global.dict_str("PrimaryInterface").is_some_and(is_tunnel) && global.dict_str("PrimaryService") != Some(DNS_SERVICE)
}

/// True if our DNS service is the primary service of the Mac (DESIGN §5.6). The keys alone do not prove it. Pure.
pub fn is_ours(Snapshot(values): &Snapshot) -> bool {
    values.get(GLOBAL).and_then(|global| global.dict_str("PrimaryService")) == Some(DNS_SERVICE)
}

/// Reads the store one time. It needs no root.
pub fn read(store: &Store) -> Result<Snapshot, Error> {
    store.get_many(&[SETUP, GLOBAL], &[SERVICES]).map(Snapshot)
}

/// The keys and the pattern whose changes `watch` reports.
fn watched() -> ([String; 6], &'static str) {
    let [v4, v6, dns] = dns::keys();
    ([SETUP.to_owned(), GLOBAL.to_owned(), INTERFACES.to_owned(), v4, v6, dns], SERVICES)
}

/// The time between the first key of a change and the call for it. The tunnel moves to the new network only after it, so it must be
/// short. The keys of one change come some milliseconds apart: up to 65 ms in the system log of 2026-12-25 (one wake).
const DEBOUNCE: Duration = Duration::from_millis(100);

/// Calls `changed` on `queue` 100 ms after a change of the network, of the list of interfaces or of one of our DNS keys. It
/// also does this if the snapshot is the same. It runs until the process ends. It gives no first snapshot: the caller uses
/// `read` for this, after `watch`, so that no change is lost between the two.
///
/// In `changed`, only make the plain values of `control::look` and send them to the main thread. `Control` then calls
/// `Machine::check_dns` and `Machine::check_others` each time. If `choose` gives another network than before, also no network,
/// it calls `Machine::set_interface` and then `Machine::check`, but not for a signature that comes after the address. If the store
/// does not answer, there is no call: nobody knows the network, so the last state stays. The debounce is in `cf::watch`, so the
/// caller needs none.
pub fn watch(queue: Queue, changed: impl Fn(Snapshot) + Send + 'static) -> Result<(), Error> {
    let (keys, pattern) = watched();
    cf::watch(&keys.each_ref().map(String::as_str), &[pattern], queue, DEBOUNCE, move |store| {
        if let Ok(snapshot) = read(store) {
            changed(snapshot);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The keys of a Mac with Wi-Fi, Ethernet and another VPN that is primary. The key names are those of a real Mac, all
    /// values are made up.
    const STORED: &str = r#"<plist version="1.0"><dict>
  <key>Setup:/Network/Global/IPv4</key><dict>
    <key>ServiceOrder</key><array><string>VPN</string><string>ETHERNET</string><string>WIFI</string></array>
  </dict>
  <key>State:/Network/Global/IPv4</key><dict>
    <key>PrimaryInterface</key><string>utun4</string>
    <key>PrimaryService</key><string>VPN</string>
    <key>Router</key><string>10.75.76.77</string>
  </dict>
  <key>State:/Network/Service/VPN/IPv4</key><dict>
    <key>Addresses</key><array><string>10.75.76.77</string></array>
    <key>InterfaceName</key><string>utun4</string>
    <key>Router</key><string>10.75.76.77</string>
    <key>ServerAddress</key><string>127.0.0.1</string>
  </dict>
  <key>State:/Network/Service/ETHERNET/IPv4</key><dict>
    <key>Addresses</key><array><string>198.51.100.20</string></array>
    <key>InterfaceName</key><string>en7</string>
    <key>NetworkSignature</key><string>ethernet-signature</string>
    <key>Router</key><string>198.51.100.1</string>
    <key>SubnetMasks</key><array><string>255.255.255.0</string></array>
  </dict>
  <key>State:/Network/Service/WIFI/IPv4</key><dict>
    <key>Addresses</key><array><string>192.0.2.20</string><string>192.0.2.21</string></array>
    <key>AdditionalRoutes</key><array><dict><key>DestinationAddress</key><string>192.0.2.20</string></dict></array>
    <key>ConfirmedInterfaceName</key><string>en0</string>
    <key>InterfaceName</key><string>en0</string>
    <key>NetworkSignature</key><string>wifi-signature</string>
    <key>NetworkSignatureHash</key><data>AAE=</data>
    <key>Router</key><string>192.0.2.1</string>
  </dict>
</dict></plist>"#;

    /// The Mac has the interfaces en0, en7 and utun4.
    fn index_of(name: &str) -> u32 {
        match name {
            "en0" => 14,
            "en7" => 21,
            "utun4" => 30,
            _ => 0,
        }
    }

    /// The ID of our service, as `dns.rs` publishes it.
    const OURS: &str = "6F6D6272-616D-4163-8A6E-6F6D62726164";

    /// The stored keys as `read` makes them.
    fn stored() -> Snapshot {
        let Value::Dict(values) = Value::from_cf(&cf::plist_from_xml(STORED).unwrap()) else { panic!("no dictionary") };
        Snapshot(values)
    }

    /// Sets a value in the dictionary of a store key. `None` removes it.
    fn set(snapshot: &mut Snapshot, key: &str, name: &str, value: Option<Value>) {
        let Some(Value::Dict(values)) = snapshot.0.get_mut(key) else { panic!("no dictionary") };
        values.remove(name);
        values.extend(value.map(|value| (name.to_owned(), value)));
    }

    fn set_service(snapshot: &mut Snapshot, id: &str, name: &str, value: Option<Value>) {
        set(snapshot, &format!("State:/Network/Service/{id}/IPv4"), name, value);
    }

    fn set_order(snapshot: &mut Snapshot, order: &[&str]) {
        set(snapshot, SETUP, "ServiceOrder", Some(list(order)));
    }

    fn list(texts: &[&str]) -> Value {
        Value::List(texts.iter().map(|text| Value::from(*text)).collect())
    }

    /// Only this service stays.
    fn retain(snapshot: &mut Snapshot, id: &str) {
        snapshot.0.retain(|key, _| !key.contains("/Service/") || key.contains(id));
    }

    fn chosen(snapshot: &Snapshot) -> Option<Phys> {
        choose_with(snapshot, index_of)
    }

    fn name(snapshot: &Snapshot) -> Option<String> {
        chosen(snapshot).map(|phys| phys.name)
    }

    #[test]
    fn wifi_alone_is_the_best_network() {
        let mut snapshot = stored();
        retain(&mut snapshot, "WIFI");
        let key = Key(["WIFI", "192.0.2.20", "192.0.2.1", "wifi-signature"].map(str::to_owned));
        assert_eq!(chosen(&snapshot), Some(Phys { name: "en0".to_owned(), index: 14, key }));
    }

    #[test]
    fn the_service_order_decides_between_wifi_and_ethernet() {
        let mut snapshot = stored();
        assert_eq!(name(&snapshot).as_deref(), Some("en7"));
        set_order(&mut snapshot, &["WIFI", "ETHERNET", "VPN"]);
        assert_eq!(name(&snapshot).as_deref(), Some("en0"));
    }

    #[test]
    fn a_tunnel_is_never_the_choice_also_if_it_is_primary_and_first() {
        for tunnel in ["utun4", "ipsec0", "ppp0"] {
            let mut snapshot = stored();
            set(&mut snapshot, GLOBAL, "PrimaryInterface", Some(tunnel.into()));
            set_service(&mut snapshot, "VPN", "InterfaceName", Some(tunnel.into()));
            // Each interface has an index here, so only the name can refuse the tunnel.
            assert_eq!(choose_with(&snapshot, |_| 14).unwrap().name, "en7", "{tunnel}");
            retain(&mut snapshot, "VPN");
            assert_eq!(choose_with(&snapshot, |_| 14), None, "{tunnel}");
        }
    }

    #[test]
    fn a_service_without_a_router_an_address_or_an_interface_is_skipped() {
        for (what, value) in [
            ("Router", None),
            ("Router", Some(Value::Other)),
            ("Addresses", None),
            ("Addresses", Some(list(&[]))),
            ("Addresses", Some("198.51.100.20".into())),
            ("InterfaceName", None),
            ("InterfaceName", Some(Value::Number(21))),
            // The adapter was pulled out, and the store does not know it yet.
            ("InterfaceName", Some("en9".into())),
        ] {
            let mut snapshot = stored();
            set_service(&mut snapshot, "ETHERNET", what, value);
            assert_eq!(name(&snapshot).as_deref(), Some("en0"), "{what}");
        }
    }

    #[test]
    fn a_service_that_is_not_in_the_order_is_not_used() {
        let mut snapshot = stored();
        set_order(&mut snapshot, &["WIFI"]);
        assert_eq!(name(&snapshot).as_deref(), Some("en0"));
        set_order(&mut snapshot, &[]);
        assert_eq!(chosen(&snapshot), None);
    }

    #[test]
    fn a_network_with_only_ipv6_gives_no_interface() {
        let mut snapshot = stored();
        retain(&mut snapshot, "WIFI");
        let data = snapshot.0.remove("State:/Network/Service/WIFI/IPv4").unwrap();
        snapshot.0.insert("State:/Network/Service/WIFI/IPv6".to_owned(), data);
        assert_eq!(chosen(&snapshot), None);
    }

    #[test]
    fn a_store_without_our_keys_or_with_values_of_a_wrong_type_gives_no_choice_and_no_vpn() {
        let empty = Snapshot(BTreeMap::new());
        assert!(chosen(&empty).is_none() && !other_vpn(&empty) && !is_ours(&empty));
        for wrong in [Value::Other, Value::Number(1), list(&["WIFI"])] {
            for key in [SETUP, GLOBAL, "State:/Network/Service/WIFI/IPv4"] {
                let mut snapshot = stored();
                set_order(&mut snapshot, &["WIFI"]);
                snapshot.0.insert(key.to_owned(), wrong.clone());
                // A wrong value changes only the answer that needs this key.
                let expected = if key == GLOBAL { (true, false) } else { (false, true) };
                assert_eq!((chosen(&snapshot).is_some(), other_vpn(&snapshot)), expected, "{key}");
            }
        }
        let mut snapshot = stored();
        set(&mut snapshot, SETUP, "ServiceOrder", Some(Value::Other));
        set(&mut snapshot, GLOBAL, "PrimaryInterface", Some(list(&["utun4"])));
        assert!(chosen(&snapshot).is_none() && !other_vpn(&snapshot));
    }

    #[test]
    fn the_generation_goes_up_only_for_another_network() {
        let mut generation = Generation::default();
        assert_eq!(generation.update(None), 0);
        let mut snapshot = stored();
        assert_eq!(generation.update(chosen(&snapshot).as_ref()), 1);
        // The same key, also with a new index.
        assert_eq!(generation.update(choose_with(&snapshot, |_| 22).as_ref()), 1);
        // Loss and return.
        assert_eq!(generation.update(None), 1);
        assert_eq!(generation.update(chosen(&snapshot).as_ref()), 1);
        // A new address, a new router, a new signature on the same interface.
        let changes = [("Addresses", Some(list(&["198.51.100.21"]))), ("Router", Some("198.51.100.2".into())), ("NetworkSignature", None)];
        for ((what, value), number) in changes.into_iter().zip(2..) {
            set_service(&mut snapshot, "ETHERNET", what, value);
            assert_eq!(generation.update(chosen(&snapshot).as_ref()), number, "{what}");
        }
        // The signature comes after the address: the same network. Then another signature.
        for (signature, number) in [("late-signature", 4), ("other-signature", 5)] {
            set_service(&mut snapshot, "ETHERNET", "NetworkSignature", Some(signature.into()));
            assert_eq!(generation.update(chosen(&snapshot).as_ref()), number, "{signature}");
        }
        // It went away before its signature came: the next one can be another network with the same address.
        set_service(&mut snapshot, "ETHERNET", "NetworkSignature", None);
        assert_eq!(generation.update(chosen(&snapshot).as_ref()), 6);
        assert_eq!(generation.update(None), 6);
        set_service(&mut snapshot, "ETHERNET", "NetworkSignature", Some("another-network".into()));
        assert_eq!(generation.update(chosen(&snapshot).as_ref()), 7);
        // Another service, and a loss before the way back.
        set_order(&mut snapshot, &["WIFI", "ETHERNET", "VPN"]);
        assert_eq!(generation.update(chosen(&snapshot).as_ref()), 8);
        assert_eq!(generation.update(None), 8);
        set_order(&mut snapshot, &["ETHERNET", "WIFI", "VPN"]);
        assert_eq!(generation.update(chosen(&snapshot).as_ref()), 9);
    }

    #[test]
    fn only_a_primary_tunnel_of_another_service_is_another_vpn() {
        for (interface, service, expected) in [
            (Some("utun4"), Some("VPN"), true),
            (Some("ipsec0"), Some("VPN"), true),
            (Some("ppp0"), Some("VPN"), true),
            // Our service, with each number.
            (Some("utun4"), Some(OURS), false),
            (Some("utun9"), Some(OURS), false),
            // A tunnel without a service is not ours.
            (Some("utun4"), None, true),
            (Some("en0"), Some("WIFI"), false),
            // No primary interface, and no primary at all.
            (None, Some("VPN"), false),
            (None, None, false),
        ] {
            let mut snapshot = stored();
            set(&mut snapshot, GLOBAL, "PrimaryInterface", interface.map(Value::from));
            set(&mut snapshot, GLOBAL, "PrimaryService", service.map(Value::from));
            assert_eq!(other_vpn(&snapshot), expected, "{interface:?} {service:?}");
            assert_eq!(is_ours(&snapshot), service == Some(OURS));
        }
    }

    /// The last snapshot is up to 100 ms old, so it can name the service that the daemon withdrew.
    #[test]
    fn after_a_disconnect_our_old_entry_is_no_other_vpn_but_a_vpn_with_our_number_is() {
        let ours = format!("State:/Network/Service/{OURS}/IPv4");
        let mut snapshot = stored();
        let service = snapshot.0.remove("State:/Network/Service/VPN/IPv4").unwrap();
        snapshot.0.insert(ours.clone(), service.clone());
        set(&mut snapshot, GLOBAL, "PrimaryService", Some(OURS.into()));
        assert!(!other_vpn(&snapshot));
        // The keys of our service are gone, and the global key is still the old one.
        snapshot.0.remove(&ours);
        assert!(!other_vpn(&snapshot));
        // Another VPN gets the same number.
        snapshot.0.insert("State:/Network/Service/VPN/IPv4".to_owned(), service);
        set(&mut snapshot, GLOBAL, "PrimaryService", Some("VPN".into()));
        assert!(other_vpn(&snapshot));
        // No VPN and no network.
        snapshot.0.remove(GLOBAL);
        assert!(!other_vpn(&snapshot));
    }

    #[test]
    fn the_debug_text_of_a_network_has_no_address() {
        assert_eq!(format!("{:?}", chosen(&stored()).unwrap()), r#"Phys { name: "en7", index: 21, key: Key(…) }"#);
    }

    #[test]
    fn two_networks_of_a_test_are_equal_only_with_the_same_number() {
        assert!(Key::fake(1) == Key::fake(1) && Key::fake(1) != Key::fake(2));
    }

    // No message of the live tests may show a value of the store.
    #[test]
    fn the_live_choice_of_this_mac_is_never_a_tunnel() {
        let snapshot = read(&Store::open().unwrap()).unwrap();
        let text = |key: &str, name| snapshot.0.get(key).and_then(|value| value.dict_str(name));
        // Each Mac with one network service has an order. An empty list means that a key has another name.
        assert!(!snapshot.0["Setup:/Network/Global/IPv4"].dict_strings("ServiceOrder").unwrap().is_empty());
        let choice = choose(&snapshot);
        assert!(choice.is_none_or(|phys| phys.index != 0 && !["utun", "ipsec", "ppp"].iter().any(|kind| phys.name.starts_with(kind))));
        // The primary service is under the same names. This is one moment: the snapshot comes from one call. `other_vpn` needs
        // both names, so one without the other means that a name is wrong.
        let primary = ["PrimaryService", "PrimaryInterface"].map(|name| text("State:/Network/Global/IPv4", name));
        assert_eq!(primary[0].is_some(), primary[1].is_some());
        if let Some(id) = primary[0] {
            let interface = text(&format!("State:/Network/Service/{id}/IPv4"), "InterfaceName");
            assert!(interface.is_some_and(|name| index(name) != 0));
        }
    }

    #[test]
    fn only_an_interface_of_this_mac_has_an_index() {
        assert!(index("lo0") != 0 && index("ombra0") == 0 && index("lo0\0") == 0);
    }

    #[test]
    fn a_change_of_six_keys_and_of_each_service_is_watched() {
        let [v4, v6, dns] = ["IPv4", "IPv6", "DNS"].map(|part| format!("State:/Network/Service/{OURS}/{part}"));
        let network = ["Setup:/Network/Global/IPv4", "State:/Network/Global/IPv4", "State:/Network/Interface"].map(str::to_owned);
        assert_eq!(watched(), ([&network[..], &[v4, v6, dns]].concat().try_into().unwrap(), "^State:/Network/Service/[^/]+/IPv4$"));
    }

    #[test]
    fn a_watch_of_the_live_store_starts_without_root() {
        assert_eq!(watch(Queue::new(c"app.ombra.mac.test").unwrap(), |_| ()), Ok(()));
    }
}
