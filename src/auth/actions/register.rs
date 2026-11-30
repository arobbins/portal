use std::net::IpAddr;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{EMAIL_FIELD, invalid_email};
use crate::action::{ActionProblem, Outcome, ProblemSpec, TooManyAttempts, fail};
use crate::auth::emails::account_exists_email;
use crate::auth::handoff::Handoff;
use crate::auth::links::send_verification_link_for;
use crate::email::parse_email;
use crate::env::{App, Env};
use crate::jobs::{Job, JobError, enqueue};
use crate::mail::SendEmail;
use crate::routes::LOGIN_PATH;
use crate::terms::actions::{TermsAgreement, record_agreement};
use crate::time_zone::Zone;
use crate::user::events::{AccountEventKind, EventSource, record_event};
use crate::user::model::{AccountStatus, User};
use crate::user::name::{MAX_NAME_LENGTH, NameProblem, check_name};
use crate::user::queries::{
    NewUser, query_get_user_by_email, query_insert_user, query_update_user_time_zone,
};

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(description = "Start creating an account; a confirmation link is emailed.")]
pub struct Register {
    #[schemars(description = "Display name.", length(max = MAX_NAME_LENGTH))]
    pub name: String,
    #[schemars(description = "Email address to sign in with.")]
    pub email: String,
    #[serde(default)]
    #[schemars(
        description = "The browser's IANA time zone, e.g. Europe/London; unknown zones are ignored."
    )]
    pub time_zone: Option<String>,
    #[serde(default)]
    #[schemars(
        description = "A Stripe price id chosen on the Pricing page; after setting a password the new account goes straight on to Checkout for it."
    )]
    pub price: Option<String>,
    #[serde(default)]
    #[schemars(
        description = "An app's pending sign-in request (oar_…); after setting a password the new account goes on to approve it."
    )]
    pub authorize: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegisterProblem {
    MissingDetails,
    Name(NameProblem),
    InvalidEmail,
    TooManyAttempts,
}

impl RegisterProblem {
    pub fn invalid_name(self) -> bool {
        matches!(self, Self::MissingDetails | Self::Name(_))
    }

    pub fn invalid_email(self) -> bool {
        matches!(self, Self::MissingDetails | Self::InvalidEmail)
    }
}

impl ActionProblem for RegisterProblem {
    fn spec(self) -> ProblemSpec {
        match self {
            Self::MissingDetails => {
                ProblemSpec::new("details_missing", "Please enter your name and email.")
            }
            Self::Name(problem) => problem.spec(),
            Self::InvalidEmail => invalid_email(EMAIL_FIELD),
            Self::TooManyAttempts => TooManyAttempts.spec(),
        }
    }
}

pub async fn register(env: &Env<'_>, input: &Register) -> Outcome<(), RegisterProblem> {
    if !env.limits().allow_email_request(env.ip).await? {
        return fail(RegisterProblem::TooManyAttempts);
    }
    let (name, email) = match valid_details(input) {
        Ok(details) => details,
        Err(problem) => return fail(problem),
    };
    if !env.limits().allow_email_to(&email).await? {
        tracing::warn!("registration email skipped: too many emails to this address");
        return Ok(Ok(()));
    }

    let job = RegistrationJob {
        name: name.to_string(),
        email,
        time_zone: known_zone(input).map(|zone| zone.name().to_string()),
        handoff: Handoff::chosen(input.price.as_deref(), input.authorize.as_deref()),
        ip: env.ip,
        terms: Some(TermsAgreement::current(env)),
    };
    enqueue(&job, env.db()).await?;
    Ok(Ok(()))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegistrationJob {
    pub name: String,
    pub email: String,
    pub time_zone: Option<String>,
    #[serde(with = "crate::auth::handoff::as_payload")]
    pub handoff: Option<Handoff>,
    pub ip: Option<IpAddr>,
    #[serde(default)]
    pub terms: Option<TermsAgreement>,
}

impl Job for RegistrationJob {
    const KIND: &'static str = "send_registration";

    async fn run(self, app: &App) -> Result<(), JobError> {
        let env = app.env(self.ip);
        let handoff = self.handoff.as_ref();
        match query_get_user_by_email(&self.email, &app.db).await? {
            Some(user) => remind_existing_user(&env, &user, handoff).await?,
            None => {
                let account = NewAccount {
                    name: &self.name,
                    email: &self.email,
                    time_zone: self.time_zone.as_deref().and_then(Zone::parse),
                    terms: self.terms.as_ref(),
                };
                start_new_account(&env, &account, handoff).await?
            }
        }
        Ok(())
    }
}

fn valid_details(input: &Register) -> Result<(&str, String), RegisterProblem> {
    if input.name.trim().is_empty() || input.email.trim().is_empty() {
        return Err(RegisterProblem::MissingDetails);
    }
    let name = check_name(&input.name).map_err(RegisterProblem::Name)?;
    let email = parse_email(&input.email).ok_or(RegisterProblem::InvalidEmail)?;
    Ok((name, email))
}

fn known_zone(input: &Register) -> Option<Zone> {
    input.time_zone.as_deref().and_then(Zone::parse)
}

async fn remind_existing_user(
    env: &Env<'_>,
    user: &User,
    handoff: Option<&Handoff>,
) -> Result<(), sqlx::Error> {
    match user.status() {
        AccountStatus::Active { .. } => {
            let email = account_exists_email(&user.email, &env.app.url(LOGIN_PATH));
            enqueue(&SendEmail(email), env.db()).await
        }
        AccountStatus::AwaitingPassword => {
            send_verification_link_for(env.app, user.id, &user.email, handoff).await
        }
        AccountStatus::Disabled { .. } => Ok(()),
    }
}

struct NewAccount<'a> {
    name: &'a str,
    email: &'a str,
    time_zone: Option<Zone>,
    terms: Option<&'a TermsAgreement>,
}

async fn start_new_account(
    env: &Env<'_>,
    account: &NewAccount<'_>,
    handoff: Option<&Handoff>,
) -> topcoat::Result<()> {
    let mut tx = env.db().begin().await?;
    let new_user = NewUser {
        name: account.name,
        email: account.email,
    };
    let Some(user_id) = query_insert_user(&new_user, &mut *tx).await? else {
        return Ok(());
    };
    if let Some(zone) = &account.time_zone {
        query_update_user_time_zone(user_id, zone.name(), &mut *tx).await?;
    }
    if let Some(terms) = account.terms {
        record_agreement(env, user_id, terms, &mut tx).await?;
    }
    let source = EventSource::browser(user_id);
    record_event(
        env,
        &source,
        AccountEventKind::AccountCreated,
        json!({}),
        &mut *tx,
    )
    .await?;
    tx.commit().await?;

    Ok(send_verification_link_for(env.app, user_id, account.email, handoff).await?)
}

#[cfg(test)]
pub async fn finish_registrations(app: &App) {
    let payloads = sqlx::query_scalar!(
        "DELETE FROM jobs WHERE kind = $1 RETURNING payload",
        RegistrationJob::KIND
    )
    .fetch_all(&app.db)
    .await
    .unwrap();
    for payload in payloads {
        let job: RegistrationJob = serde_json::from_value(payload).unwrap();
        job.run(app).await.unwrap();
    }
}

#[cfg(test)]
mod tests;
