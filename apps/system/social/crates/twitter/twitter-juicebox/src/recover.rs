use std::future::Future;

use argon2::{Algorithm, Argon2, Params, Version};
use curve25519_dalek::ristretto::RistrettoPoint;
use curve25519_dalek::scalar::Scalar;
use futures_util::future::join_all;
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

use crate::cbor::{self, Cbor};
use crate::config::{Configuration, Realm};
use crate::error::{Error, Result};
use crate::math;
use crate::noise::Handshake;

pub const PROTOCOL_VERSION: &str = "0.3.7";
const VERSION_HEADER: &str = "X-Juicebox-Version";
const REQUEST_PATH: &str = "req";
const STANDARD_MEMORY_KIB: u32 = 16 * 1024;
const STANDARD_PASSES: u32 = 32;
const STANDARD_LANES: u32 = 1;
const VERSION_LENGTH: usize = 16;
const ENCRYPTED_SECRET_LENGTH: usize = 145;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

pub trait Http: Sync {
    fn post(
        &self,
        url: String,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    ) -> impl Future<Output = std::result::Result<Response, String>> + Send;
}

enum Step {
    Recover1,
    Recover2 { version: Vec<u8>, input: Vec<u8> },
    Recover3 { version: Vec<u8>, tag: [u8; 16] },
}

impl Step {
    fn cbor(&self) -> Cbor {
        match self {
            Step::Recover1 => Cbor::text("Recover1"),
            Step::Recover2 { version, input } => Cbor::variant(
                "Recover2",
                Cbor::record([
                    ("version", Cbor::bytes(version.clone())),
                    ("oprf_blinded_input", Cbor::bytes(input.clone())),
                ]),
            ),
            Step::Recover3 { version, tag } => Cbor::variant(
                "Recover3",
                Cbor::record([
                    ("version", Cbor::bytes(version.clone())),
                    ("unlock_key_tag", Cbor::bytes(tag.to_vec())),
                ]),
            ),
        }
    }

    fn forward_secret(&self) -> bool {
        !matches!(self, Step::Recover1)
    }
}

fn headers(realm: &Realm, software: bool) -> Vec<(String, String)> {
    let mut headers = vec![
        (VERSION_HEADER.to_owned(), PROTOCOL_VERSION.to_owned()),
        (
            "User-Agent".to_owned(),
            format!("JuiceboxSdk-Rust/{PROTOCOL_VERSION}"),
        ),
        (
            "Content-Type".to_owned(),
            "application/octet-stream".to_owned(),
        ),
    ];
    if software {
        headers.push((
            "Authorization".to_owned(),
            format!("Bearer {}", realm.token),
        ));
    }
    headers
}

fn status_error(status: u16) -> Error {
    match status {
        401 => Error::InvalidAuth,
        426 => Error::UpgradeRequired,
        429 => Error::RateLimited,
        _ => Error::Unreachable(format!("HTTP {status}")),
    }
}

async fn post(http: &impl Http, realm: &Realm, body: Vec<u8>, software: bool) -> Result<Vec<u8>> {
    let response = http
        .post(
            format!("{}{REQUEST_PATH}", realm.address),
            headers(realm, software),
            body,
        )
        .await
        .map_err(Error::Unreachable)?;
    if !(200..300).contains(&response.status) {
        return Err(status_error(response.status));
    }
    Ok(response.body)
}

fn client_request(realm: &Realm, session: u32, handshake_only: bool, encrypted: Cbor) -> Vec<u8> {
    cbor::encode(&Cbor::record([
        ("realm", Cbor::bytes(realm.id.to_vec())),
        ("auth_token", Cbor::Text(realm.token.clone())),
        ("session_id", Cbor::Unsigned(u64::from(session))),
        (
            "kind",
            Cbor::text(if handshake_only {
                "HandshakeOnly"
            } else {
                "SecretsRequest"
            }),
        ),
        ("encrypted", encrypted),
    ]))
}

fn noise_response(body: &[u8]) -> Result<Cbor> {
    let response = cbor::decode(body)?;
    match response.variant_name() {
        Some("Ok") => response
            .variant_value()
            .cloned()
            .ok_or(Error::Malformed("empty realm response")),
        Some("Unavailable") => Err(Error::Unreachable("the realm is unavailable".to_owned())),
        Some("InvalidAuth") => Err(Error::InvalidAuth),
        Some("RateLimitExceeded") => Err(Error::RateLimited),
        _ => Err(Error::Malformed("the realm refused the session")),
    }
}

