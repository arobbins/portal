use std::convert::Infallible;

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;
use sqlx::PgConnection;
use topcoat::router::StatusCode;

use crate::account::tabs::AccountSection;
use crate::action::{ActionProblem, ActionResult, Caller, ProblemSpec, authorize, fail};
use crate::auth::reauth::{PasskeyProof, ReauthProblem, check_reauth};
use crate::env::Env;
use crate::jobs::enqueue;
use crate::mail::SendEmail;
use crate::passkeys::emails::{Removal, passkeys_removed_email};
use crate::passkeys::queries::{
    Passkey, query_delete_passkey, query_list_passkeys, query_rename_passkey,
};
use crate::permission::Permission;
use crate::secret::PublicIdKind;
use crate::user::events::{AccountEventKind, EventSource, record_event};
use crate::user::name::{MAX_NAME_LENGTH, NameProblem, check_name};

fn passkey_not_found() -> ProblemSpec {
    ProblemSpec::new("passkey_not_found", "That passkey doesn't exist.")
        .with_status(StatusCode::NOT_FOUND)
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(description = "Rename a passkey.")]
pub struct RenamePasskey {
    #[schemars(description = "The passkey's id (pk_…).")]
    pub id: String,
    #[schemars(description = "The new name.", length(min = 1, max = MAX_NAME_LENGTH))]
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenamePasskeyProblem {
    Name(NameProblem),
    NotFound,
}

impl ActionProblem for RenamePasskeyProblem {
    fn spec(self) -> ProblemSpec {
        match self {
            Self::Name(problem) => problem.spec(),
            Self::NotFound => passkey_not_found(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(description = "Remove a passkey.")]
pub struct RemovePasskey {
    #[schemars(description = "The passkey's id (pk_…).")]
    pub id: String,
    #[serde(default)]
    #[schemars(
        description = "The current password; leave it empty right after confirming with a passkey."
    )]
    pub current_password: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemovePasskeyProblem {
    NotFound,
    Reauth(ReauthProblem),
}

impl ActionProblem for RemovePasskeyProblem {
    fn spec(self) -> ProblemSpec {
        match self {
            Self::NotFound => passkey_not_found(),
            Self::Reauth(problem) => problem.spec(),
        }
    }
}

pub async fn list_passkeys(
    env: &Env<'_>,
    caller: &Caller,
) -> ActionResult<Vec<Passkey>, Infallible> {
    authorize!(caller.require(Permission::ManagePasskeys));

    Ok(Ok(query_list_passkeys(caller.owner_id(), env.db()).await?))
}

pub async fn rename_passkey(
    env: &Env<'_>,
    caller: &Caller,
    input: &RenamePasskey,
) -> ActionResult<(), RenamePasskeyProblem> {
    authorize!(caller.require(Permission::ManagePasskeys));
    let name = match check_name(&input.name) {
        Ok(name) => name,
        Err(problem) => return fail(RenamePasskeyProblem::Name(problem)),
    };
    if !PublicIdKind::Passkey.is_valid(&input.id) {
        return fail(RenamePasskeyProblem::NotFound);
    }

    let mut tx = env.db().begin().await?;
    if !query_rename_passkey(&input.id, caller.owner_id(), name, &mut *tx).await? {
        return fail(RenamePasskeyProblem::NotFound);
    }
    let detail = json!({ "passkey": input.id, "name": name });
    record_event(
        env,
        &EventSource::of(caller),
        AccountEventKind::PasskeyRenamed,
        detail,
        &mut *tx,
    )
    .await?;
    tx.commit().await?;

    Ok(Ok(()))
}

pub async fn remove_passkey(
    env: &Env<'_>,
    caller: &Caller,
    input: &RemovePasskey,
    passkey: Option<PasskeyProof>,
) -> ActionResult<String, RemovePasskeyProblem> {
    authorize!(caller.require(Permission::ManagePasskeys));
    if !PublicIdKind::Passkey.is_valid(&input.id) {
        return fail(RemovePasskeyProblem::NotFound);
    }
    let password = &input.current_password;
    if let Err(problem) = check_reauth(env, &caller.user, password, passkey).await? {
        return fail(RemovePasskeyProblem::Reauth(problem));
    }

    let mut tx = env.db().begin().await?;
    let Some(name) = query_delete_passkey(&input.id, caller.owner_id(), &mut *tx).await? else {
        return fail(RemovePasskeyProblem::NotFound);
    };
    let detail = json!({ "passkey": input.id, "name": name });
    record_event(
        env,
        &EventSource::of(caller),
        AccountEventKind::PasskeyRemoved,
        detail,
        &mut *tx,
    )
    .await?;
    announce_removal(env, &caller.user.email, &name, &mut tx).await?;
    tx.commit().await?;

    Ok(Ok(name))
}

async fn announce_removal(
    env: &Env<'_>,
    recipient: &str,
    name: &str,
    tx: &mut PgConnection,
) -> Result<(), sqlx::Error> {
    if !env.limits().allow_security_email_to(recipient).await? {
        return Ok(());
    }
    let password_url = env.app.url(&AccountSection::Password.path());
    let removal = Removal::ByOwner {
        password_url: &password_url,
    };
    let notice = passkeys_removed_email(recipient, &[name], removal);
    enqueue(&SendEmail(notice), &mut *tx).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::{ActionError, Denied};
    use crate::api::scope::ApiScope;
    use crate::auth::password::CurrentPasswordProblem;
    use crate::auth::reauth::{PasskeyProof, ReauthProblem};
    use crate::env::App;
    use crate::ids::{ApiTokenId, UserId};
    use crate::user::model::User;
    use crate::user::testing::{TEST_PASSWORD, active_user};
    use sqlx::PgPool;
    use std::sync::Arc;

    #[sqlx::test]
    async fn an_api_token_can_never_change_passkeys(db: PgPool) {
        let app = App::for_tests(db);
        let env = app.env(None);
        let caller = Caller::api_token(
            Arc::new(User::default_for_tests()),
            ApiTokenId::new(1),
            ApiScope::ALL.to_vec(),
        );
        let id = PublicIdKind::Passkey.generate();
        let rename = RenamePasskey {
            id: id.clone(),
            name: "Sneaky".to_string(),
        };

        let renamed = rename_passkey(&env, &caller, &rename).await.unwrap();
        let input = RemovePasskey {
            id,
            current_password: TEST_PASSWORD.to_string(),
        };
        let removed = remove_passkey(&env, &caller, &input, None).await.unwrap();

        assert_eq!(renamed, Err(ActionError::Denied(Denied::BrowserOnly)));
        assert_eq!(removed, Err(ActionError::Denied(Denied::BrowserOnly)));
    }

    async fn spare_passkey(user_id: UserId, db: &PgPool) -> String {
        sqlx::query_scalar!(
            r#"INSERT INTO user_passkeys (user_id, credential_id, passkey, name, backup_eligible, backed_up, public_id)
            VALUES ($1, convert_to(random_base62(16), 'UTF8'), '{}', 'Spare key', false, false, 'pk_' || random_base62(20))
            RETURNING public_id"#,
            user_id.get(),
        )
        .fetch_one(db)
        .await
        .unwrap()
    }

    async fn remaining(user_id: UserId, db: &PgPool) -> i64 {
        sqlx::query_scalar!(
            r#"SELECT count(*) AS "count!" FROM user_passkeys WHERE user_id = $1"#,
            user_id.get()
        )
        .fetch_one(db)
        .await
        .unwrap()
    }

    #[sqlx::test]
    async fn removing_a_passkey_needs_the_password_or_a_passkey_confirmation(db: PgPool) {
        let app = App::for_tests(db.clone());
        let env = app.env(None);
        let user = active_user("remover@example.test", &db).await;
        let caller = Caller::browser(user.clone());
        let remove = |password: &str, id: &str| RemovePasskey {
            id: id.to_string(),
            current_password: password.to_string(),
        };
        let id = spare_passkey(user.id, &db).await;

        let missing = remove_passkey(&env, &caller, &remove("", &id), None)
            .await
            .unwrap();
        let wrong = remove_passkey(&env, &caller, &remove("not-it", &id), None)
            .await
            .unwrap();

        assert_eq!(
            missing,
            Err(ActionError::Problem(RemovePasskeyProblem::Reauth(
                ReauthProblem::Missing
            )))
        );
        assert_eq!(
            wrong,
            Err(ActionError::Problem(RemovePasskeyProblem::Reauth(
                ReauthProblem::Password(CurrentPasswordProblem::Wrong)
            )))
        );
        assert_eq!(remaining(user.id, &db).await, 1);

        let with_password = remove_passkey(&env, &caller, &remove(TEST_PASSWORD, &id), None).await;
        assert!(with_password.unwrap().is_ok());
        let id = spare_passkey(user.id, &db).await;
        let proof = Some(PasskeyProof::for_tests(user.id));
        let with_passkey = remove_passkey(&env, &caller, &remove("", &id), proof).await;
        assert!(with_passkey.unwrap().is_ok());
        assert_eq!(remaining(user.id, &db).await, 0);
    }

    async fn emails_to(address: &str, db: &PgPool) -> Vec<(String, String)> {
        sqlx::query_as(
            "SELECT payload->>'subject', payload->>'text' FROM jobs WHERE kind = 'send_email' AND payload->>'to' = $1 ORDER BY id",
        )
        .bind(address)
        .fetch_all(db)
        .await
        .unwrap()
    }

    fn removal(id: &str) -> RemovePasskey {
        RemovePasskey {
            id: id.to_string(),
            current_password: TEST_PASSWORD.to_string(),
        }
    }

    #[sqlx::test]
    async fn removing_a_passkey_emails_the_account_naming_it(db: PgPool) {
        let app = App::for_tests(db.clone());
        let env = app.env(None);
        let user = active_user("notified@example.test", &db).await;
        let caller = Caller::browser(user.clone());
        let id = spare_passkey(user.id, &db).await;

        let removed = remove_passkey(&env, &caller, &removal(&id), None).await;

        assert!(removed.unwrap().is_ok());
        let emails = emails_to(&user.email, &db).await;
        assert_eq!(emails.len(), 1, "{emails:?}");
        let (subject, text) = &emails[0];
        assert_eq!(subject, "A passkey was removed from your account");
        assert!(
            text.contains("Your passkey (Spare key) was removed from your account"),
            "{text}"
        );
        assert!(text.contains("If this wasn't you"), "{text}");
        let password_url = env.app.url(&AccountSection::Password.path());
        assert!(text.contains(&password_url), "{text}");
        assert!(!text.contains("reset"), "{text}");
    }

    #[sqlx::test]
    async fn removal_emails_share_the_security_notice_limit(db: PgPool) {
        let app = App::for_tests(db.clone());
        let env = app.env(None);
        let user = active_user("busy@example.test", &db).await;
        let caller = Caller::browser(user.clone());
        while env
            .limits()
            .allow_security_email_to(&user.email)
            .await
            .unwrap()
        {}
        let id = spare_passkey(user.id, &db).await;

        let removed = remove_passkey(&env, &caller, &removal(&id), None).await;

        assert!(removed.unwrap().is_ok());
        assert_eq!(remaining(user.id, &db).await, 0);
        assert!(emails_to(&user.email, &db).await.is_empty());
    }

    #[sqlx::test]
    async fn an_unknown_or_someone_elses_passkey_is_not_renamed_or_removed(db: PgPool) {
        let app = App::for_tests(db.clone());
        let env = app.env(None);
        let owner = active_user("owner@example.test", &db).await;
        let theirs = spare_passkey(owner.id, &db).await;
        let stranger = Caller::browser(active_user("stranger@example.test", &db).await);
        let unknown = PublicIdKind::Passkey.generate();

        for id in [theirs.as_str(), unknown.as_str(), "not-an-id"] {
            let rename = RenamePasskey {
                id: id.to_string(),
                name: "Mine now".to_string(),
            };
            let remove = RemovePasskey {
                id: id.to_string(),
                current_password: TEST_PASSWORD.to_string(),
            };
            assert_eq!(
                rename_passkey(&env, &stranger, &rename).await.unwrap(),
                Err(ActionError::Problem(RenamePasskeyProblem::NotFound)),
                "{id}"
            );
            assert_eq!(
                remove_passkey(&env, &stranger, &remove, None)
                    .await
                    .unwrap(),
                Err(ActionError::Problem(RemovePasskeyProblem::NotFound)),
                "{id}"
            );
        }
        let names = sqlx::query_scalar!(
            "SELECT name FROM user_passkeys WHERE user_id = $1",
            owner.id.get()
        )
        .fetch_all(&db)
        .await
        .unwrap();
        assert_eq!(names, ["Spare key"]);
    }
}
