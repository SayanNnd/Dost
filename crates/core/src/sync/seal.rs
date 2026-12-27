//! What the server gets is closed: it can put letters in an order, and it cannot read them.
//! One secret belongs to all devices of the user. The three keys for the server and for the letters come from it.
use base64::{Engine as _, prelude::BASE64_STANDARD};
use ring::{
    aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey},
    hkdf::{HKDF_SHA256, Salt},
    rand::{SecureRandom, SystemRandom},
};

use crate::{Error, Result};

/// The letters of a code. None of them looks like another one, and none is I, L, O or U.
const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// 16 letters of 5 bits.
const CODE: usize = 10;

fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    SystemRandom::new().fill(&mut bytes).expect("the system gives random numbers");
    bytes
}

fn derive(secret: &[u8], what: &str) -> [u8; 32] {
    let mut key = [0; 32];
    let made = Salt::new(HKDF_SHA256, b"dost sync 1").extract(secret);
    made.expand(&[what.as_bytes()], HKDF_SHA256).and_then(|made| made.fill(&mut key)).expect("32 bytes fit");
    key
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[derive(Clone, PartialEq)]
pub struct Secret([u8; 32]);

impl Secret {
    pub fn new() -> Self {
        Self(random())
    }

    pub fn text(&self) -> String {
        BASE64_STANDARD.encode(self.0)
    }

    pub fn read(text: &str) -> Option<Self> {
        Some(Self(BASE64_STANDARD.decode(text).ok()?.try_into().ok()?))
    }

    /// The name of the account at the server. It says nothing about the user.
    pub fn account(&self) -> String {
        hex(&derive(&self.0, "account")[..16])
    }

    /// Shows the server that a new device knows the secret, without the secret.
    pub fn door(&self) -> String {
        hex(&derive(&self.0, "door"))
    }

    pub fn seal(&self, about: &str, words: &[u8]) -> String {
        seal(&derive(&self.0, "letters"), about, words)
    }

    /// None when somebody changed the letter, or put it in another place.
    pub fn open(&self, about: &str, letter: &str) -> Option<Vec<u8>> {
        open(&derive(&self.0, "letters"), about, letter)
    }
}

impl Default for Secret {
    fn default() -> Self {
        Self::new()
    }
}

fn seal(key: &[u8; 32], about: &str, words: &[u8]) -> String {
    let key = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, key).expect("the length is right"));
    let nonce: [u8; NONCE_LEN] = random();
    let mut out = words.to_vec();
    key.seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::from(about.as_bytes()), &mut out).expect("the words are short enough");
    BASE64_STANDARD.encode([&nonce[..], &out].concat())
}

fn open(key: &[u8; 32], about: &str, letter: &str) -> Option<Vec<u8>> {
    let key = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, key).ok()?);
    let bytes = BASE64_STANDARD.decode(letter).ok()?;
    let (nonce, words) = bytes.split_first_chunk::<NONCE_LEN>()?;
    let mut words = words.to_vec();
    let open = key.open_in_place(Nonce::assume_unique_for_key(*nonce), Aad::from(about.as_bytes()), &mut words).ok()?;
    Some(open.to_vec())
}

/// The code that brings the secret to a new device. The server has it for ten minutes, gives it out one time, and cannot open it.
pub struct Ticket([u8; CODE]);

impl Ticket {
    pub fn new() -> Self {
        Self(random())
    }

    /// As the user reads it: "7K3M-0QXV-...".
    pub fn text(&self) -> String {
        let bits = self.0.iter().fold(0u128, |all, byte| all << 8 | u128::from(*byte));
        let letters: Vec<u8> = (0..16).rev().map(|n| LETTERS[(bits >> (n * 5) & 31) as usize]).collect();
        letters.chunks(4).map(|four| String::from_utf8_lossy(four).into_owned()).collect::<Vec<_>>().join("-")
    }

    /// Small letters, spaces and the letters that people mix up are all right.
    pub fn read(text: &str) -> Result<Self> {
        let plain = text.to_uppercase().replace(['I', 'L'], "1").replace('O', "0");
        let numbers: Option<Vec<u128>> =
            plain.bytes().filter(|c| c.is_ascii_alphanumeric()).map(|c| LETTERS.iter().position(|letter| *letter == c).map(|n| n as u128)).collect();
        let numbers = numbers.filter(|numbers| numbers.len() == 16).ok_or_else(|| Error::new("The code has 16 letters and numbers. Look at it again."))?;
        let bits = numbers.iter().fold(0u128, |all, n| all << 5 | n);
        Ok(Self(bits.to_be_bytes()[16 - CODE..].try_into().expect("the length is right")))
    }

    /// Where the letter is at the server.
    pub fn place(&self) -> String {
        hex(&derive(&self.0, "place")[..16])
    }

    pub fn wrap(&self, secret: &Secret) -> String {
        seal(&derive(&self.0, "wrap"), "secret", &secret.0)
    }

    pub fn unwrap(&self, letter: &str) -> Option<Secret> {
        Some(Secret(open(&derive(&self.0, "wrap"), "secret", letter)?.try_into().ok()?))
    }
}

impl Default for Ticket {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_letter_opens_only_with_its_secret_and_in_its_place() {
        let (mine, other) = (Secret::new(), Secret::new());
        let letter = mine.seal("chat-1", "नमस्ते".as_bytes());
        assert_eq!(mine.open("chat-1", &letter).unwrap(), "नमस्ते".as_bytes());
        assert!(mine.open("chat-2", &letter).is_none() && other.open("chat-1", &letter).is_none());
        let mut bytes = BASE64_STANDARD.decode(&letter).unwrap();
        *bytes.last_mut().unwrap() ^= 1;
        assert!(mine.open("chat-1", &BASE64_STANDARD.encode(bytes)).is_none());
        assert!(mine.open("chat-1", "").is_none() && mine.open("chat-1", "%%").is_none());
        assert_ne!(mine.seal("chat-1", b"a"), mine.seal("chat-1", b"a"));
        // The server knows these two. Neither is the secret or a part of the other one.
        assert!(mine.account() != other.account() && !mine.door().contains(&mine.account()));
        assert!(Secret::read(&mine.text()) == Some(mine) && Secret::read("short").is_none());
    }

    #[test]
    fn a_code_survives_the_hands_of_a_user() {
        for _ in 0..50 {
            let ticket = Ticket::new();
            let text = ticket.text();
            assert_eq!((text.len(), text.matches('-').count()), (19, 3));
            let typed = text.to_lowercase().replace('-', " ").replace('0', "o").replace('1', "l");
            assert_eq!(Ticket::read(&typed).unwrap().0, ticket.0);
        }
        for bad in ["", "7K3M-0QXV", "7K3M-0QXV-7K3M-0QXU", "7K3M-0QXV-7K3M-0QXV-7"] {
            assert!(Ticket::read(bad).is_err(), "{bad}");
        }
        let (ticket, secret) = (Ticket::new(), Secret::new());
        let letter = ticket.wrap(&secret);
        assert!(ticket.unwrap(&letter) == Some(secret) && Ticket::new().unwrap(&letter).is_none());
    }
}
