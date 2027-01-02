//! Passkeys for Android Credential Manager (`spec/passkeys.md`), calling `y3p_client::browser_request`
//! and `y3p_client::app_request` so no untrusted origin or unverified app can sign.

use base64ct::{Base64UrlUnpadded, Encoding};
use serde_json::{Value as Json, json};
use y3p_client::{System, app_request, browser_origin, browser_request, covers_rp_id};
use y3p_core::{
    AppCeremony, Assertion, Attestation, Ceremony, Edit, EntrySummary, Lock, NewSitePasskey,
    PrfInputs, PrfResults, SitePasskeyInfo, VaultId,
};
use zeroize::Zeroizing;

use crate::Problem;
use crate::state::{self, entry_id, vault_id, write_id};

const ES256: u16 = 1;
const COSE_ES256: i64 = -7;

#[derive(uniffi::Record)]
pub struct PasskeyOption {
    pub vault: String,
    pub entry: String,
    pub rp_id: String,
    pub user_name: String,
    pub display_name: String,
    pub vault_name: Option<String>,
    pub is_locked: bool,
    pub created_ms: i64,
}

#[derive(uniffi::Record)]
pub struct PasskeyCreatePreview {
    pub rp_id: String,
    pub user_name: String,
    pub display_name: String,
    pub existing_name: Option<String>,
    pub already_excluded: bool,
}

#[derive(uniffi::Enum)]
pub enum PasskeyCaller {
    Browser {
        origin: String,
        client_data_hash: Option<Vec<u8>>,
    },
    App {
        package: String,
        certificate: Vec<u8>,
        certificates: Vec<Vec<u8>>,
        asset_links: Vec<u8>,
    },
}

fn decode_b64url(text: &str) -> Result<Vec<u8>, Problem> {
    let clean = text.trim_end_matches('=');
    Base64UrlUnpadded::decode_vec(clean).map_err(|_| Problem::InvalidValue)
}

fn encode_b64url(bytes: &[u8]) -> String {
    Base64UrlUnpadded::encode_string(bytes)
}

fn parse_json(text: &str) -> Result<Json, Problem> {
    serde_json::from_str(text).map_err(|_| Problem::InvalidValue)
}

fn is_valid_domain_rp_id(rp_id: &str) -> bool {
    rp_id.contains('.') && covers_rp_id(rp_id, &format!("https://{rp_id}"))
}

fn resolve_rp_id(json: &Json, origin: Option<&str>, is_create: bool) -> Result<String, Problem> {
    let raw = if is_create {
        json.get("rp")
            .and_then(|rp| rp.get("id"))
            .and_then(Json::as_str)
            .or_else(|| json.get("rpId").and_then(Json::as_str))
    } else {
        json.get("rpId").and_then(Json::as_str)
    };
    if let Some(given_origin) = origin {
        let clean = browser_origin(given_origin).ok_or(Problem::InvalidValue)?;
        let fallback_host = clean
            .strip_prefix("https://")
            .or_else(|| clean.strip_prefix("http://"))
            .and_then(|rest| rest.split(':').next());
        let rp_id = raw.or(fallback_host).ok_or(Problem::InvalidValue)?;
        if !covers_rp_id(rp_id, clean) {
            return Err(Problem::InvalidValue);
        }
        return Ok(rp_id.to_owned());
    }
    let rp_id = raw.ok_or(Problem::InvalidValue)?;
    if !is_valid_domain_rp_id(rp_id) {
        return Err(Problem::InvalidValue);
    }
    Ok(rp_id.to_owned())
}

fn credential_ids(json: &Json, field: &str) -> Result<Vec<Vec<u8>>, Problem> {
    let Some(list) = json.get(field) else {
        return Ok(Vec::new());
    };
    let Some(items) = list.as_array() else {
        return Err(Problem::InvalidValue);
    };
    let mut ids = Vec::with_capacity(items.len());
    for item in items {
        let Some(id) = item.get("id").and_then(Json::as_str) else {
            return Err(Problem::InvalidValue);
        };
        ids.push(decode_b64url(id)?);
    }
    Ok(ids)
}

fn allows_es256(json: &Json) -> bool {
    let Some(params) = json.get("pubKeyCredParams").and_then(Json::as_array) else {
        return true;
    };
    if params.is_empty() {
        return true;
    }
    params.iter().any(|item| {
        item.get("type").and_then(Json::as_str) == Some("public-key")
            && item.get("alg").and_then(Json::as_i64) == Some(COSE_ES256)
    })
}

struct OwnedPrf {
    first: Vec<u8>,
    second: Option<Vec<u8>>,
}

