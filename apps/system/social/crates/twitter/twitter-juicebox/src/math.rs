use blake2::Blake2sMac;
use blake2::Blake2sMac256;
use blake2::digest::consts::U16;
use blake2::digest::{KeyInit, Mac};
use chacha20poly1305::ChaCha20Poly1305;
use chacha20poly1305::aead::Aead;
use curve25519_dalek::constants::{ED25519_BASEPOINT_POINT, RISTRETTO_BASEPOINT_POINT};
use curve25519_dalek::edwards::CompressedEdwardsY;
use curve25519_dalek::ristretto::{CompressedRistretto, RistrettoPoint};
use curve25519_dalek::scalar::Scalar;
use sha2::{Digest, Sha512};
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

use crate::error::{Error, Result};

const OPRF_DOMAIN: &[u8] = b"Juicebox_OPRF_2023_1;";
const DLEQ_DOMAIN: &[u8] = b"Juicebox_DLEQ_2023_1;";
const UNLOCK_TAG_LABEL: &[u8] = b"Unlock Key Tag";
const COMMITMENT_LABEL: &[u8] = b"Encrypted User Secret Commitment";
const ENCRYPTION_KEY_LABEL: &[u8] = b"User Secret Encryption Key";
const SECRET_NONCE: [u8; 12] = [0u8; 12];
pub(crate) const MAX_SECRET_LENGTH: usize = 128;

pub(crate) fn be4(length: usize) -> [u8; 4] {
    u32::try_from(length).unwrap_or(u32::MAX).to_be_bytes()
}

fn be2(length: usize) -> [u8; 2] {
    u16::try_from(length).unwrap_or(u16::MAX).to_be_bytes()
}

pub(crate) fn sha512(parts: &[&[u8]]) -> [u8; 64] {
    let mut hasher = Sha512::new();
    for part in parts {
        hasher.update(part);
    }
    hasher.finalize().into()
}

pub(crate) fn hash_to_point(input: &[u8]) -> RistrettoPoint {
    RistrettoPoint::from_uniform_bytes(&sha512(&[input]))
}

pub(crate) fn random_scalar() -> Scalar {
    let mut wide = Zeroizing::new([0u8; 64]);
    rand::fill(&mut wide[..]);
    Scalar::from_bytes_mod_order_wide(&wide)
}

pub(crate) fn point(bytes: &[u8]) -> Result<(RistrettoPoint, CompressedRistretto)> {
    let compressed =
        CompressedRistretto::from_slice(bytes).map_err(|_| Error::Malformed("bad point length"))?;
    let point = compressed
        .decompress()
        .ok_or(Error::Malformed("point is not canonical"))?;
    Ok((point, compressed))
}

pub(crate) fn scalar(bytes: &[u8]) -> Result<Scalar> {
    let bytes: [u8; 32] = bytes
        .try_into()
        .map_err(|_| Error::Malformed("bad scalar length"))?;
    Option::from(Scalar::from_canonical_bytes(bytes))
        .ok_or(Error::Malformed("scalar is not canonical"))
}

pub(crate) struct Blinded {
    pub(crate) factor: Scalar,
    pub(crate) input: CompressedRistretto,
    pub(crate) point: RistrettoPoint,
}

pub(crate) fn oprf_start(input: &[u8]) -> Blinded {
    let factor = random_scalar();
    let point = hash_to_point(input) * factor;
    Blinded {
        factor,
        input: point.compress(),
        point,
    }
}

pub(crate) fn oprf_finalize(input: &[u8], factor: &Scalar, output: &RistrettoPoint) -> [u8; 64] {
    let result = output * factor.invert();
    sha512(&[OPRF_DOMAIN, input, result.compress().as_bytes()])
}

pub(crate) fn dleq_verify(
    input: (&RistrettoPoint, &CompressedRistretto),
    public: (&RistrettoPoint, &CompressedRistretto),
    output: (&RistrettoPoint, &CompressedRistretto),
    challenge: &Scalar,
    response: &Scalar,
) -> Result<()> {
    let public_t = RISTRETTO_BASEPOINT_POINT * response - public.0 * challenge;
    let output_t = input.0 * response - output.0 * challenge;
    let expected = Scalar::from_bytes_mod_order_wide(&sha512(&[
        DLEQ_DOMAIN,
        input.1.as_bytes(),
        public.1.as_bytes(),
        output.1.as_bytes(),
        public_t.compress().as_bytes(),
        output_t.compress().as_bytes(),
    ]));
    if bool::from(expected.ct_eq(challenge)) {
        Ok(())
    } else {
        Err(Error::Crypto("the realm's oprf proof does not verify"))
    }
}

