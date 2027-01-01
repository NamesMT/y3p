//! Passkeys of websites. Nothing but the export gives a private key to JavaScript.

use js_sys::Uint8Array;
use wasm_bindgen::prelude::*;
use y3p_core::{NewSitePasskey, PrfInputs, PrfResults, SitePasskeyExport};
use zeroize::Zeroizing;

use crate::Result;
use crate::host::Host;
use crate::input::{Credential, Edits, bytes, entry_ids, fixed, text};
use crate::lock::Locks;
use crate::output::{self, array, object, or_null, site_passkey_fields};
use crate::vault::Vault;
use crate::{Code, tagged};

type Input = Zeroizing<Vec<u8>>;

/// What a website asks for: see [`y3p_core::Ceremony`].
#[wasm_bindgen]
pub struct Ceremony {
    rp_id: Zeroizing<String>,
    challenge: Zeroizing<Vec<u8>>,
    origin: Zeroizing<String>,
    top_origin: Option<Zeroizing<String>>,
    open_vault_verifies: bool,
    backed_up: bool,
    related_origin: bool,
    prf: Option<(Input, Option<Input>)>,
}

#[wasm_bindgen]
impl Ceremony {
    #[wasm_bindgen(constructor)]
    pub fn new(
        rp_id: &Uint8Array,
        challenge: &Uint8Array,
        origin: &Uint8Array,
        top_origin: Option<Uint8Array>,
        open_vault_verifies: bool,
        backed_up: bool,
        related_origin: bool,
    ) -> Result<Ceremony> {
        Ok(Self {
            rp_id: text(rp_id)?,
            challenge: bytes(challenge)?,
            origin: text(origin)?,
            top_origin: top_origin.as_ref().map(text).transpose()?,
            open_vault_verifies,
            backed_up,
            related_origin,
            prf: None,
        })
    }

    pub fn prf(&mut self, first: &Uint8Array, second: Option<Uint8Array>) -> Result<()> {
        let second = second.as_ref().map(bytes).transpose()?;
        self.prf = Some((bytes(first)?, second));
        Ok(())
    }
}

impl Ceremony {
    fn get(&self) -> y3p_core::SiteRequest<'_> {
        let prf = self.prf.as_ref().map(|(first, second)| PrfInputs {
            first,
            second: second.as_ref().map(|second| &second[..]),
        });
        let ceremony = y3p_core::Ceremony {
            rp_id: &self.rp_id,
            challenge: &self.challenge,
            origin: &self.origin,
            top_origin: self.top_origin.as_ref().map(|origin| origin.as_str()),
            open_vault_verifies: self.open_vault_verifies,
            backed_up: self.backed_up,
            prf,
        };
        if self.related_origin {
            y3p_core::SiteRequest::related(ceremony)
        } else {
            (&ceremony).into()
        }
    }
}

fn prf_results(results: Option<&PrfResults>) -> JsValue {
    or_null(results.map(|results| {
        let second = results.second.as_ref();
        object([
            ("first", output::bytes(&results.first[..])),
            (
                "second",
                or_null(second.map(|second| output::bytes(&second[..]))),
            ),
        ])
    }))
}

fn exported(passkey: std::result::Result<SitePasskeyExport, y3p_core::Error>) -> JsValue {
    let passkey = match passkey {
        Ok(passkey) => passkey,
        Err(error) => return tagged("failed", [("error", Code(error).into())]),
    };
    let prf_secret = passkey.prf_secret.as_ref();
    let secrets = [
        ("type", "passkey".into()),
        ("privateKey", output::bytes(&passkey.private_key)),
        (
            "prfSecret",
            or_null(prf_secret.map(|secret| output::bytes(secret))),
        ),
        ("countsByTime", passkey.counts_by_time.into()),
    ];
    let fields = site_passkey_fields(&passkey.info);
    object(secrets.into_iter().chain(fields))
}

#[wasm_bindgen]
impl Vault {
    /// `locks`: only its `here` counts, in both of these.
    #[wasm_bindgen(
        js_name = createSitePasskey,
        unchecked_return_type = "{ entry: Bytes, attestation: Attestation }"
    )]
    pub fn create_site_passkey(
        &mut self,
        edits: Edits,
        ceremony: &Ceremony,
        user_handle: &Uint8Array,
        user_name: &Uint8Array,
        display_name: &Uint8Array,
        locks: &Locks,
    ) -> Result<JsValue> {
        let new = NewSitePasskey {
            user_handle: &bytes(user_handle)?,
            user_name: &text(user_name)?,
            display_name: &text(display_name)?,
        };
        let (edits, lock) = (edits.all(), locks.get().here);
        let made = self
            .0
            .create_site_passkey(&mut Host, edits, ceremony.get(), &new, lock)?;
        let (entry, attestation) = made;
        let attestation = object([
            ("credentialId", output::bytes(&attestation.credential_id)),
            ("clientData", output::bytes(&attestation.client_data)),
            (
                "authenticatorData",
                output::bytes(&attestation.authenticator_data),
            ),
            (
                "attestationObject",
                output::bytes(&attestation.attestation_object),
            ),
            ("publicKey", output::bytes(&attestation.public_key)),
            ("prf", prf_results(attestation.prf.as_ref())),
        ]);
        Ok(object([
            ("entry", output::bytes(&entry.0)),
            ("attestation", attestation),
        ]))
    }

    #[wasm_bindgen(js_name = signIn, unchecked_return_type = "Assertion")]
    pub fn sign_in(
        &self,
        entry: &Uint8Array,
        ceremony: &Ceremony,
        locks: &Locks,
    ) -> Result<JsValue> {
        let entry = y3p_core::EntryId(fixed(entry)?);
        let lock = locks.get().here;
        let assertion = self.0.sign_in(&mut Host, entry, ceremony.get(), lock)?;
        Ok(object([
            ("credentialId", output::bytes(&assertion.credential_id)),
            ("clientData", output::bytes(&assertion.client_data)),
            (
                "authenticatorData",
                output::bytes(&assertion.authenticator_data),
            ),
            ("signature", output::bytes(&assertion.signature)),
            ("userHandle", output::bytes(&assertion.user_handle)),
            ("prf", prf_results(assertion.prf.as_ref())),
        ]))
    }

    #[wasm_bindgen(js_name = exportSitePasskeys, unchecked_return_type = "ExportedSitePasskey[]")]
    pub fn export_site_passkeys(
        &self,
        credential: &Credential,
        old: Option<Uint8Array>,
        ids: &Uint8Array,
    ) -> Result<JsValue> {
        let ids = entry_ids(ids)?;
        let approval = self.approve(credential, old.as_ref())?;
        Ok(array(
            self.0.export_site_passkeys(approval, &ids)?,
            exported,
        ))
    }
}
