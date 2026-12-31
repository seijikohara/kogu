//! The name servers of macOS.

use hickory_proto::rr::Name;
use serde::Deserialize;
use system_configuration::{
    core_foundation::propertylist::{create_data, kCFPropertyListXMLFormat_v1_0},
    dynamic_store::{SCDynamicStore, SCDynamicStoreBuilder},
};

/// The settings for all names.
const GLOBAL: &str = "State:/Network/Global/DNS";
/// The settings of each network service, as a regular expression. A VPN often has a server
/// for some domains.
const SERVICES: &str = "State:/Network/Service/[^/]+/DNS";
/// The usual port of a name server.
const PORT: u16 = 53;

/// The settings of one network service.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
struct Settings {
    #[serde(rename = "ServerAddresses", default)]
    addresses: Vec<String>,
    #[serde(rename = "ServerPort", default)]
    port: Option<u16>,
    /// The domains of the servers.
    #[serde(rename = "SupplementalMatchDomains", default)]
    domains: Vec<String>,
}

/// Returns the addresses and the ports of the servers for a name. The list is empty without
/// a network.
pub fn servers(name: &Name) -> Vec<(String, u16)> {
    let Some(store) = SCDynamicStoreBuilder::new("Kogu").build() else {
        return Vec::new();
    };
    let services = store.get_keys(SERVICES);
    let services: Vec<_> = services
        .iter()
        .flat_map(|keys| keys.iter())
        .filter_map(|key| settings(&store, &key.to_string()))
        .collect();
    let global = settings(&store, GLOBAL).unwrap_or_default();
    select(name, global, services)
}

/// Reads one entry. The dictionary of macOS has values of different types, so the function
/// converts it to a property list.
fn settings(store: &SCDynamicStore, key: &str) -> Option<Settings> {
    let value = store.get(key)?;
    let data = create_data(value.as_CFTypeRef(), kCFPropertyListXMLFormat_v1_0).ok()?;
    plist::from_bytes(data.bytes()).ok()
}

/// Selects the settings with the longest domain that contains the name.
fn select(name: &Name, global: Settings, services: Vec<Settings>) -> Vec<(String, u16)> {
    let mut selected = global;
    let mut longest = 0;
    for service in services {
        for domain in &service.domains {
            let Ok(mut domain) = Name::from_utf8(domain) else {
                continue;
            };
            domain.set_fqdn(true);
            let labels = usize::from(domain.num_labels());
            if labels > longest && domain.zone_of(name) && !service.addresses.is_empty() {
                longest = labels;
                selected = service.clone();
            }
        }
    }
    let port = selected.port.filter(|port| *port > 0).unwrap_or(PORT);
    let addresses = selected.addresses.into_iter();
    addresses.map(|address| (address, port)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The property list has the form of `scutil`, with addresses for documentation.
    const VPN: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>ServerAddresses</key><array><string>192.0.2.53</string><string>fe80::1%en0</string></array>
  <key>ServerPort</key><integer>5353</integer>
  <key>SupplementalMatchDomains</key><array><string>corp.example.com</string><string></string></array>
  <key>SearchOrder</key><integer>1</integer>
</dict></plist>"#;

    fn servers_for(name: &str) -> Vec<(String, u16)> {
        let global = Settings {
            addresses: vec!["198.51.100.1".to_owned()],
            ..Settings::default()
        };
        let vpn = plist::from_bytes(VPN.as_bytes()).unwrap();
        select(&Name::from_ascii(name).unwrap(), global, vec![vpn])
    }

    #[test]
    fn a_domain_of_a_vpn_has_its_own_servers() {
        let global = [("198.51.100.1".to_owned(), 53)];
        assert_eq!(servers_for("example.com."), global);
        assert_eq!(servers_for("notcorp.example.com."), global);
        let vpn = [
            ("192.0.2.53".to_owned(), 5353),
            ("fe80::1%en0".to_owned(), 5353),
        ];
        assert_eq!(servers_for("a.Corp.example.com."), vpn);
        assert_eq!(servers_for("corp.example.com."), vpn);
    }
}
