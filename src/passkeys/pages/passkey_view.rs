use crate::passkeys::queries::Passkey;
use crate::time_zone::Zone;

pub(super) struct PasskeyRow {
    pub id: String,
    pub name: String,
    pub synced: bool,
    pub summary: String,
}

impl PasskeyRow {
    pub fn from_passkey(passkey: &Passkey, zone: &Zone) -> Self {
        let last_used = zone.last_used(passkey.last_used_at);

        Self {
            id: passkey.public_id.clone(),
            name: passkey.name.clone(),
            synced: passkey.backed_up,
            summary: format!("Added {} · {last_used}", zone.date(passkey.created_at)),
        }
    }
}