fn unpad(payload: &[u8]) -> Result<Cbor> {
    let padded = cbor::decode(payload)?;
    let length = padded
        .field("unpadded_length")
        .and_then(Cbor::as_unsigned)
        .ok_or(Error::Malformed("padded response without a length"))?;
    let bytes = padded
        .field("padded_bytes")
        .and_then(|bytes| bytes.array_of_bytes(bytes.as_bytes().map_or(0, <[u8]>::len)))
        .ok_or(Error::Malformed("padded response without bytes"))?;
    let length = usize::try_from(length).map_err(|_| Error::Malformed("padded length"))?;
    cbor::decode(
        bytes
            .get(..length)
            .ok_or(Error::Malformed("padded length exceeds the bytes"))?,
    )
}

async fn hardware(
    http: &impl Http,
    realm: &Realm,
    public: &[u8; 32],
    request: &[u8],
    forward_secret: bool,
) -> Result<Cbor> {
    let session: u32 = rand::random();
    let payload: &[u8] = if forward_secret { &[] } else { request };
    let (handshake, opening) = Handshake::start(public, payload)?;
    let encrypted = Cbor::variant(
        "Handshake",
        Cbor::record([(
            "handshake",
            Cbor::record([
                (
                    "client_ephemeral_public",
                    Cbor::bytes(opening.ephemeral_public.to_vec()),
                ),
                ("payload_ciphertext", Cbor::bytes(opening.ciphertext)),
            ]),
        )]),
    );
    let body = post(
        http,
        realm,
        client_request(realm, session, forward_secret, encrypted),
        false,
    )
    .await?;
    let response = noise_response(&body)?;
    let Some("Handshake") = response.variant_name() else {
        return Err(Error::Malformed("expected a noise handshake"));
    };
    let answer = response
        .variant_value()
        .and_then(|value| value.field("handshake"))
        .ok_or(Error::Malformed("noise handshake without a reply"))?;
    let server_ephemeral = answer
        .field("server_ephemeral_public")
        .and_then(Cbor::as_bytes)
        .ok_or(Error::Malformed("noise reply without a key"))?;
    let ciphertext = answer
        .field("payload_ciphertext")
        .and_then(Cbor::as_bytes)
        .ok_or(Error::Malformed("noise reply without a payload"))?;
    let (mut transport, reply) = handshake.finish(server_ephemeral, ciphertext)?;
    if !forward_secret {
        return unpad(&reply);
    }
    if !reply.is_empty() {
        return Err(Error::Malformed("handshake-only reply carried a payload"));
    }
    let encrypted = Cbor::variant(
        "Transport",
        Cbor::record([("ciphertext", Cbor::bytes(transport.encrypt(request)?))]),
    );
    let body = post(
        http,
        realm,
        client_request(realm, session, false, encrypted),
        false,
    )
    .await?;
    let response = noise_response(&body)?;
    let Some("Transport") = response.variant_name() else {
        return Err(Error::Malformed("expected a noise transport reply"));
    };
    let ciphertext = response
        .variant_value()
        .and_then(|value| value.field("ciphertext"))
        .and_then(Cbor::as_bytes)
        .ok_or(Error::Malformed("transport reply without a payload"))?;
    unpad(&transport.decrypt(ciphertext)?)
}

async fn request(http: &impl Http, realm: &Realm, step: &Step) -> Result<Cbor> {
    let body = cbor::encode(&step.cbor());
    match &realm.public_key {
        Some(public) => hardware(http, realm, public, &body, step.forward_secret()).await,
        None => cbor::decode(&post(http, realm, body, true).await?),
    }
}

fn answer<'a>(response: &'a Cbor, name: &str) -> Result<(&'a str, Option<&'a Cbor>)> {
    if response.variant_name() != Some(name) {
        return Err(Error::Malformed("unexpected realm answer"));
    }
    let inner = response
        .variant_value()
        .ok_or(Error::Malformed("empty realm answer"))?;
    let kind = inner
        .variant_name()
        .ok_or(Error::Malformed("unnamed realm answer"))?;
    Ok((kind, inner.variant_value()))
}

fn bytes_field<const N: usize>(value: &Cbor, name: &str) -> Result<[u8; N]> {
    value
        .field(name)
        .and_then(|field| field.array_of_bytes(N))
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or(Error::Malformed("missing realm field"))
}

fn threshold<T>(results: Vec<Result<T>>, needed: usize) -> Result<Vec<T>> {
    let mut oks = Vec::new();
    let mut errors = Vec::new();
    for result in results {
        match result {
            Ok(ok) => oks.push(ok),
            Err(error) => errors.push(error),
        }
    }
    if oks.len() >= needed {
        return Ok(oks);
    }
    Err(errors
        .into_iter()
        .min_by_key(Error::rank)
        .unwrap_or(Error::Malformed("too few realms answered")))
}

