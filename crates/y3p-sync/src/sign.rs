//! AWS Signature Version 4, as S3 wants it: each part of the path is encoded once.

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use y3p_client::{Problem, S3Settings};
use zeroize::Zeroizing;

use crate::http::{Result, hex, secret, sum};
use crate::{names, time};

type Headers = Vec<(&'static str, Zeroizing<String>)>;

fn hmac(key: &[u8], text: &str) -> Result<Zeroizing<[u8; 32]>> {
    // It takes a key of any length.
    let mut mac = Hmac::<Sha256>::new_from_slice(key).map_err(|_| Problem::NotStorage)?;
    mac.update(text.as_bytes());
    Ok(Zeroizing::new(mac.finalize().into_bytes().into()))
}

/// The headers for this request, with the signature in one of them. `headers` are signed too, and have
/// their names in lower case. `url` is exactly as it is sent, with a query of `names::query`.
pub(crate) fn sign(
    settings: &S3Settings,
    method: &str,
    url: &str,
    mut headers: Headers,
    body: &[u8],
    now_ms: u64,
) -> Result<Headers> {
    let (place, query) = url.split_once('?').unwrap_or((url, ""));
    let address = names::split(place).ok_or(Problem::NotStorage)?;
    let path = if address.path.is_empty() {
        "/"
    } else {
        address.path
    };
    let time = time::write_basic(now_ms);
    let hash = hex(&sum(body));
    headers.push(("x-amz-content-sha256", secret(&*hash)));
    headers.push(("x-amz-date", secret(&*time)));

    let mut signed: Vec<_> = headers
        .iter()
        .map(|(name, value)| (*name, value.trim()))
        .collect();
    signed.push(("host", address.host));
    signed.sort_unstable();
    let names: Vec<_> = signed.iter().map(|(name, _)| *name).collect();
    let names = names.join(";");
    let lines = signed
        .iter()
        .map(|(name, value)| format!("{name}:{value}\n"));
    let lines: String = lines.collect();
    let request = format!("{method}\n{path}\n{query}\n{lines}\n{names}\n{hash}");

    let day = time.split('T').next().unwrap_or_default();
    let region = &*settings.region;
    let scope = format!("{day}/{region}/s3/aws4_request");
    let request = hex(&sum(request.as_bytes()));
    let text = format!("AWS4-HMAC-SHA256\n{time}\n{scope}\n{request}");
    let first = secret(format!("AWS4{}", *settings.secret));
    let mut key = hmac(first.as_bytes(), day)?;
    for part in [region, "s3", "aws4_request"] {
        key = hmac(&*key, part)?;
    }
    let signature = hex(&*hmac(&*key, &text)?);
    let key_id = &*settings.key_id;
    headers.push((
        "authorization",
        secret(format!(
            "AWS4-HMAC-SHA256 Credential={key_id}/{scope},SignedHeaders={names},Signature={signature}"
        )),
    ));
    Ok(headers)
}
