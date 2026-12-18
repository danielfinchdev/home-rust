use std::collections::BTreeMap;
use std::net::Ipv4Addr;
use std::time::{Duration, Instant};

use mdns_sd::{ServiceDaemon, ServiceEvent};

use crate::{Found, normalize_url};

const SERVICE: &str = "_home-assistant._tcp.local.";

/// Browses the local network for the whole `timeout`. Blocking.
pub fn discover(timeout: Duration) -> Vec<Found> {
    let deadline = Instant::now() + timeout;
    let Ok(daemon) = ServiceDaemon::new() else {
        return Vec::new();
    };
    let mut services = BTreeMap::new();
    if let Ok(events) = daemon.browse(SERVICE) {
        while let Ok(event) = events.recv_deadline(deadline) {
            let ServiceEvent::ServiceResolved(service) = event else {
                continue;
            };
            let addresses: Vec<_> = service.get_addresses_v4().into_iter().collect();
            let property = |key: &str| service.get_property_val_str(key);
            if let Some(found) = describe(&service.fullname, service.port, &addresses, property) {
                services.insert(service.fullname.clone(), found);
            }
        }
    }
    let _ = daemon.shutdown();
    dedupe(services.into_values())
}

fn describe<'a>(
    fullname: &str,
    port: u16,
    addresses: &[Ipv4Addr],
    property: impl Fn(&str) -> Option<&'a str>,
) -> Option<Found> {
    let text = |key: &str| {
        property(key)
            .map(str::trim)
            .filter(|value| !value.is_empty())
    };
    // TXT records are unauthenticated input, so only well-formed URLs pass.
    let url = |key: &str| {
        let value = text(key).filter(|value| value.contains("://"))?;
        normalize_url(value).ok().map(String::from)
    };
    let internal_url = url("internal_url");
    let address = || {
        // Containers may also announce their bridge address (172.16.0.0/12).
        let ip = addresses.iter().min_by_key(|ip| {
            let bridge = ip.octets()[0] == 172;
            (ip.is_loopback(), ip.is_link_local(), bridge, **ip)
        })?;
        Some(format!("http://{ip}:{port}/"))
    };
    let instance = fullname.split("._home-assistant.").next();
    Some(Found {
        name: text("location_name")
            .or(instance)
            .unwrap_or(fullname)
            .to_owned(),
        url: internal_url
            .clone()
            .or_else(|| url("base_url"))
            .or_else(address)?,
        internal_url,
        external_url: url("external_url"),
        version: text("version").map(str::to_owned),
    })
}

fn dedupe(services: impl Iterator<Item = Found>) -> Vec<Found> {
    let mut found: Vec<Found> = Vec::new();
    for service in services {
        if !found.iter().any(|other| other.url == service.url) {
            found.push(service);
        }
    }
    found.sort_by_key(|service| service.name.to_lowercase());
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(addresses: &[[u8; 4]], txt: &[(&str, &'static str)]) -> Option<Found> {
        let addresses: Vec<_> = addresses.iter().map(|ip| Ipv4Addr::from(*ip)).collect();
        let property = |key: &str| {
            txt.iter()
                .find(|(name, _)| *name == key)
                .map(|(_, value)| *value)
        };
        describe(
            "Casa._home-assistant._tcp.local.",
            8123,
            &addresses,
            property,
        )
    }

    #[test]
    fn prefers_advertised_urls() {
        let service = found(
            &[[10, 0, 0, 2]],
            &[
                ("location_name", "Home"),
                ("internal_url", "http://homeassistant.local:8123"),
                ("external_url", "https://ha.example.com"),
                ("base_url", "https://ha.example.com"),
                ("version", "2026.12.1"),
            ],
        )
        .unwrap();
        assert_eq!(service.name, "Home");
        assert_eq!(service.url, "http://homeassistant.local:8123/");
        assert_eq!(
            service.external_url.as_deref(),
            Some("https://ha.example.com/")
        );
        assert_eq!(service.version.as_deref(), Some("2026.12.1"));
    }

    #[test]
    fn falls_back_to_address() {
        let txt = [("internal_url", ""), ("base_url", "javascript:alert(1)")];
        let service = found(&[[172, 17, 0, 1], [192, 168, 1, 4]], &txt).unwrap();
        assert_eq!(service.name, "Casa");
        assert_eq!(service.url, "http://192.168.1.4:8123/");
        assert_eq!(service.internal_url, None);
        assert_eq!(found(&[], &txt), None);
    }

    #[test]
    fn removes_duplicates() {
        let one = found(&[[10, 0, 0, 2]], &[]).unwrap();
        assert_eq!(dedupe([one.clone(), one].into_iter()).len(), 1);
    }
}
