//! What the core needs from the browser or Node.

use wasm_bindgen::prelude::*;
use y3p_core::{Env, Error};

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = Date)]
    fn now() -> f64;

    /// Writes directly into the memory of this instance.
    #[wasm_bindgen(catch, js_namespace = crypto, js_name = getRandomValues)]
    fn get_random_values(out: &mut [u8]) -> Result<(), JsValue>;
}

pub struct Host;

impl Env for Host {
    #[expect(
        clippy::as_conversions,
        reason = "there is no other way, and it gives the nearest number in range"
    )]
    fn now_ms(&self) -> u64 {
        now() as u64
    }

    fn fill_random(&mut self, out: &mut [u8]) -> Result<(), Error> {
        get_random_values(out).map_err(|_| Error::RandomFailed)
    }
}