impl OwnedPrf {
    fn as_inputs(&self) -> PrfInputs<'_> {
        PrfInputs {
            first: &self.first,
            second: self.second.as_deref(),
        }
    }
}

fn parse_prf_object(value: &Json) -> Result<OwnedPrf, Problem> {
    let first = value
        .get("first")
        .and_then(Json::as_str)
        .ok_or(Problem::InvalidValue)?;
    let second = value
        .get("second")
        .and_then(Json::as_str)
        .map(decode_b64url)
        .transpose()?;
    Ok(OwnedPrf {
        first: decode_b64url(first)?,
        second,
    })
}

fn parse_prf(json: &Json, cred_id: Option<&[u8]>) -> Result<Option<OwnedPrf>, Problem> {
    let Some(prf) = json.get("extensions").and_then(|ext| ext.get("prf")) else {
        return Ok(None);
    };
    if let Some(id) = cred_id {
        let encoded = encode_b64url(id);
        if let Some(by_cred) = prf
            .get("evalByCredential")
            .and_then(Json::as_object)
            .and_then(|map| map.get(&encoded))
        {
            return parse_prf_object(by_cred).map(Some);
        }
    }
    prf.get("eval").map(parse_prf_object).transpose()
}

fn prf_json(results: Option<&PrfResults>) -> Option<Json> {
    let results = results?;
    let mut map = serde_json::Map::new();
    map.insert(
        "first".to_owned(),
        Json::String(encode_b64url(results.first.as_slice())),
    );
    if let Some(second) = &results.second {
        map.insert(
            "second".to_owned(),
            Json::String(encode_b64url(second.as_slice())),
        );
    }
    Some(Json::Object(map))
}

fn is_matching_passkey<'a>(entry: &'a EntrySummary, rp_id: &str) -> Option<&'a SitePasskeyInfo> {
    if entry.in_trash.is_some() {
        return None;
    }
    let info = entry.site_passkey.as_ref()?;
    (info.algorithm == ES256 && info.rp_id == rp_id).then_some(info)
}

fn parse_hash(bytes: &[u8]) -> Result<[u8; 32], Problem> {
    <[u8; 32]>::try_from(bytes).map_err(|_| Problem::InvalidValue)
}

enum PreparedCaller {
    Browser {
        origin: String,
        hash: Option<[u8; 32]>,
    },
    App {
        package: String,
        certificate: [u8; 32],
        certificates: Vec<[u8; 32]>,
        asset_links: Vec<u8>,
    },
}

impl PreparedCaller {
    fn from(caller: PasskeyCaller) -> Result<Self, Problem> {
        match caller {
            PasskeyCaller::Browser {
                origin,
                client_data_hash,
            } => {
                let hash = client_data_hash.as_deref().map(parse_hash).transpose()?;
                Ok(Self::Browser { origin, hash })
            }
            PasskeyCaller::App {
                package,
                certificate,
                certificates,
                asset_links,
            } => {
                let certificate = parse_hash(&certificate)?;
                let mut history = Vec::with_capacity(certificates.len());
                for item in certificates {
                    history.push(parse_hash(&item)?);
                }
                Ok(Self::App {
                    package,
                    certificate,
                    certificates: history,
                    asset_links,
                })
            }
        }
    }

    fn origin(&self) -> Option<&str> {
        match self {
            Self::Browser { origin, .. } => Some(origin.as_str()),
            Self::App { .. } => None,
        }
    }

    fn request<'a>(
        &'a self,
        rp_id: &'a str,
        challenge: &'a [u8],
        open_vault_verifies: bool,
        backed_up: bool,
        prf: Option<PrfInputs<'a>>,
    ) -> Result<y3p_core::SiteRequest<'a>, Problem> {
        match self {
            Self::Browser { origin, hash } => {
                let page = Ceremony {
                    rp_id,
                    challenge,
                    origin,
                    top_origin: None,
                    open_vault_verifies,
                    backed_up,
                    prf,
                };
                browser_request(page, hash.as_ref()).ok_or(Problem::InvalidValue)
            }
            Self::App {
                package,
                certificate,
                certificates,
                asset_links,
            } => {
                let app = AppCeremony {
                    rp_id,
                    challenge,
                    certificate,
                    open_vault_verifies,
                    backed_up,
                    prf,
                };
                app_request(app, package, certificates, asset_links).ok_or(Problem::InvalidValue)
            }
        }
    }
}

