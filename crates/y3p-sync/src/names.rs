//! Names and addresses: `spec/sync.md`, sections 1 and 2.

use std::net::{Ipv4Addr, Ipv6Addr};

use y3p_core::{DeviceId, VaultId};

pub(crate) const GOOGLE: &str = "https://www.googleapis.com";
pub(crate) const GRAPH: &str = "https://graph.microsoft.com";

const ENDING: &str = ".y3p";

fn is_part(part: &str) -> bool {
    (1..=100).contains(&part.len())
        && !matches!(part, "." | "..")
        && part
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
}

/// Also the empty one.
pub(crate) fn is_folder(folder: &str) -> bool {
    folder.is_empty() || (folder.len() <= 500 && folder.split('/').all(is_part))
}

pub(crate) fn vault_name(vault: VaultId) -> String {
    format!("{:032x}", u128::from_be_bytes(vault.0))
}

pub(crate) fn device_name(device: DeviceId) -> String {
    format!("{:016x}", u64::from_be_bytes(device.0))
}

pub(crate) fn file_name(device: DeviceId) -> String {
    format!("{}{ENDING}", device_name(device))
}

/// Only exactly as we write it.
pub(crate) fn read_vault(name: &str) -> Option<VaultId> {
    let vault = VaultId(u128::from_str_radix(name, 16).ok()?.to_be_bytes());
    (vault_name(vault) == name).then_some(vault)
}

pub(crate) fn read_device(name: &str) -> Option<DeviceId> {
    let device = DeviceId(u64::from_str_radix(name, 16).ok()?.to_be_bytes());
    (device_name(device) == name).then_some(device)
}

/// The device, if this is exactly the name of its file in a folder.
pub(crate) fn device_in(name: &str) -> Option<DeviceId> {
    read_device(name.strip_suffix(ENDING)?)
}

/// Where everything of a vault is, with a `/` at the end.
pub(crate) fn vault_prefix(folder: &str, vault: VaultId) -> String {
    let between = if folder.is_empty() { "" } else { "/" };
    format!("{folder}{between}{}/", vault_name(vault))
}

pub(crate) fn object_name(prefix: &str, device: DeviceId) -> String {
    format!("{prefix}devices/{}", file_name(device))
}

/// The same as [`device_in`], with the whole name of an object.
pub(crate) fn device_of(prefix: &str, name: &str) -> Option<DeviceId> {
    device_in(name.strip_prefix(prefix)?.strip_prefix("devices/")?)
}

/// The parts of an address that we use: `http` or `https`, the host with its port, and the path, which
/// is empty or begins with `/`.
pub(crate) struct Address<'a> {
    pub scheme: &'a str,
    pub host: &'a str,
    pub path: &'a str,
}

/// Of an address from [`read_address`], or one that begins with such an address.
pub(crate) fn split(address: &str) -> Option<Address<'_>> {
    let (scheme, rest) = address.split_once("://")?;
    let (host, path) = rest
        .find('/')
        .and_then(|at| rest.split_at_checked(at))
        .unwrap_or((rest, ""));
    Some(Address { scheme, host, path })
}

/// The address of a service as it is used, without `/` at the end. `None` if it is not allowed. A host
/// with other letters than ASCII has to be typed in the form that begins with `xn--`.
pub fn read_address(text: &str) -> Option<String> {
    let text = text.trim();
    let Address { scheme, host, path } = split(text)?;
    let scheme = scheme.to_ascii_lowercase();
    let (host, port) = match host.rsplit_once(':') {
        Some((host, port)) if !port.ends_with(']') => (host, Some(port)),
        _ => (host, None),
    };
    let host = read_host(&host.to_ascii_lowercase())?;
    let usual: u16 = match &*scheme {
        "https" => 443,
        "http" if matches!(&*host, "localhost" | "127.0.0.1") => 80,
        _ => return None,
    };
    let port = match port {
        // No sign or the like
        Some(port) if port.bytes().all(|byte| byte.is_ascii_digit()) => port.parse::<u16>().ok()?,
        Some(_) => return None,
        None => usual,
    };
    let port = if port == usual {
        String::new()
    } else {
        format!(":{port}")
    };
    let path = path.strip_suffix('/').unwrap_or(path);
    let is_path = path
        .strip_prefix('/')
        .map_or(path.is_empty(), |path| path.split('/').all(is_part));
    is_path.then(|| format!("{scheme}://{host}{port}{path}"))
}

fn read_host(host: &str) -> Option<String> {
    if let Some(ip) = host.strip_prefix('[') {
        let ip: Ipv6Addr = ip.strip_suffix(']')?.parse().ok()?;
        return Some(format!("[{ip}]"));
    }
    let parts = || host.strip_suffix('.').unwrap_or(host).split('.');
    let is_name = host.len() <= 253
        && parts().all(|part| {
            (1..=63).contains(&part.len())
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
        });
    // Systems read a number in many ways as an IP address.
    let is_number = parts()
        .next_back()?
        .starts_with(|first: char| first.is_ascii_digit());
    let is_fine = is_name && (!is_number || host.parse::<Ipv4Addr>().is_ok());
    is_fine.then(|| host.to_owned())
}

/// Every byte but the few that never need it.
pub(crate) fn encode(text: &str) -> String {
    let encoded = text.bytes().map(|byte| {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            char::from(byte).to_string()
        } else {
            format!("%{byte:02X}")
        }
    });
    encoded.collect()
}

/// Sorted, as it is signed and sent.
pub(crate) fn query(values: &[(&str, &str)]) -> String {
    let mut pairs: Vec<_> = values
        .iter()
        .map(|(name, value)| (encode(name), encode(value)))
        .collect();
    pairs.sort();
    let pairs: Vec<_> = pairs
        .iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect();
    pairs.join("&")
}

/// `None` if it is not encoded as it should be, or no text.
pub(crate) fn decode(text: &str) -> Option<String> {
    let mut bytes = text.bytes();
    let mut decoded = Vec::with_capacity(text.len());
    while let Some(byte) = bytes.next() {
        decoded.push(match byte {
            b'+' => b' ',
            b'%' => {
                let digit = |byte: Option<u8>| char::from(byte?).to_digit(16);
                let (high, low) = (digit(bytes.next())?, digit(bytes.next())?);
                u8::try_from(high << 4 | low).ok()?
            }
            _ => byte,
        });
    }
    String::from_utf8(decoded).ok()
}
