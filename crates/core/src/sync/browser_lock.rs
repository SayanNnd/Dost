//! The same lock as `native_lock`, for the browser. `ring` needs a C compiler for WebAssembly, and these libraries are only Rust.
use aes_gcm::{
    Aes256Gcm, KeyInit, Nonce,
    aead::{Aead, Payload},
};
use hkdf::Hkdf;
use sha2::Sha256;

use super::seal::NONCE;

#[cfg(target_arch = "wasm32")]
mod random {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = crypto, js_name = getRandomValues)]
        pub fn fill(bytes: &mut [u8]);
    }
}
#[cfg(target_arch = "wasm32")]
pub use random::fill;

pub fn derive(secret: &[u8], what: &str) -> [u8; 32] {
    let mut key = [0; 32];
    Hkdf::<Sha256>::new(Some(&b"dost sync 1"[..]), secret).expand(what.as_bytes(), &mut key).expect("32 bytes fit");
    key
}

fn lock(key: &[u8; 32]) -> Aes256Gcm {
    Aes256Gcm::new_from_slice(key).expect("the length is right")
}

pub fn close(key: &[u8; 32], nonce: &[u8; NONCE], about: &[u8], words: &[u8]) -> Vec<u8> {
    lock(key).encrypt(&Nonce::from(*nonce), Payload { msg: words, aad: about }).expect("the words are short enough")
}

pub fn open(key: &[u8; 32], nonce: &[u8; NONCE], about: &[u8], closed: &[u8]) -> Option<Vec<u8>> {
    lock(key).decrypt(&Nonce::from(*nonce), Payload { msg: closed, aad: about }).ok()
}
