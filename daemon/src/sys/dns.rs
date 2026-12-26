//! Our DNS service in the dynamic store (DESIGN §5.6).
//!
//! `configd` makes this service primary, so the lookups of the Mac go to our servers in the tunnel. The keys belong to the
//! session of the `Store`: `configd` removes them when the session ends, also after a crash (MT-13).

use super::{
    DNS_SERVICE, Error, TunConfig, UtunName,
    cf::{Owned, Store, Value, plist_from_xml},
};
use std::collections::BTreeMap;

/// The three keys of our service: IPv4, IPv6, DNS. `monitor.rs` watches them (DESIGN §5.8).
pub fn keys() -> [String; 3] {
    ["IPv4", "IPv6", "DNS"].map(|part| format!("State:/Network/Service/{DNS_SERVICE}/{part}"))
}

/// The dictionaries of the three keys as XML text, in the order of `keys` (DESIGN §5.6). Each value is an address, a number
/// or our constant, so no text from outside can come into the XML. The last one is only for a config with a DNS server.
///
/// There is no `SubnetMasks`: with a mask, `configd` adds a gateway route to our own address. `Router` is the own address,
/// because a service without a router cannot become primary. The empty match domain means all names. `ConfirmedServiceID` is
/// a private name: with it, `configd` binds the queries to the device. [P5]
fn dns_xml(name: UtunName, config: &TunConfig) -> [String; 3] {
    let TunConfig { v4, v6, v6_prefix, dns, .. } = config;
    let servers: String = dns.iter().map(|server| format!("<string>{server}</string>")).collect();
    [
        format!(
            "<key>Addresses</key><array><string>{v4}</string></array>\
             <key>Router</key><string>{v4}</string>\
             <key>OverridePrimary</key><integer>1</integer>"
        ),
        format!(
            "<key>Addresses</key><array><string>{v6}</string></array>\
             <key>PrefixLength</key><array><integer>{v6_prefix}</integer></array>\
             <key>Router</key><string>{v6}</string>\
             <key>OverridePrimary</key><integer>1</integer>"
        ),
        format!(
            "<key>ServerAddresses</key><array>{servers}</array>\
             <key>SupplementalMatchDomains</key><array><string></string></array>\
             <key>ConfirmedServiceID</key><string>{DNS_SERVICE}</string>"
        ),
    ]
    .map(|part| format!(r#"<plist version="1.0"><dict><key>InterfaceName</key><string>{name}</string>{part}</dict></plist>"#))
}

/// Each key with its property list. `None`: the key must be absent. This is the DNS key in the mode `system`, so that the
/// resolver of the Mac does not change.
fn entries(name: UtunName, config: &TunConfig) -> Result<Vec<(String, Option<Owned>)>, Error> {
    let mut lists = dns_xml(name, config).map(Some);
    if config.dns.is_empty() {
        lists[2] = None;
    }
    let list = |xml: String| plist_from_xml(&xml).ok_or(Error::new("the XML of the DNS service", 0));
    keys().into_iter().zip(lists).map(|(key, xml)| Ok((key, xml.map(list).transpose()?))).collect()
}

/// Writes the keys, and removes a DNS key that must be absent. Needs root. After an error a part of the keys can be there, so
/// the caller ends the session.
pub fn publish(store: &Store, name: UtunName, config: &TunConfig) -> Result<(), Error> {
    entries(name, config)?.iter().try_for_each(|(key, list)| list.as_ref().map_or_else(|| store.remove(key), |list| store.set(key, list)))
}

/// Removes the three keys. An absent key is a success, and an error of one key does not skip the others. Needs root.
pub fn withdraw(store: &Store) -> Result<(), Error> {
    // The `map` of an array runs for all keys before `collect` takes the first error.
    keys().map(|key| store.remove(&key)).into_iter().collect()
}

/// True if the store has exactly the keys and the content that `publish` writes.
pub fn intact(store: &Store, name: UtunName, config: &TunConfig) -> Result<bool, Error> {
    let found = store.get_many(&keys().each_ref().map(String::as_str), &[])?;
    Ok(is_equal(&found, &entries(name, config)?))
}

/// `Value::Other` is equal to itself, but our own dictionaries have none. A test proves it.
fn is_equal(found: &BTreeMap<String, Value>, ours: &[(String, Option<Owned>)]) -> bool {
    ours.iter().all(|(key, list)| found.get(key) == list.as_ref().map(Value::from_cf).as_ref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{Ipv4Addr, Ipv6Addr};

    const ID: &str = "6F6D6272-616D-4163-8A6E-6F6D62726164";

    fn utun(name: &str) -> UtunName {
        UtunName::parse(name).unwrap()
    }

    fn config(dns: &[&str]) -> TunConfig {
        TunConfig {
            v4: Ipv4Addr::new(10, 75, 76, 77),
            v6: Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0xc, 0x4c4d),
            v6_prefix: 125,
            dns: dns.iter().map(|server| server.parse().unwrap()).collect(),
            mtu: 1280,
        }
    }

    fn list(values: &[&str]) -> Value {
        Value::List(values.iter().map(|value| Value::from(*value)).collect())
    }

    fn dict<const N: usize>(entries: [(&str, Value); N]) -> Value {
        Value::Dict(entries.map(|(key, value)| (key.to_owned(), value)).into())
    }

    /// What the store has after `publish`.
    fn published(config: &TunConfig) -> BTreeMap<String, Value> {
        entries(utun("utun9"), config).unwrap().into_iter().filter_map(|(key, list)| Some((key, Value::from_cf(&list?)))).collect()
    }

    /// The comparison is with full dictionaries, so it also finds a key too many, for example `SubnetMasks`.
    #[test]
    fn the_xml_gives_exactly_the_keys_and_types_of_the_design() {
        let v4 = dict([
            ("Addresses", list(&["10.75.76.77"])),
            ("InterfaceName", "utun9".into()),
            ("Router", "10.75.76.77".into()),
            ("OverridePrimary", Value::Number(1)),
        ]);
        let v6 = dict([
            ("Addresses", list(&["2001:db8::c:4c4d"])),
            ("PrefixLength", Value::List(vec![Value::Number(125)])),
            ("InterfaceName", "utun9".into()),
            ("Router", "2001:db8::c:4c4d".into()),
            ("OverridePrimary", Value::Number(1)),
        ]);
        let dns = dict([
            ("ServerAddresses", list(&["198.51.100.53"])),
            ("SupplementalMatchDomains", list(&[""])),
            ("ConfirmedServiceID", ID.into()),
            ("InterfaceName", "utun9".into()),
        ]);
        let expected =
            [("IPv4", v4), ("IPv6", v6), ("DNS", dns)].map(|(part, content)| (format!("State:/Network/Service/{ID}/{part}"), content));
        assert_eq!(published(&config(&["198.51.100.53"])), expected.into());
        assert!(dns_xml(utun("utun9"), &config(&["198.51.100.53"])).iter().all(|xml| !xml.contains("SubnetMasks")));
    }

    /// The mode `system` (DESIGN §5.6): the resolver of the Mac stays, and only the routes and the primary service are ours.
    #[test]
    fn without_a_dns_server_there_is_no_dns_key_and_an_old_one_is_not_intact() {
        let (with, without) = (published(&config(&["198.51.100.53"])), published(&config(&[])));
        let [v4, v6, dns] = keys();
        assert_eq!(without.keys().collect::<Vec<_>>(), [&v4, &v6]);
        assert!([v4, v6].iter().all(|key| without[key] == with[key]));
        let ours = entries(utun("utun9"), &config(&[])).unwrap();
        assert!(is_equal(&without, &ours));
        assert!(with.contains_key(&dns) && !is_equal(&with, &ours));
        assert!(!is_equal(&without, &entries(utun("utun9"), &config(&["198.51.100.53"])).unwrap()));
    }

    #[test]
    fn several_dns_servers_of_both_families_keep_their_order() {
        let servers = ["2001:db8::53", "198.51.100.53", "2001:db8:0:1::53"];
        let dns = &published(&config(&servers))[&keys()[2]];
        assert_eq!(dns.dict_strings("ServerAddresses"), Some(servers.to_vec()));
    }

    #[test]
    fn our_dictionaries_have_no_value_that_the_comparison_cannot_see() {
        // `to_cf` gives nothing if there is a `Value::Other`.
        assert!(published(&config(&["2001:db8::53", "198.51.100.53"])).values().all(|value| value.to_cf().is_some()));
    }

    /// `dns_xml` takes a `UtunName`, which holds only a number. This is the only way from a text to it.
    #[test]
    fn a_text_that_is_not_utun_and_a_number_cannot_become_an_interface_name() {
        for bad in ["en0", "utun", "utun9</string>", "utun9<key>", "utun9&amp;", "utun9 "] {
            assert_eq!(UtunName::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_missing_key_and_a_changed_key_are_not_intact() {
        let config = config(&["198.51.100.53"]);
        let (good, ours) = (published(&config), entries(utun("utun9"), &config).unwrap());
        assert!(is_equal(&good, &ours));
        for key in keys() {
            let mut missing = good.clone();
            missing.remove(&key);
            assert!(!is_equal(&missing, &ours), "{key}");
            for (name, value) in [("InterfaceName", "utun10".into()), ("SubnetMasks", list(&["255.255.255.255"]))] {
                let mut changed = good.clone();
                let Some(Value::Dict(content)) = changed.get_mut(&key) else { panic!("{key} is not a dictionary") };
                content.insert(name.to_owned(), value);
                assert!(!is_equal(&changed, &ours), "{key} {name}");
            }
        }
    }

    #[test]
    fn another_config_or_another_device_is_not_intact() {
        let good = published(&config(&["198.51.100.53"]));
        assert!(!is_equal(&good, &entries(utun("utun9"), &config(&["198.51.100.54"])).unwrap()));
        assert!(!is_equal(&good, &entries(utun("utun10"), &config(&["198.51.100.53"])).unwrap()));
    }

    /// It only reads. A Mac without a network has no global key, and this is a good answer too.
    #[test]
    fn the_session_reads_the_live_store_without_root() {
        let store = Store::open().unwrap();
        let global = store.get_many(&["State:/Network/Global/IPv4"], &[]).unwrap();
        assert!(global.values().all(|value| matches!(value, Value::Dict(_))));
        // No real service has the documentation addresses of this config, also if Ombra runs on this Mac.
        assert_eq!(intact(&store, utun("utun9"), &config(&["198.51.100.53"])), Ok(false));
    }
}
