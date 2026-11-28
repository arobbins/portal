use std::collections::BTreeMap;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ring::rand::SystemRandom;
use ring::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair};
use serde_cbor_2::Value as Cbor;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;
use webauthn_rs::prelude::{PublicKeyCredential, RegisterPublicKeyCredential};

const PRESENT_AND_VERIFIED: u8 = 0x05;
const WITH_NEW_CREDENTIAL: u8 = 0x40;
const COSE_EC2: i128 = 2;
const COSE_ES256: i128 = -7;
const COSE_P256: i128 = 1;

pub struct Authenticator {
    key: EcdsaKeyPair,
    credential_id: Vec<u8>,
    random: SystemRandom,
}

impl Authenticator {
    pub fn new() -> Self {
        let random = SystemRandom::new();
        let document = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &random)
            .expect("a P-256 key can be generated");
        let key =
            EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, document.as_ref(), &random)
                .expect("the generated key loads");
        Self {
            key,
            credential_id: Uuid::new_v4().as_bytes().to_vec(),
            random,
        }
    }

    pub fn create(&self, started: &Value) -> RegisterPublicKeyCredential {
        let options = &started["options"]["publicKey"];
        let client_data = client_data("webauthn.create", options, started);
        let mut authenticator_data = self.data(options["rp"]["id"].as_str(), WITH_NEW_CREDENTIAL);
        authenticator_data.extend([0u8; 16]);
        authenticator_data.extend((self.credential_id.len() as u16).to_be_bytes());
        authenticator_data.extend(&self.credential_id);
        authenticator_data.extend(self.cose_key());
        let attestation = cbor(BTreeMap::from([
            (text("fmt"), text("none")),
            (text("attStmt"), Cbor::Map(BTreeMap::new())),
            (text("authData"), Cbor::Bytes(authenticator_data)),
        ]));

        serde_json::from_value(json!({
            "id": encode(&self.credential_id),
            "rawId": encode(&self.credential_id),
            "type": "public-key",
            "response": {
                "attestationObject": encode(&attestation),
                "clientDataJSON": encode(&client_data),
            },
            "extensions": {}
        }))
        .unwrap()
    }

    pub fn assert(&self, started: &Value, user_handle: Uuid) -> PublicKeyCredential {
        let options = &started["options"]["publicKey"];
        let client_data = client_data("webauthn.get", options, started);
        let authenticator_data = self.data(options["rpId"].as_str(), 0);
        let mut signed = authenticator_data.clone();
        signed.extend(Sha256::digest(&client_data));
        let signature = self.key.sign(&self.random, &signed).expect("signing works");

        serde_json::from_value(json!({
            "id": encode(&self.credential_id),
            "rawId": encode(&self.credential_id),
            "type": "public-key",
            "response": {
                "authenticatorData": encode(&authenticator_data),
                "clientDataJSON": encode(&client_data),
                "signature": encode(signature.as_ref()),
                "userHandle": encode(user_handle.as_bytes()),
            },
            "extensions": {}
        }))
        .unwrap()
    }

    fn data(&self, relying_party: Option<&str>, extra_flags: u8) -> Vec<u8> {
        let relying_party = relying_party.expect("the options name the relying party");
        let mut data = Sha256::digest(relying_party).to_vec();
        data.push(PRESENT_AND_VERIFIED | extra_flags);
        data.extend(0u32.to_be_bytes());
        data
    }

    fn cose_key(&self) -> Vec<u8> {
        let point = self.key.public_key().as_ref();
        let (x, y) = point[1..].split_at(32);
        cbor(BTreeMap::from([
            (Cbor::Integer(1), Cbor::Integer(COSE_EC2)),
            (Cbor::Integer(3), Cbor::Integer(COSE_ES256)),
            (Cbor::Integer(-1), Cbor::Integer(COSE_P256)),
            (Cbor::Integer(-2), Cbor::Bytes(x.to_vec())),
            (Cbor::Integer(-3), Cbor::Bytes(y.to_vec())),
        ]))
    }
}

fn client_data(kind: &str, options: &Value, started: &Value) -> Vec<u8> {
    json!({
        "type": kind,
        "challenge": options["challenge"],
        "origin": started["origin"],
        "crossOrigin": false,
    })
    .to_string()
    .into_bytes()
}

fn text(value: &str) -> Cbor {
    Cbor::Text(value.to_string())
}

fn cbor(map: BTreeMap<Cbor, Cbor>) -> Vec<u8> {
    serde_cbor_2::to_vec(&Cbor::Map(map)).expect("a CBOR map serializes")
}

fn encode(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}