struct HashedPin {
    access_key: Zeroizing<[u8; 32]>,
    seed: Zeroizing<[u8; 32]>,
}

fn hash_pin(pin: &[u8], version: &[u8], fast: bool) -> Result<HashedPin> {
    let params = if fast {
        Params::new(
            Params::MIN_M_COST,
            Params::MIN_T_COST,
            Params::MIN_P_COST,
            Some(64),
        )
    } else {
        Params::new(
            STANDARD_MEMORY_KIB,
            STANDARD_PASSES,
            STANDARD_LANES,
            Some(64),
        )
    }
    .map_err(|_| Error::Crypto("bad pin hashing parameters"))?;
    let salt = [&math::be4(version.len())[..], version, &math::be4(0)].concat();
    let mut hashed = Zeroizing::new([0u8; 64]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(pin, &salt, &mut hashed[..])
        .map_err(|_| Error::Crypto("pin hashing failed"))?;
    let mut access_key = Zeroizing::new([0u8; 32]);
    let mut seed = Zeroizing::new([0u8; 32]);
    access_key.copy_from_slice(&hashed[..32]);
    seed.copy_from_slice(&hashed[32..]);
    Ok(HashedPin { access_key, seed })
}

struct Evaluated {
    index: u32,
    output: RistrettoPoint,
    commitment: [u8; 32],
    guesses: u16,
}

struct Unlocked {
    index: u32,
    share: Scalar,
    encrypted: Vec<u8>,
}

fn combine<T: Copy + std::ops::Mul<Scalar, Output = T> + std::iter::Sum>(
    shares: &[(u32, T)],
) -> Result<T> {
    let indices: Vec<u32> = shares.iter().map(|(index, _)| *index).collect();
    shares
        .iter()
        .enumerate()
        .map(|(position, (_, secret))| {
            math::lagrange_at_zero(&indices, position)
                .map(|coefficient| *secret * coefficient)
                .ok_or(Error::Malformed("duplicate shares"))
        })
        .sum()
}

pub async fn recover(
    http: &impl Http,
    configuration: &Configuration,
    pin: &[u8],
) -> Result<Zeroizing<Vec<u8>>> {
    let needed = configuration.recover_threshold;
    let first = join_all(configuration.realms.iter().map(|realm| async move {
        let response = request(http, realm, &Step::Recover1).await?;
        match answer(&response, "Recover1")? {
            ("Ok", Some(ok)) => Ok((realm, bytes_field::<VERSION_LENGTH>(ok, "version")?)),
            ("NotRegistered", _) => Err(Error::NotRegistered),
            ("NoGuesses", _) => Err(Error::WrongPin {
                guesses_remaining: 0,
            }),
            _ => Err(Error::Malformed("unexpected recover1 answer")),
        }
    }))
    .await;
    let registered = threshold(first, needed)?;
    let version = registered[0].1;
    let realms: Vec<&Realm> = registered
        .iter()
        .filter(|(_, known)| *known == version)
        .map(|(realm, _)| *realm)
        .collect();
    if realms.len() < needed {
        return Err(Error::NotRegistered);
    }
    let HashedPin { access_key, seed } = hash_pin(pin, &version, configuration.fast_pin_hashing)?;
    let blinded = math::oprf_start(&access_key[..]);
    let blinded_input = (&blinded.point, &blinded.input);
    let second = join_all(realms.iter().map(|realm| {
        let step = Step::Recover2 {
            version: version.to_vec(),
            input: blinded.input.as_bytes().to_vec(),
        };
        async move {
            let response = request(http, realm, &step).await?;
            let ok = match answer(&response, "Recover2")? {
                ("Ok", Some(ok)) => ok,
                ("NotRegistered", _) => return Err(Error::NotRegistered),
                ("NoGuesses", _) => {
                    return Err(Error::WrongPin {
                        guesses_remaining: 0,
                    });
                }
                _ => return Err(Error::Malformed("unexpected recover2 answer")),
            };
            let signed = ok
                .field("oprf_signed_public_key")
                .ok_or(Error::Malformed("missing oprf key"))?;
            let public: [u8; 32] = bytes_field(signed, "public_key")?;
            let verifying: [u8; 32] = bytes_field(signed, "verifying_key")?;
            let signature: [u8; 64] = bytes_field(signed, "signature")?;
            math::ed25519_verify(
                &verifying,
                &math::signed_key_message(&realm.id, &public),
                &signature,
            )?;
            let output_bytes: [u8; 32] = bytes_field(ok, "oprf_blinded_result")?;
            let proof = ok
                .field("oprf_proof")
                .ok_or(Error::Malformed("missing oprf proof"))?;
            let challenge = math::scalar(&bytes_field::<32>(proof, "c")?)?;
            let response_scalar = math::scalar(&bytes_field::<32>(proof, "beta_z")?)?;
            let public = math::point(&public)?;
            let output = math::point(&output_bytes)?;
            math::dleq_verify(
                blinded_input,
                (&public.0, &public.1),
                (&output.0, &output.1),
                &challenge,
                &response_scalar,
            )?;
            let total = ok
                .field("num_guesses")
                .and_then(Cbor::as_unsigned)
                .unwrap_or(0);
            let used = ok
                .field("guess_count")
                .and_then(Cbor::as_unsigned)
                .unwrap_or(0);
            Ok(Evaluated {
                index: configuration
                    .share_index(&realm.id)
                    .ok_or(Error::Malformed("unknown realm"))?,
                output: output.0,
                commitment: bytes_field(ok, "unlock_key_commitment")?,
                guesses: u16::try_from(total.saturating_sub(used)).unwrap_or(u16::MAX),
            })
        }
    }))
    .await;
    let evaluated = threshold(second, needed)?;
    let commitment = evaluated[0].commitment;
    let agreeing: Vec<&Evaluated> = evaluated
        .iter()
        .filter(|evaluation| evaluation.commitment == commitment)
        .collect();
    if agreeing.len() < needed {
        return Err(Error::Malformed("realms disagree on the registration"));
    }
    let shares: Vec<(u32, RistrettoPoint)> = agreeing
        .iter()
        .map(|evaluation| (evaluation.index, evaluation.output))
        .collect();
    let output = math::oprf_finalize(&access_key[..], &blinded.factor, &combine(&shares)?);
    let (unlock_key, ours) = math::unlock_key_and_commitment(&output);
    if !bool::from(ours.ct_eq(&commitment)) {
        let guesses_remaining = agreeing
            .iter()
            .map(|evaluation| evaluation.guesses)
            .min()
            .unwrap_or(0);
        return Err(Error::WrongPin { guesses_remaining });
    }
    let third = join_all(realms.iter().map(|realm| {
        let step = Step::Recover3 {
            version: version.to_vec(),
            tag: math::unlock_key_tag(&unlock_key, &realm.id),
        };
        let unlock_key = &unlock_key;
        async move {
            let response = request(http, realm, &step).await?;
            let ok = match answer(&response, "Recover3")? {
                ("Ok", Some(ok)) => ok,
                ("BadUnlockKeyTag", detail) => {
                    let guesses_remaining = detail
                        .and_then(|detail| detail.field("guesses_remaining"))
                        .and_then(Cbor::as_unsigned)
                        .and_then(|guesses| u16::try_from(guesses).ok())
                        .unwrap_or(0);
                    return Err(Error::WrongPin { guesses_remaining });
                }
                ("NotRegistered", _) => return Err(Error::NotRegistered),
                ("NoGuesses", _) => {
                    return Err(Error::WrongPin {
                        guesses_remaining: 0,
                    });
                }
                _ => return Err(Error::Malformed("unexpected recover3 answer")),
            };
            let share_bytes: [u8; 32] = bytes_field(ok, "encryption_key_scalar_share")?;
            let encrypted: [u8; ENCRYPTED_SECRET_LENGTH] = bytes_field(ok, "encrypted_secret")?;
            let commitment: [u8; 16] = bytes_field(ok, "encrypted_secret_commitment")?;
            let ours = math::secret_commitment(unlock_key, &realm.id, &share_bytes, &encrypted);
            if !bool::from(ours.ct_eq(&commitment)) {
                return Err(Error::Crypto("a realm returned an inconsistent share"));
            }
            Ok(Unlocked {
                index: configuration
                    .share_index(&realm.id)
                    .ok_or(Error::Malformed("unknown realm"))?,
                share: math::scalar(&share_bytes)?,
                encrypted: encrypted.to_vec(),
            })
        }
    }))
    .await;
    let unlocked = threshold(third, needed)?;
    let encrypted = unlocked[0].encrypted.clone();
    let shares: Vec<(u32, Scalar)> = unlocked
        .iter()
        .filter(|share| share.encrypted == encrypted)
        .map(|share| (share.index, share.share))
        .collect();
    if shares.len() < needed {
        return Err(Error::Malformed("realms disagree on the secret"));
    }
    let scalar = combine(&shares)?;
    let key = math::encryption_key(&seed, &scalar);
    math::decrypt_secret(&key, &encrypted)
}
