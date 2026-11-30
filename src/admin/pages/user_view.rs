use crate::admin::queries::{ListedStatus, UserListing};
use crate::components::tone::Tone;
use crate::terms::record::TermsRecord;
use crate::time_zone::Zone;
use crate::user::model::{AccountStatus, Role, User};

pub(super) fn status_label(status: ListedStatus) -> (&'static str, Tone) {
    match status {
        ListedStatus::Active => ("Active", Tone::Success),
        ListedStatus::AwaitingPassword => ("Awaiting password", Tone::Warning),
        ListedStatus::Disabled => ("Disabled", Tone::Error),
    }
}

pub(super) fn listed_status(user: &User) -> ListedStatus {
    match user.status() {
        AccountStatus::Active { .. } => ListedStatus::Active,
        AccountStatus::AwaitingPassword => ListedStatus::AwaitingPassword,
        AccountStatus::Disabled { .. } => ListedStatus::Disabled,
    }
}

pub(super) fn terms_line(record: Option<&TermsRecord>, zone: &Zone) -> String {
    match record {
        Some(record) => format!(
            "Terms: {} {} on {}",
            record.kind.verb(),
            record.version().name(),
            zone.date(record.recorded_at)
        ),
        None => "Terms: no record".to_string(),
    }
}

pub(super) fn role_label(role: Role) -> &'static str {
    match role {
        Role::Admin => "Admin",
        Role::Subscriber => "Subscriber",
    }
}

pub(super) struct UserRow {
    pub id: String,
    pub name: String,
    pub email: String,
    pub status: (&'static str, Tone),
    pub role: &'static str,
    pub joined: String,
    pub last_active: String,
}

impl UserRow {
    pub fn of(user: &UserListing, zone: &Zone) -> Self {
        Self {
            id: user.public_id.clone(),
            name: user.name.clone(),
            email: user.email.clone(),
            status: status_label(user.status),
            role: role_label(user.role),
            joined: zone.date(user.created_at),
            last_active: user
                .last_active_at
                .map_or_else(|| "Not signed in".to_string(), |at| zone.date(at)),
        }
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;
    use crate::terms::record::TermsRecordKind;
    use crate::terms::version::CURRENT_TERMS;

    #[test]
    fn the_terms_line_never_calls_being_shown_agreeing() {
        let record = |kind| TermsRecord {
            version: CURRENT_TERMS.date(),
            kind,
            recorded_at: datetime!(2026-11-29 10:00 UTC),
        };
        let utc = Zone::utc();

        assert_eq!(
            terms_line(Some(&record(TermsRecordKind::Agreed)), &utc),
            "Terms: agreed to 2026-11-29 on Nov 29, 2026"
        );
        assert_eq!(
            terms_line(Some(&record(TermsRecordKind::Shown)), &utc),
            "Terms: shown 2026-11-29 on Nov 29, 2026"
        );
        assert_eq!(terms_line(None, &utc), "Terms: no record");
    }
}
