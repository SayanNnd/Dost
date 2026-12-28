//! The lock of `seal` on a computer and a phone.
use ring::{
    aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey},
    hkdf::{HKDF_SHA256, Salt},
    rand::{SecureRandom, SystemRandom},
};

use super::seal::NONCE;

pub fn fill(bytes: &mut [u8]) {
    SystemRandom::new().fill(bytes).expect("the system gives random numbers");
}

pub fn derive(secret: &[u8], what: &str) -> [u8; 32] {
    let mut key = [0; 32];
    let made = Salt::new(HKDF_SHA256, b"dost sync 1").extract(secret);
    made.expand(&[what.as_bytes()], HKDF_SHA256).and_then(|made| made.fill(&mut key)).expect("32 bytes fit");
    key
}

fn lock(key: &[u8; 32]) -> LessSafeKey {
    LessSafeKey::new(UnboundKey::new(&AES_256_GCM, key).expect("the length is right"))
}

pub fn close(key: &[u8; 32], nonce: &[u8; NONCE], about: &[u8], words: &[u8]) -> Vec<u8> {
    let mut out = words.to_vec();
    lock(key).seal_in_place_append_tag(Nonce::assume_unique_for_key(*nonce), Aad::from(about), &mut out).expect("the words are short enough");
    out
}

pub fn open(key: &[u8; 32], nonce: &[u8; NONCE], about: &[u8], closed: &[u8]) -> Option<Vec<u8>> {
    let mut words = closed.to_vec();
    let open = lock(key).open_in_place(Nonce::assume_unique_for_key(*nonce), Aad::from(about), &mut words).ok()?;
    Some(open.to_vec())
}
