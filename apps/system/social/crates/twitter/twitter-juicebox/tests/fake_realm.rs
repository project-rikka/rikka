use std::sync::Mutex;

use argon2::{Algorithm, Argon2, Params, Version};
use blake2::digest::Mac;
use blake2::digest::consts::U16;
use blake2::{Blake2sMac, Blake2sMac256};
use chacha20poly1305::ChaCha20Poly1305;
use chacha20poly1305::aead::{Aead, KeyInit};
use curve25519_dalek::constants::{ED25519_BASEPOINT_POINT, RISTRETTO_BASEPOINT_POINT};
use curve25519_dalek::ristretto::{CompressedRistretto, RistrettoPoint};
use curve25519_dalek::scalar::Scalar;
use sha2::{Digest, Sha512};
use twitter_juicebox::{Http, PROTOCOL_VERSION, Response};

pub(crate) const PIN: &[u8] = b"2468";
const VERSION: [u8; 16] = [9; 16];
const GUESSES: u64 = 10;

pub(crate) enum Cbor {
    Unsigned(u64),
    Bytes(Vec<u8>),
    Map(Vec<(&'static str, Cbor)>),
}

fn head(out: &mut Vec<u8>, major: u8, length: u64) {
    match length {
        0..=23 => out.push((major << 5) | length as u8),
        24..=0xff => out.extend_from_slice(&[(major << 5) | 24, length as u8]),
        _ => {
            out.push((major << 5) | 25);
            out.extend_from_slice(&(length as u16).to_be_bytes());
        }
    }
}

impl Cbor {
    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Cbor::Unsigned(value) => head(out, 0, *value),
            Cbor::Bytes(bytes) => {
                head(out, 2, bytes.len() as u64);
                out.extend_from_slice(bytes);
            }
            Cbor::Map(pairs) => {
                head(out, 5, pairs.len() as u64);
                for (key, value) in pairs {
                    head(out, 3, key.len() as u64);
                    out.extend_from_slice(key.as_bytes());
                    value.encode(out);
                }
            }
        }
    }

    fn answer(
        step: &'static str,
        kind: &'static str,
        fields: Vec<(&'static str, Cbor)>,
    ) -> Vec<u8> {
        let mut out = Vec::new();
        Cbor::Map(vec![(step, Cbor::Map(vec![(kind, Cbor::Map(fields))]))]).encode(&mut out);
        out
    }
}

fn sha512(parts: &[&[u8]]) -> [u8; 64] {
    let mut hasher = Sha512::new();
    for part in parts {
        hasher.update(part);
    }
    hasher.finalize().into()
}

fn random_scalar() -> Scalar {
    let mut wide = [0u8; 64];
    for byte in &mut wide {
        *byte = rand_byte();
    }
    Scalar::from_bytes_mod_order_wide(&wide)
}

fn rand_byte() -> u8 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static STATE: AtomicU64 = AtomicU64::new(0x9e37_79b9_7f4a_7c15);
    let mut value = STATE.fetch_add(0x9e37_79b9_7f4a_7c15, Ordering::Relaxed);
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (value ^ (value >> 31)) as u8
}

fn labelled(parts: &[&[u8]]) -> Vec<u8> {
    parts
        .iter()
        .flat_map(|part| [(part.len() as u32).to_be_bytes().to_vec(), part.to_vec()].concat())
        .collect()
}

fn mac16(key: &[u8], parts: &[&[u8]]) -> Vec<u8> {
    let mut mac = <Blake2sMac<U16> as blake2::digest::KeyInit>::new_from_slice(key).expect("a key");
    Mac::update(&mut mac, &labelled(parts));
    mac.finalize().into_bytes().to_vec()
}

struct Share {
    id: [u8; 16],
    address: String,
    token: String,
    oprf: Scalar,
    oprf_public: [u8; 32],
    verifying: [u8; 32],
    signature: [u8; 64],
    tag: Vec<u8>,
    scalar_share: Scalar,
    secret_commitment: Vec<u8>,
}

pub(crate) struct Sent {
    pub(crate) url: String,
}

pub(crate) struct FakeRealms {
    shares: Vec<Share>,
    commitment: [u8; 32],
    encrypted: Vec<u8>,
    guesses_used: Mutex<u64>,
    pub(crate) requests: Mutex<Vec<Sent>>,
}