fn obtain_lock(
    id: VaultId,
    password: Option<String>,
    finger_secret: Option<Vec<u8>>,
    finger_locks: Option<u64>,
) -> Result<Option<Lock>, Problem> {
    if let Some(password) = password {
        return state::vault_lock(id, &password).map(Some);
    }
    if let (Some(secret), Some(locks)) = (finger_secret, finger_locks) {
        let secret = Zeroizing::new(secret);
        let secret =
            <[u8; 64]>::try_from(secret.as_slice()).map_err(|_| Problem::WrongCredential)?;
        return state::lock_with_fingerprint(id, &Zeroizing::new(secret), locks).map(Some);
    }
    Ok(None)
}

fn shorten(text: &str) -> &str {
    if text.len() <= 1024 {
        return text;
    }
    let mut end = 1024;
    while !text.is_char_boundary(end) {
        end = end.saturating_sub(1);
    }
    text.get(..end).unwrap_or_default()
}

fn attestation_json(
    attestation: &Attestation,
    wants_cred_props: bool,
    wants_large_blob: bool,
    wants_prf: bool,
) -> String {
    let id = encode_b64url(&attestation.credential_id);
    let mut extensions = serde_json::Map::new();
    if wants_large_blob {
        extensions.insert("largeBlob".to_owned(), json!({ "supported": false }));
    }
    if wants_cred_props {
        extensions.insert("credProps".to_owned(), json!({ "rk": true }));
    }
    if wants_prf {
        let mut prf = serde_json::Map::new();
        prf.insert("enabled".to_owned(), Json::Bool(true));
        if let Some(results) = prf_json(attestation.prf.as_ref()) {
            prf.insert("results".to_owned(), results);
        }
        extensions.insert("prf".to_owned(), Json::Object(prf));
    }
    json!({
        "id": id,
        "rawId": id,
        "type": "public-key",
        "authenticatorAttachment": "platform",
        "response": {
            "clientDataJSON": encode_b64url(&attestation.client_data),
            "attestationObject": encode_b64url(&attestation.attestation_object),
            "authenticatorData": encode_b64url(&attestation.authenticator_data),
            "publicKey": encode_b64url(&attestation.public_key),
            "publicKeyAlgorithm": COSE_ES256,
            "transports": ["internal"],
        },
        "clientExtensionResults": Json::Object(extensions),
    })
    .to_string()
}

fn assertion_json(assertion: &Assertion, wants_appid: bool, wants_prf: bool) -> String {
    let id = encode_b64url(&assertion.credential_id);
    let mut response = serde_json::Map::new();
    response.insert(
        "clientDataJSON".to_owned(),
        Json::String(encode_b64url(&assertion.client_data)),
    );
    response.insert(
        "authenticatorData".to_owned(),
        Json::String(encode_b64url(&assertion.authenticator_data)),
    );
    response.insert(
        "signature".to_owned(),
        Json::String(encode_b64url(&assertion.signature)),
    );
    if !assertion.user_handle.is_empty() {
        response.insert(
            "userHandle".to_owned(),
            Json::String(encode_b64url(&assertion.user_handle)),
        );
    }
    let mut extensions = serde_json::Map::new();
    if wants_appid {
        extensions.insert("appid".to_owned(), Json::Bool(false));
    }
    if wants_prf {
        let value = prf_json(assertion.prf.as_ref())
            .map(|results| json!({ "results": results }))
            .unwrap_or_else(|| json!({}));
        extensions.insert("prf".to_owned(), value);
    }
    json!({
        "id": id,
        "rawId": id,
        "type": "public-key",
        "authenticatorAttachment": "platform",
        "response": Json::Object(response),
        "clientExtensionResults": Json::Object(extensions),
    })
    .to_string()
}

pub fn passkey_rp_id(
    request_json: &str,
    origin: Option<String>,
    is_create: bool,
) -> Result<String, Problem> {
    let json = parse_json(request_json)?;
    resolve_rp_id(&json, origin.as_deref(), is_create)
}

pub fn passkeys_for_get(
    request_json: &str,
    origin: Option<String>,
) -> Result<Vec<PasskeyOption>, Problem> {
    let json = parse_json(request_json)?;
    let rp_id = resolve_rp_id(&json, origin.as_deref(), false)?;
    let allow = credential_ids(&json, "allowCredentials")?;
    let places = state::places()?;
    let mut found = Vec::new();
    for (place, is_open) in places {
        if !is_open {
            continue;
        }
        let vault_name = place.name.clone();
        let entries = state::read(place.id, |vault, _| Ok(vault.list()))?;
        for entry in entries {
            let Some(info) = is_matching_passkey(&entry, &rp_id) else {
                continue;
            };
            let matches_allow = if allow.is_empty() {
                !info.user_handle.is_empty()
            } else {
                allow.contains(&info.credential_id)
            };
            if !matches_allow {
                continue;
            }
            found.push(PasskeyOption {
                vault: write_id(&place.id.0),
                entry: write_id(&entry.id.0),
                rp_id: info.rp_id.clone(),
                user_name: info.user_name.to_string(),
                display_name: info.display_name.to_string(),
                vault_name: vault_name.clone(),
                is_locked: entry.locked,
                created_ms: info.created_ms.cast_signed(),
            });
        }
    }
    found.sort_by_key(|item| std::cmp::Reverse(item.created_ms));
    Ok(found)
}

