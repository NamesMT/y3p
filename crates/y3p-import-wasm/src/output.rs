//! What the readers give to JavaScript, as plain objects. Their types are in
//! `packages/import/src/types.ts`.

use js_sys::{Array, Object, Reflect, Uint8Array};
use wasm_bindgen::JsValue;
use y3p_import::{
    Algorithm, Earlier, EntryKind, Extra, Found, Item, Lack, Look, Part, Passkey, Reason,
    RecoveryCode, Refused, Secret,
};
use zeroize::Zeroizing;

fn object(fields: &[(&str, JsValue)]) -> JsValue {
    let object = Object::new();
    for (name, value) in fields {
        // This cannot fail for a new object.
        let _ = Reflect::set(&object, &(*name).into(), value);
    }
    object.into()
}

fn bytes(bytes: impl AsRef<[u8]>) -> JsValue {
    Uint8Array::from(bytes.as_ref()).into()
}

/// `null` stands for `None`.
fn text_or_null(text: Option<&Zeroizing<String>>) -> JsValue {
    text.map_or(JsValue::NULL, |text| bytes(text.as_str()))
}

fn array<T>(items: &[T], value: impl Fn(&T) -> JsValue) -> JsValue {
    items.iter().map(value).collect::<Array>().into()
}

pub fn codes(codes: &[Zeroizing<Vec<u8>>]) -> JsValue {
    array(codes, |code| bytes(&**code))
}

pub fn found(found: &Found) -> JsValue {
    let mut fields = vec![
        ("entries", array(&found.entries, item)),
        ("refused", array(&found.refused, refused)),
        ("part", found.part.as_ref().map_or(JsValue::NULL, part)),
    ];
    if !found.unread.is_empty() {
        let unread = array(&found.unread, |name| bytes(name.as_str()));
        fields.push(("unread", unread));
    }
    object(&fields)
}

fn item(item: &Item) -> JsValue {
    let mut fields = vec![
        ("name", bytes(item.name.as_str())),
        ("account", text_or_null(item.account.as_ref())),
        ("notes", text_or_null(item.notes.as_ref())),
        (
            "websites",
            array(&item.websites, |website| bytes(website.as_str())),
        ),
    ];
    fields.append(&mut secret(&item.secret));
    if let Some(value) = &item.extra {
        fields.push(("extra", extra(value)));
    }
    object(&fields)
}

fn secret(secret: &Secret) -> Vec<(&'static str, JsValue)> {
    match secret {
        Secret::Otp(otp) => vec![
            ("secret", bytes(&*otp.secret)),
            ("algorithm", algorithm(otp.algorithm).into()),
            ("digits", otp.digits.into()),
            ("period", otp.period.into()),
        ],
        Secret::Password(password) => vec![("password", bytes(password.as_str()))],
        Secret::Token(token) => vec![("token", bytes(token.as_str()))],
        Secret::Missing(kind) => {
            let kind = match kind {
                EntryKind::Code => "code",
                EntryKind::Password => "password",
                EntryKind::Token => "token",
            };
            vec![("missing", kind.into())]
        }
    }
}

fn extra(extra: &Extra) -> JsValue {
    object(&[
        (
            "passkey",
            extra.passkey.as_ref().map_or(JsValue::NULL, passkey),
        ),
        ("recoveryCodes", recovery_codes(&extra.recovery_codes)),
        ("subdomains", array(&extra.subdomains, |is| (*is).into())),
        ("look", extra.look.as_ref().map_or(JsValue::NULL, look)),
        (
            "expiresOn",
            extra.expires_on.map_or(JsValue::NULL, Into::into),
        ),
        ("inTrash", extra.in_trash.into()),
        ("archived", extra.archived.into()),
        ("leftOut", extra.left_out.into()),
        (
            "earlier",
            array(&extra.earlier, |version| match version {
                Earlier::Notes(notes) => object(&[("notes", bytes(notes.as_str()))]),
                Earlier::Secret(value) => object(&secret(value)),
                Earlier::RecoveryCodes(codes) => {
                    object(&[("recoveryCodes", recovery_codes(codes))])
                }
            }),
        ),
        ("lacks", array(&extra.lacks, |lack| lack_name(*lack).into())),
    ])
}

fn recovery_codes(codes: &[RecoveryCode]) -> JsValue {
    array(codes, |code| {
        object(&[
            ("text", bytes(code.text.as_str())),
            ("used", code.used.into()),
        ])
    })
}

fn passkey(key: &Passkey) -> JsValue {
    object(&[
        ("credentialId", bytes(&*key.credential_id)),
        ("privateKey", bytes(&*key.private_key)),
        (
            "prfSecret",
            key.prf_secret
                .as_ref()
                .map_or(JsValue::NULL, |secret| bytes(&**secret)),
        ),
        ("countsByTime", key.counts_by_time.into()),
        ("rpId", bytes(key.rp_id.as_str())),
        ("userHandle", bytes(&*key.user_handle)),
        ("userName", bytes(key.user_name.as_str())),
        ("displayName", bytes(key.display_name.as_str())),
        ("createdMs", key.created_ms.into()),
    ])
}

fn look(look: &Look) -> JsValue {
    object(&[
        ("icon", text_or_null(look.icon.as_ref())),
        ("iconHue", look.icon_hue.map_or(JsValue::NULL, Into::into)),
    ])
}

fn lack_name(lack: Lack) -> &'static str {
    match lack {
        Lack::Fields => "fields",
        Lack::Passkeys => "passkeys",
        Lack::WebsiteRules => "websiteRules",
    }
}

fn algorithm(algorithm: Algorithm) -> &'static str {
    match algorithm {
        Algorithm::Sha1 => "sha1",
        Algorithm::Sha256 => "sha256",
        Algorithm::Sha512 => "sha512",
    }
}

fn refused(refused: &Refused) -> JsValue {
    let reason = match refused.reason {
        Reason::Counter => "counter",
        Reason::Steam => "steam",
        Reason::Algorithm => "algorithm",
        Reason::Digits => "digits",
        Reason::Period => "period",
        Reason::Secret => "secret",
        Reason::UnknownType => "unknownType",
        Reason::NoPassword => "noPassword",
        Reason::Passkey => "passkey",
        Reason::Note => "note",
        Reason::Card => "card",
        Reason::Identity => "identity",
        Reason::SshKey => "sshKey",
        Reason::Document => "document",
        Reason::TooLong => "tooLong",
        Reason::Unreadable => "unreadable",
    };
    object(&[
        ("position", refused.position.into()),
        ("name", text_or_null(refused.name.as_ref())),
        ("reason", reason.into()),
    ])
}

fn part(part: &Part) -> JsValue {
    object(&[
        ("export", part.export.into()),
        ("index", part.index.into()),
        ("count", part.count.into()),
    ])
}