fn sign(realm: &[u8; 16], public: &[u8; 32]) -> ([u8; 32], [u8; 64]) {
    let secret = random_scalar();
    let verifying = (ED25519_BASEPOINT_POINT * secret).compress().to_bytes();
    let message = [
        &16u16.to_be_bytes()[..],
        realm,
        &32u16.to_be_bytes(),
        public,
    ]
    .concat();
    let nonce = random_scalar();
    let r = (ED25519_BASEPOINT_POINT * nonce).compress().to_bytes();
    let k = Scalar::from_bytes_mod_order_wide(&sha512(&[&r, &verifying, &message]));
    let s = nonce + k * secret;
    let mut signature = [0u8; 64];
    signature[..32].copy_from_slice(&r);
    signature[32..].copy_from_slice(s.as_bytes());
    (verifying, signature)
}

impl FakeRealms {
    pub(crate) fn register(secret: &[u8]) -> FakeRealms {
        let params = Params::new(
            Params::MIN_M_COST,
            Params::MIN_T_COST,
            Params::MIN_P_COST,
            Some(64),
        )
        .expect("params");
        let salt = labelled(&[&VERSION, &[]]);
        let mut hashed = [0u8; 64];
        Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
            .hash_password_into(PIN, &salt, &mut hashed)
            .expect("argon2");
        let (access, seed) = hashed.split_at(32);
        let (root, slope) = (random_scalar(), random_scalar());
        let point = RistrettoPoint::from_uniform_bytes(&sha512(&[access]));
        let output = sha512(&[
            b"Juicebox_OPRF_2023_1;",
            access,
            (point * root).compress().as_bytes(),
        ]);
        let digest = sha512(&[&output]);
        let commitment: [u8; 32] = digest[..32].try_into().expect("32 bytes");
        let unlock_key = &digest[32..];
        let (encryption, encryption_slope) = (random_scalar(), random_scalar());
        let mut key_mac =
            <Blake2sMac256 as blake2::digest::KeyInit>::new_from_slice(seed).expect("a key");
        Mac::update(
            &mut key_mac,
            &labelled(&[b"User Secret Encryption Key", encryption.as_bytes()]),
        );
        let key = key_mac.finalize().into_bytes();
        let mut padded = vec![secret.len() as u8];
        padded.extend_from_slice(secret);
        padded.resize(129, 0);
        let encrypted = ChaCha20Poly1305::new_from_slice(&key)
            .expect("a key")
            .encrypt(&[0u8; 12].into(), padded.as_slice())
            .expect("encryption");
        let shares = (1u8..=3)
            .map(|index| {
                let id = [index; 16];
                let x = Scalar::from(u64::from(index));
                let oprf = root + slope * x;
                let oprf_public = (RISTRETTO_BASEPOINT_POINT * oprf).compress().to_bytes();
                let (verifying, signature) = sign(&id, &oprf_public);
                let scalar_share = encryption + encryption_slope * x;
                Share {
                    id,
                    address: format!("https://realm-{index}.test/"),
                    token: format!("token-{index}"),
                    oprf,
                    oprf_public,
                    verifying,
                    signature,
                    tag: mac16(unlock_key, &[b"Unlock Key Tag", &id]),
                    scalar_share,
                    secret_commitment: mac16(
                        unlock_key,
                        &[
                            b"Encrypted User Secret Commitment",
                            &id,
                            scalar_share.as_bytes(),
                            &encrypted,
                        ],
                    ),
                }
            })
            .collect();
        FakeRealms {
            shares,
            commitment,
            encrypted,
            guesses_used: Mutex::new(0),
            requests: Mutex::new(Vec::new()),
        }
    }

    pub(crate) fn configuration_json(&self) -> String {
        let realms: Vec<String> = self
            .shares
            .iter()
            .rev()
            .map(|share| {
                let id: String = share.id.iter().map(|byte| format!("{byte:02x}")).collect();
                format!(
                    r#"{{"id":"{id}","address":"{}"}}"#,
                    share.address.trim_end_matches('/')
                )
            })
            .collect();
        format!(
            r#"{{"realms":[{}],"register_threshold":3,"recover_threshold":2,"pin_hashing_mode":"FastInsecure"}}"#,
            realms.join(",")
        )
    }

