//! The readers of `y3p-import` for JavaScript.
//!
//! Only `packages/import` uses this. It checks what it gives to these functions, turns
//! errors into `ImportError`, and has the documentation. Rules are in `y3p-import`: here
//! are only conversions, and pictures become grey.
//!
//! As in `y3p-wasm`, everything comes in as an array that is copied once into memory that
//! is cleared, and goes out as a JavaScript value made directly from such memory. Texts go
//! out as UTF-8 too, because JavaScript cannot wipe a string.

mod input;
mod output;

use js_sys::{Uint8Array, Uint8ClampedArray};
use wasm_bindgen::prelude::*;
use y3p_import::{Error, Kind};

/// The types that the attributes below name.
#[wasm_bindgen(typescript_custom_section)]
const TYPES: &str = "import type { Bytes, Found } from '../src/types'";

type Result<T> = std::result::Result<T, Code>;

/// An error of `y3p-import`. JavaScript catches its name, as a string.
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

/// See [`y3p_import::read_text`]. What is not UTF-8 is not recognised.
#[wasm_bindgen(js_name = readText, unchecked_return_type = "Found")]
pub fn read_text(text: &Uint8Array) -> Result<JsValue> {
    let text = input::bytes(text, y3p_import::MAX_TEXT_BYTES)?;
    let text = str::from_utf8(&text).map_err(|_| Error::NotRecognised)?;
    Ok(output::found(&y3p_import::read_text(text)?))
}

/// See [`y3p_import::read_file`]. No file has a password that is not UTF-8.
#[wasm_bindgen(js_name = readFile, unchecked_return_type = "Found")]
pub fn read_file(file: &Uint8Array, password: Option<Uint8Array>) -> Result<JsValue> {
    let file = input::bytes(file, y3p_import::MAX_FILE_BYTES)?;
    let password = password.map(|password| input::bytes(&password, usize::MAX));
    let password = password.transpose()?;
    let password = password.as_ref().map(|password| str::from_utf8(password));
    let password = password.transpose().map_err(|_| Error::WrongPassword)?;
    Ok(output::found(&y3p_import::read_file(&file, password)?))
}

/// See [`y3p_import::read_picture`]. The picture is RGBA, as a canvas gives it.
#[wasm_bindgen(js_name = readPicture, unchecked_return_type = "Bytes[]")]
pub fn read_picture(
    rgba: &Uint8ClampedArray,
    width: u32,
    height: u32,
    is_page: bool,
) -> Result<JsValue> {
    let grey = input::picture(rgba, width, height)?;
    let kind = if is_page { Kind::Page } else { Kind::Camera };
    let codes = y3p_import::read_picture(&grey, width, height, kind)?;
    Ok(output::codes(&codes))
}

/// The same for a frame of a camera, which is grey already. `stride` is how many bytes
/// after the start of a row the next one starts.
#[wasm_bindgen(js_name = readFrame, unchecked_return_type = "Bytes[]")]
pub fn read_frame(grey: &Uint8Array, width: u32, height: u32, stride: u32) -> Result<JsValue> {
    let grey = input::frame(grey, width, height, stride)?;
    let codes = y3p_import::read_picture(&grey, width, height, Kind::Camera)?;
    Ok(output::codes(&codes))
}
