mod authenticator;

use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::json;
use tower_sessions::{MemoryStore, Session};
use uuid::Uuid;
use webauthn_rs::prelude::PublicKeyCredential;

pub use authenticator::Authenticator;

pub fn session() -> Session {
    Session::new(None, Arc::new(MemoryStore::default()), None)
}

pub fn a_credential() -> PublicKeyCredential {
    credential_naming(None)
}

pub fn credential_naming(user_handle: Option<Uuid>) -> PublicKeyCredential {
    let user_handle = user_handle.map(|handle| URL_SAFE_NO_PAD.encode(handle.as_bytes()));
    serde_json::from_value(json!({
        "id": "AAAA",
        "rawId": "AAAA",
        "type": "public-key",
        "response": {
            "authenticatorData": "AAAA",
            "clientDataJSON": "AAAA",
            "signature": "AAAA",
            "userHandle": user_handle
        },
        "extensions": {}
    }))
    .unwrap()
}
