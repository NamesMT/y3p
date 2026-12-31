//! The y3p vault core for JavaScript.
//!
//! Only `packages/core` uses this. It checks what it gives to these functions, turns
//! errors into `Y3pError`, and has the documentation. Rules are in `y3p-core`: here
//! are only conversions.
//!
//! What can be secret comes in and goes out as follows, because the code that
//! `wasm-bindgen` generates for strings frees memory without clearing it:
//!
//! - in: as a `Uint8Array`, which is copied once into memory that is cleared;
//! - out: as a JavaScript value that is made directly from memory that is cleared.
//!
//! What is made only for one call is given by value, so that its memory is free again
//! afterwards.

mod compare;
mod host;
mod input;
mod lock;
mod output;
mod site_passkeys;
mod vault;

use std::rc::Rc;

use js_sys::Uint8Array;
use wasm_bindgen::prelude::*;
use y3p_core::{
    Error, Kit, VaultId, draw_kit, open_with_passkey, read_header, read_kit, read_pairing,
    read_setup_key,
};
use zeroize::Zeroizing;

use self::input::{KitKind, Saved, bytes, fixed, local_file, passkey_secret, text};
use self::output::{object, storage};

/// The types that the attributes below name.
#[wasm_bindgen(typescript_custom_section)]
const TYPES: &str = "import type {
  Assertion,
  Attestation,
  Bytes,
  ChangedSince,
  ClockCheck,
  CodeWithPassword,
  Copied,
  DeviceInfo,
  Difference,
  EntrySummary,
  ExportedSitePasskey,
  FileIds,
  Grid,
  KitInfo,
  NewKit,
  OldSlots,
  OneTimeCode,
  Report,
  RevealedVersion,
  RoundOutcome,
  Saved as SavedVault,
  SealedForPasskey,
  SavedState,
  Storage as StorageLogin,
  ToSave,
  UploadNeed,
} from '../src/types'";

type Result<T> = std::result::Result<T, Code>;

/// An error of the core. JavaScript catches its name, as a string.
pub struct Code(Error);

impl From<Error> for Code {
    fn from(error: Error) -> Self {
        Self(error)
    }
}

impl From<Code> for JsValue {
    fn from(Code(error): Code) -> Self {
        Self::from_str(&format!("{error:?}"))
    }
}

/// What a new device needs to join a vault.
#[wasm_bindgen]
pub struct Pairing(Rc<y3p_core::Pairing>);

#[wasm_bindgen]
impl Pairing {
    pub fn read(code: &Uint8Array, password: &Uint8Array) -> Result<Pairing> {
        let pairing = read_pairing(&text(code)?, &text(password)?)?;
        Ok(Self(Rc::new(pairing)))
    }

    /// The same contents once more, for a function that takes them.
    pub fn share(&self) -> Pairing {
        Self(Rc::clone(&self.0))
    }

    #[wasm_bindgen(unchecked_return_type = "Bytes")]
    pub fn vault(&self) -> JsValue {
        output::bytes(&self.0.vault.0)
    }

    #[wasm_bindgen(unchecked_return_type = "StorageLogin")]
    pub fn storage(&self) -> JsValue {
        storage(&self.0.storage)
    }
}

/// Checks a kit code, and gives its kind.
#[wasm_bindgen(js_name = kitKind, unchecked_return_type = "KitKind")]
pub fn kit_kind(code: &Uint8Array) -> Result<JsValue> {
    Ok(KitKind::name(match read_kit(&text(code)?)? {
        Kit::Normal(_) => y3p_core::KitKind::Normal,
        Kit::Strict(_) => y3p_core::KitKind::Strict,
    }))
}

/// See [`draw_kit`]. A square is 1 if it is dark, otherwise 0.
#[wasm_bindgen(js_name = drawKit, unchecked_return_type = "Grid")]
pub fn draw(code: &Uint8Array) -> Result<JsValue> {
    let grid = draw_kit(&read_kit(&text(code)?)?)?;
    let dark: Zeroizing<Vec<u8>> =
        Zeroizing::new(grid.dark.iter().copied().map(u8::from).collect());
    Ok(object([
        ("size", grid.size.into()),
        ("dark", output::bytes(&dark)),
    ]))
}

/// See [`read_setup_key`].
#[wasm_bindgen(js_name = setupKey, unchecked_return_type = "Bytes")]
pub fn setup_key(typed: &Uint8Array) -> Result<JsValue> {
    Ok(output::bytes(&read_setup_key(&text(typed)?)?))
}

/// See [`open_with_passkey`].
#[wasm_bindgen(js_name = openWithPasskey, unchecked_return_type = "Bytes")]
pub fn passkey(vault: &Uint8Array, secret: &Uint8Array, sealed: &Uint8Array) -> Result<JsValue> {
    let (secret, sealed) = (bytes(secret)?, bytes(sealed)?);
    let key = open_with_passkey(VaultId(fixed(vault)?), passkey_secret(&secret)?, &sealed)?;
    Ok(output::bytes(key.as_bytes()))
}

/// The ids in the header of a file, which can be forged.
#[wasm_bindgen(js_name = fileIds, unchecked_return_type = "FileIds")]
pub fn file_ids(file: &Uint8Array) -> Result<JsValue> {
    let header = read_header(&local_file(file)?)?;
    Ok(object([
        ("vault", output::bytes(&header.vault.0)),
        ("device", output::bytes(&header.device.0)),
        ("sequence", header.sequence.into()),
    ]))
}

/// See [`y3p_core::Saved::exported`].
#[wasm_bindgen(unchecked_return_type = "SavedState")]
pub fn exported(saved: Saved) -> JsValue {
    output::state(&saved.0.exported())
}

/// An object with a `type`, by which JavaScript tells the variants of an enum apart.
fn tagged<const N: usize>(name: &str, fields: [(&str, JsValue); N]) -> JsValue {
    object([("type", name.into())].into_iter().chain(fields))
}