    pub(crate) fn tokens(&self) -> std::collections::HashMap<String, String> {
        self.shares
            .iter()
            .map(|share| {
                let id: String = share.id.iter().map(|byte| format!("{byte:02X}")).collect();
                (id, share.token.clone())
            })
            .collect()
    }

    fn field<'a>(body: &'a [u8], name: &str, length: usize) -> &'a [u8] {
        let at = body
            .windows(name.len())
            .position(|window| window == name.as_bytes())
            .expect("the field is present")
            + name.len();
        let header = if length < 24 { 1 } else { 2 };
        &body[at + header..at + header + length]
    }

    fn answer(&self, share: &Share, body: &[u8]) -> Vec<u8> {
        if body == b"\x68Recover1" {
            return Cbor::answer(
                "Recover1",
                "Ok",
                vec![("version", Cbor::Bytes(VERSION.to_vec()))],
            );
        }
        if body.windows(8).any(|window| window == b"Recover2") {
            let used = {
                let mut used = self.guesses_used.lock().expect("a lock");
                *used += 1;
                *used
            };
            let compressed =
                CompressedRistretto::from_slice(Self::field(body, "oprf_blinded_input", 32))
                    .expect("32 bytes");
            let input = compressed.decompress().expect("a point");
            let output = input * share.oprf;
            let nonce = random_scalar();
            let challenge = Scalar::from_bytes_mod_order_wide(&sha512(&[
                b"Juicebox_DLEQ_2023_1;",
                compressed.as_bytes(),
                &share.oprf_public,
                output.compress().as_bytes(),
                (RISTRETTO_BASEPOINT_POINT * nonce).compress().as_bytes(),
                (input * nonce).compress().as_bytes(),
            ]));
            return Cbor::answer(
                "Recover2",
                "Ok",
                vec![
                    (
                        "oprf_signed_public_key",
                        Cbor::Map(vec![
                            ("public_key", Cbor::Bytes(share.oprf_public.to_vec())),
                            ("verifying_key", Cbor::Bytes(share.verifying.to_vec())),
                            ("signature", Cbor::Bytes(share.signature.to_vec())),
                        ]),
                    ),
                    (
                        "oprf_blinded_result",
                        Cbor::Bytes(output.compress().to_bytes().to_vec()),
                    ),
                    (
                        "oprf_proof",
                        Cbor::Map(vec![
                            ("c", Cbor::Bytes(challenge.to_bytes().to_vec())),
                            (
                                "beta_z",
                                Cbor::Bytes((nonce + challenge * share.oprf).to_bytes().to_vec()),
                            ),
                        ]),
                    ),
                    (
                        "unlock_key_commitment",
                        Cbor::Bytes(self.commitment.to_vec()),
                    ),
                    ("num_guesses", Cbor::Unsigned(GUESSES)),
                    ("guess_count", Cbor::Unsigned(used)),
                ],
            );
        }
        if Self::field(body, "unlock_key_tag", 16) != share.tag.as_slice() {
            return Cbor::answer(
                "Recover3",
                "BadUnlockKeyTag",
                vec![("guesses_remaining", Cbor::Unsigned(1))],
            );
        }
        Cbor::answer(
            "Recover3",
            "Ok",
            vec![
                (
                    "encryption_key_scalar_share",
                    Cbor::Bytes(share.scalar_share.to_bytes().to_vec()),
                ),
                ("encrypted_secret", Cbor::Bytes(self.encrypted.clone())),
                (
                    "encrypted_secret_commitment",
                    Cbor::Bytes(share.secret_commitment.clone()),
                ),
            ],
        )
    }
}

impl Http for FakeRealms {
    async fn post(
        &self,
        url: String,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    ) -> Result<Response, String> {
        self.requests
            .lock()
            .expect("a lock")
            .push(Sent { url: url.clone() });
        let share = self
            .shares
            .iter()
            .find(|share| format!("{}req", share.address) == url)
            .ok_or_else(|| format!("unknown realm {url}"))?;
        let authorized = headers.iter().any(|(name, value)| {
            name == "Authorization" && *value == format!("Bearer {}", share.token)
        });
        let versioned = headers
            .iter()
            .any(|(name, value)| name == "X-Juicebox-Version" && value == PROTOCOL_VERSION);
        if !authorized || !versioned {
            return Ok(Response {
                status: 401,
                body: Vec::new(),
            });
        }
        Ok(Response {
            status: 200,
            body: self.answer(share, &body),
        })
    }
}
