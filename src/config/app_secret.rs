use super::reader::Reader;

pub const MIN_APP_SECRET_BYTES: usize = 32;

#[derive(Clone)]
pub struct AppSecret(String);

impl std::fmt::Debug for AppSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AppSecret(..)")
    }
}

impl AppSecret {
    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }
}

pub(super) fn parse_app_secret(reader: &mut Reader<'_>) -> AppSecret {
    let secret = reader.require(
        "APP_SECRET",
        "(a random value of at least 32 bytes that signs links in emails, e.g. `openssl rand -base64 48`)",
    );
    if !secret.is_empty() && secret.len() < MIN_APP_SECRET_BYTES {
        reader.problems.push(format!(
            "APP_SECRET must be at least {MIN_APP_SECRET_BYTES} bytes (got {})",
            secret.len()
        ));
    }
    AppSecret(secret)
}
