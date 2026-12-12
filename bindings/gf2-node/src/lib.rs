//! Optional Linux Node binding. The main crate does not depend on Node.
use napi::bindgen_prelude::{Uint32Array, Uint8Array};
use napi_derive::napi;

/// Solve packed binary equations using the same format as the WASM export.
#[napi(js_name = "solveGf2")]
pub fn solve_gf2(columns: u32, words: Uint32Array, rhs: Uint8Array) -> napi::Result<Uint8Array> {
    sublinear_solver::gf2::solve_words(columns, &words, &rhs)
        .map(Uint8Array::from)
        .map_err(|msg| napi::Error::from_reason(msg.to_owned()))
}
