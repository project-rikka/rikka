use rikka_proton_vpn::{KeyPair, X25519PublicKey, X25519SecretKey};

const ALICE_SECRET: &str = "dwdtCnMYpX08FsFyUbJmRd9ML4frwJkqsXf7pR25LCo=";
const ALICE_PUBLIC: &str = "hSDwCYkwp1R0i33ctD73Wg2/Og0mOBr066SpjqqbTmo=";

#[test]
fn x25519_rfc_vector_and_base64() {
    let secret = X25519SecretKey::from_base64(ALICE_SECRET).unwrap();
    assert_eq!(secret.public_key().to_base64(), ALICE_PUBLIC);

    let public = X25519PublicKey::from_base64(ALICE_PUBLIC).unwrap();
    assert_eq!(
        public.fingerprint(),
        "bRtYIAIm5YN0OIqo7TkehSfX76EBXtSnyMbB3fYUaOvSysLNUsy7EEvlXGBgQDJbq7S97f/Jyt9PU/8RJQwKIQ=="
    );
    let encoded = serde_json::to_string(&public).unwrap();
    assert_eq!(encoded, format!("\"{ALICE_PUBLIC}\""));
    assert_eq!(
        serde_json::from_str::<X25519PublicKey>(&encoded).unwrap(),
        public
    );
    assert!(serde_json::from_str::<X25519PublicKey>("\"AAAA\"").is_err());
}

#[test]
fn debug_output_redacts_secret_keys() {
    let secret = X25519SecretKey::from_base64(ALICE_SECRET).unwrap();
    assert!(!format!("{secret:?}").contains("dwdtCnMY"));

    let pair = KeyPair::generate();
    assert!(!format!("{pair:?}").contains(&pair.seed_base64()));
}