fn is_excluded_in_open_vaults(rp_id: &str, exclude: &[Vec<u8>]) -> Result<bool, Problem> {
    if exclude.is_empty() {
        return Ok(false);
    }
    for (place, is_open) in state::places()? {
        if is_open
            && state::read(place.id, |vault, _| {
                Ok(vault.list().into_iter().any(|entry| {
                    is_matching_passkey(&entry, rp_id)
                        .is_some_and(|info| exclude.contains(&info.credential_id))
                }))
            })?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn preview_create_passkey(
    vault: &str,
    request_json: &str,
    origin: Option<String>,
) -> Result<PasskeyCreatePreview, Problem> {
    let id = vault_id(vault)?;
    let json = parse_json(request_json)?;
    if !allows_es256(&json) {
        return Err(Problem::InvalidValue);
    }
    let rp_id = resolve_rp_id(&json, origin.as_deref(), true)?;
    let user = json.get("user").ok_or(Problem::InvalidValue)?;
    let user_name = user
        .get("name")
        .and_then(Json::as_str)
        .ok_or(Problem::InvalidValue)?
        .to_owned();
    let display_name = user
        .get("displayName")
        .and_then(Json::as_str)
        .unwrap_or(&user_name)
        .to_owned();
    let exclude = credential_ids(&json, "excludeCredentials")?;
    let (is_read_only, entries) =
        state::read(id, |vault, _| Ok((vault.is_read_only(), vault.list())))?;
    if is_read_only {
        return Err(Problem::ReadOnly);
    }
    let already_excluded = is_excluded_in_open_vaults(&rp_id, &exclude)?;
    let mut existing_name = None;
    for entry in entries {
        let Some(info) = is_matching_passkey(&entry, &rp_id) else {
            continue;
        };
        if existing_name.is_none()
            && !user_name.is_empty()
            && info.user_name.eq_ignore_ascii_case(&user_name)
        {
            existing_name = Some(entry.name.to_string());
        }
    }
    Ok(PasskeyCreatePreview {
        rp_id,
        user_name,
        display_name,
        existing_name,
        already_excluded,
    })
}

pub fn sign_in_passkey(
    vault: &str,
    entry: &str,
    request_json: &str,
    caller: PasskeyCaller,
    password: Option<String>,
    finger_secret: Option<Vec<u8>>,
    finger_locks: Option<u64>,
) -> Result<String, Problem> {
    let (id, entry_id) = (vault_id(vault)?, entry_id(entry)?);
    let json = parse_json(request_json)?;
    let caller = PreparedCaller::from(caller)?;
    let rp_id = resolve_rp_id(&json, caller.origin(), false)?;
    let challenge = json
        .get("challenge")
        .and_then(Json::as_str)
        .ok_or(Problem::InvalidValue)?;
    let challenge = decode_b64url(challenge)?;
    let allow = credential_ids(&json, "allowCredentials")?;
    let (cred_id, entry_locked) = state::read(id, |vault, _| {
        let found = vault
            .list()
            .into_iter()
            .find(|item| item.id == entry_id)
            .ok_or(y3p_core::Error::NotFound)?;
        let info = is_matching_passkey(&found, &rp_id).ok_or(y3p_core::Error::NotFound)?;
        if !allow.is_empty() && !allow.contains(&info.credential_id) {
            return Err(y3p_core::Error::NotFound);
        }
        Ok((info.credential_id.clone(), found.locked))
    })?;
    let prf = parse_prf(&json, Some(&cred_id))?;
    let wants_appid = json
        .get("extensions")
        .and_then(|ext| ext.get("appid"))
        .is_some();
    let verification = json.get("userVerification").and_then(Json::as_str);
    let open_vault_verifies = verification != Some("discouraged") || prf.is_some();
    let backed_up = state::is_backed_up(id);
    let lock = obtain_lock(id, password, finger_secret, finger_locks)?;
    if entry_locked && lock.is_none() {
        return Err(Problem::Locked);
    }
    let request = caller.request(
        &rp_id,
        &challenge,
        open_vault_verifies,
        backed_up,
        prf.as_ref().map(OwnedPrf::as_inputs),
    )?;
    let assertion = state::read(id, |vault, _| {
        vault.sign_in(&mut System, entry_id, request, lock.as_ref())
    })?;
    Ok(assertion_json(&assertion, wants_appid, prf.is_some()))
}

pub fn create_passkey(
    vault: &str,
    request_json: &str,
    caller: PasskeyCaller,
    password: Option<String>,
    finger_secret: Option<Vec<u8>>,
    finger_locks: Option<u64>,
) -> Result<String, Problem> {
    let id = vault_id(vault)?;
    let json = parse_json(request_json)?;
    if !allows_es256(&json) {
        return Err(Problem::InvalidValue);
    }
    let caller = PreparedCaller::from(caller)?;
    let rp_id = resolve_rp_id(&json, caller.origin(), true)?;
    let challenge = json
        .get("challenge")
        .and_then(Json::as_str)
        .ok_or(Problem::InvalidValue)?;
    let challenge = decode_b64url(challenge)?;
    let user = json.get("user").ok_or(Problem::InvalidValue)?;
    let user_handle = user
        .get("id")
        .and_then(Json::as_str)
        .ok_or(Problem::InvalidValue)?;
    let user_handle = decode_b64url(user_handle)?;
    let user_name = shorten(
        user.get("name")
            .and_then(Json::as_str)
            .ok_or(Problem::InvalidValue)?,
    );
    let display_name = shorten(
        user.get("displayName")
            .and_then(Json::as_str)
            .unwrap_or(user_name),
    );
    let rp_name = shorten(
        json.get("rp")
            .and_then(|rp| rp.get("name"))
            .and_then(Json::as_str)
            .filter(|name| !name.trim().is_empty())
            .unwrap_or(&rp_id),
    );
    let exclude = credential_ids(&json, "excludeCredentials")?;
    if state::read(id, |vault, _| Ok(vault.is_read_only()))? {
        return Err(Problem::ReadOnly);
    }
    if is_excluded_in_open_vaults(&rp_id, &exclude)? {
        return Err(Problem::AlreadyExists);
    }
    let prf = parse_prf(&json, None)?;
    let wants_prf = json
        .get("extensions")
        .and_then(|ext| ext.get("prf"))
        .is_some();
    let wants_large_blob = json
        .get("extensions")
        .and_then(|ext| ext.get("largeBlob"))
        .is_some();
    let verification = json
        .get("authenticatorSelection")
        .and_then(|sel| sel.get("userVerification"))
        .and_then(Json::as_str);
    let open_vault_verifies = verification != Some("discouraged") || prf.is_some();
    let wants_cred_props = json
        .get("extensions")
        .and_then(|ext| ext.get("credProps"))
        .and_then(Json::as_bool)
        .unwrap_or(false);
    let lock = obtain_lock(id, password, finger_secret, finger_locks)?;
    let request = caller.request(
        &rp_id,
        &challenge,
        open_vault_verifies,
        false,
        prf.as_ref().map(OwnedPrf::as_inputs),
    )?;
    let mut edits = vec![Edit::Name(rp_name.to_owned().into())];
    let account = shorten(if !user_name.is_empty() {
        user_name
    } else {
        display_name
    });
    if !account.is_empty() {
        edits.push(Edit::Account(Some(account.to_owned().into())));
    }
    let website = match &caller {
        PreparedCaller::Browser { origin, .. } => browser_origin(origin)
            .and_then(|clean| {
                let host = clean
                    .strip_prefix("https://")
                    .or_else(|| clean.strip_prefix("http://"))
                    .and_then(|rest| rest.split(':').next());
                (host == Some(rp_id.as_str()))
                    .then(|| y3p_client::website_address(clean))
                    .flatten()
            })
            .or_else(|| y3p_client::website_address(&format!("https://{rp_id}"))),
        PreparedCaller::App { .. } => y3p_client::website_address(&format!("https://{rp_id}")),
    };
    if let Some(address) = website {
        edits.push(Edit::AddWebsite {
            address: address.into(),
            subdomains: false,
        });
    }
    let new = NewSitePasskey {
        user_handle: &user_handle,
        user_name,
        display_name,
    };
    let (_, attestation) = state::change(id, None, |vault, env| {
        vault.create_site_passkey(env, edits, request, &new, lock.as_ref())
    })?;
    Ok(attestation_json(
        &attestation,
        wants_cred_props,
        wants_large_blob,
        wants_prf,
    ))
}
