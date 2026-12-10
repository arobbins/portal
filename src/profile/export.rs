use time::OffsetDateTime;

use crate::data_export::{Dataset, maybe_utc, utc, yes_no};
use crate::deliverability::actions::email_delivery_of;
use crate::deliverability::model::EmailDelivery;
use crate::env::Env;
use crate::user::model::User;
use crate::user::queries::query_get_user_created_at;

pub async fn profile_export(env: &Env<'_>, user: &User) -> Result<Dataset, sqlx::Error> {
    let created_at = query_get_user_created_at(user.id, env.db()).await?;
    let delivery = email_delivery_of(env, user.id).await?;
    let (reason, since) = undeliverable(delivery);
    Ok(Dataset {
        file: "profile.csv",
        about: "Your account: who you are and how we reach you.",
        tables: &["users", "email_deliverability"],
        columns: &[
            "id",
            "name",
            "email",
            "time_zone",
            "created_at",
            "email_confirmed_at",
            "email_undeliverable",
            "email_undeliverable_reason",
            "email_undeliverable_since",
        ],
        rows: vec![vec![
            user.public_id.clone(),
            user.name.clone(),
            user.email.clone(),
            user.time_zone.clone().unwrap_or_default(),
            utc(created_at),
            maybe_utc(user.verified_at),
            yes_no(!delivery.receives_optional_email()),
            reason.to_string(),
            maybe_utc(since),
        ]],
    })
}

fn undeliverable(delivery: EmailDelivery) -> (&'static str, Option<OffsetDateTime>) {
    match delivery {
        EmailDelivery::Ok => ("", None),
        EmailDelivery::Bouncing { since } => ("bouncing", Some(since)),
        EmailDelivery::ReportedAsSpam { since } => ("reported_as_spam", Some(since)),
    }
}