pub(crate) fn ed25519_verify(
    public: &[u8; 32],
    message: &[u8],
    signature: &[u8; 64],
) -> Result<()> {
    let compressed = CompressedEdwardsY(*public);
    let key = compressed
        .decompress()
        .ok_or(Error::Crypto("bad realm verifying key"))?;
    if key.is_small_order() {
        return Err(Error::Crypto("weak realm verifying key"));
    }
    let r_bytes: [u8; 32] = signature[..32]
        .try_into()
        .expect("signature halves are 32 bytes");
    let s_bytes: [u8; 32] = signature[32..]
        .try_into()
        .expect("signature halves are 32 bytes");
    let r = CompressedEdwardsY(r_bytes)
        .decompress()
        .ok_or(Error::Crypto("bad realm signature"))?;
    if r.is_small_order() {
        return Err(Error::Crypto("weak realm signature"));
    }
    let s: Scalar = Option::from(Scalar::from_canonical_bytes(s_bytes))
        .ok_or(Error::Crypto("bad realm signature"))?;
    let k = Scalar::from_bytes_mod_order_wide(&sha512(&[&r_bytes, public, message]));
    let expected = ED25519_BASEPOINT_POINT * s - key * k;
    if expected.compress().as_bytes() == &r_bytes {
        Ok(())
    } else {
        Err(Error::Crypto("the realm's key signature does not verify"))
    }
}

pub(crate) fn signed_key_message(realm: &[u8; 16], public_key: &[u8]) -> Vec<u8> {
    [
        &be2(realm.len())[..],
        realm,
        &be2(public_key.len()),
        public_key,
    ]
    .concat()
}

pub(crate) fn lagrange_at_zero(indices: &[u32], position: usize) -> Option<Scalar> {
    let own = Scalar::from(indices[position]);
    let mut numerator = Scalar::ONE;
    let mut denominator = Scalar::ONE;
    for (other, index) in indices.iter().enumerate() {
        if other == position {
            continue;
        }
        let index = Scalar::from(*index);
        numerator *= index;
        denominator *= index - own;
    }
    (denominator != Scalar::ZERO).then(|| numerator * denominator.invert())
}

pub(crate) fn unlock_key_and_commitment(oprf_output: &[u8; 64]) -> (Zeroizing<[u8; 32]>, [u8; 32]) {
    let digest = sha512(&[oprf_output]);
    let mut commitment = [0u8; 32];
    commitment.copy_from_slice(&digest[..32]);
    let mut key = Zeroizing::new([0u8; 32]);
    key.copy_from_slice(&digest[32..]);
    (key, commitment)
}

fn mac16(key: &[u8; 32], parts: &[&[u8]]) -> [u8; 16] {
    let mut mac = <Blake2sMac<U16> as KeyInit>::new_from_slice(key)
        .expect("blake2s keys of 32 bytes are valid");
    for part in parts {
        Mac::update(&mut mac, part);
    }
    mac.finalize().into_bytes().into()
}

pub(crate) fn unlock_key_tag(unlock_key: &[u8; 32], realm: &[u8; 16]) -> [u8; 16] {
    mac16(
        unlock_key,
        &[
            &be4(UNLOCK_TAG_LABEL.len()),
            UNLOCK_TAG_LABEL,
            &be4(realm.len()),
            realm,
        ],
    )
}

pub(crate) fn secret_commitment(
    unlock_key: &[u8; 32],
    realm: &[u8; 16],
    share: &[u8],
    encrypted: &[u8],
) -> [u8; 16] {
    mac16(
        unlock_key,
        &[
            &be4(COMMITMENT_LABEL.len()),
            COMMITMENT_LABEL,
            &be4(realm.len()),
            realm,
            &be4(share.len()),
            share,
            &be4(encrypted.len()),
            encrypted,
        ],
    )
}

pub(crate) fn encryption_key(seed: &[u8; 32], scalar: &Scalar) -> Zeroizing<[u8; 32]> {
    let mut mac = <Blake2sMac256 as KeyInit>::new_from_slice(seed)
        .expect("blake2s keys of 32 bytes are valid");
    for part in [
        &be4(ENCRYPTION_KEY_LABEL.len())[..],
        ENCRYPTION_KEY_LABEL,
        &be4(scalar.as_bytes().len()),
        scalar.as_bytes(),
    ] {
        Mac::update(&mut mac, part);
    }
    Zeroizing::new(mac.finalize().into_bytes().into())
}

pub(crate) fn decrypt_secret(key: &[u8; 32], encrypted: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    let cipher = ChaCha20Poly1305::new_from_slice(key).expect("chacha keys are 32 bytes");
    let padded = Zeroizing::new(
        cipher
            .decrypt(&SECRET_NONCE.into(), encrypted)
            .map_err(|_| Error::Crypto("the recovered secret does not decrypt"))?,
    );
    let length = usize::from(
        *padded
            .first()
            .ok_or(Error::Malformed("empty padded secret"))?,
    );
    if length > MAX_SECRET_LENGTH || padded.len() < length + 1 {
        return Err(Error::Malformed("bad padded secret"));
    }
    Ok(Zeroizing::new(padded[1..=length].to_vec()))
}
