//! Chiffrement et compression des échanges.

use crate::PronoteError;
use aes::{
    Aes128,
    cipher::{BlockModeDecrypt, BlockModeEncrypt, KeyIvInit, block_padding::Pkcs7},
};
use flate2::{Compression, read::DeflateDecoder, write::DeflateEncoder};
use md5::{Digest, Md5};
use std::io::{Read, Write};

/// Taille maximale d'une réponse décompressée, contre une réponse piégée.
const MAX_INFLATED: u64 = 64 << 20;

#[derive(Clone, Default)]
pub struct Cipher {
    pub key: Vec<u8>,
    pub iv: Vec<u8>,
}

impl Cipher {
    fn parts(&self) -> ([u8; 16], [u8; 16]) {
        let iv = if self.iv.is_empty() { [0; 16] } else { Md5::digest(&self.iv).into() };
        (Md5::digest(&self.key).into(), iv)
    }

    pub fn encrypt(&self, plain: &[u8]) -> String {
        let (key, iv) = self.parts();
        hex::encode(cbc::Encryptor::<Aes128>::new(&key.into(), &iv.into()).encrypt_padded_vec::<Pkcs7>(plain))
    }

    pub fn decrypt(&self, hexa: &str) -> Option<Vec<u8>> {
        let (key, iv) = self.parts();
        let bytes = hex::decode(hexa).ok()?;
        cbc::Decryptor::<Aes128>::new(&key.into(), &iv.into()).decrypt_padded_vec::<Pkcs7>(&bytes).ok()
    }
}

/// PRONOTE compresse l'écriture hexadécimale du texte, pas le texte lui-même.
pub fn deflate(text: &str) -> Vec<u8> {
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::new(6));
    encoder.write_all(hex::encode(text).as_bytes()).and_then(|()| encoder.finish()).expect("écriture en mémoire")
}

pub fn inflate(bytes: &[u8]) -> Result<String, PronoteError> {
    let mut text = String::new();
    DeflateDecoder::new(bytes)
        .take(MAX_INFLATED)
        .read_to_string(&mut text)
        .map_err(|_| PronoteError::Protocol("décompression"))?;
    Ok(text)
}
