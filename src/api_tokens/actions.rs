mod create;
mod manage;

pub use create::{CreateToken, CreateTokenProblem, create_api_token};
pub use manage::{RevokeToken, list_api_tokens, revoke_api_token};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::{ActionError, Caller, Denied};
    use crate::api::scope::{ApiScope, TokenAudience};
    use crate::api_tokens::lifetime::TokenLifetime;
    use crate::api_tokens::testing::issue_token;
    use crate::env::App;
    use crate::user::testing::{TEST_PASSWORD, active_user};
    use sqlx::PgPool;

    #[sqlx::test]
    async fn an_api_token_can_never_create_or_revoke_tokens(db: PgPool) {
        let user = active_user("guarded@example.test", &db).await;
        let user_id = user.id;
        let existing = issue_token(user_id, &["profile:write"], time::Duration::days(1), &db).await;
        let app = App::for_tests(db.clone());
        let env = app.env(None);
        let caller = Caller::api_token(user, existing.id, ApiScope::ALL.to_vec());

        let created = create_api_token(
            &env,
            &caller,
            &CreateToken {
                name: "Escalation".to_string(),
                access: ApiScope::ProfileWrite,
                lifetime: TokenLifetime::Year,
                audience: TokenAudience::Api,
                current_password: TEST_PASSWORD.to_string(),
            },
            None,
        )
        .await
        .unwrap();
        let revoked = revoke_api_token(
            &env,
            &caller,
            &RevokeToken {
                id: existing.public_id,
            },
        )
        .await
        .unwrap();

        assert_eq!(created, Err(ActionError::Denied(Denied::BrowserOnly)));
        assert_eq!(revoked, Err(ActionError::Denied(Denied::BrowserOnly)));
        let caller = Caller::browser(caller.user.clone());
        assert_eq!(
            list_api_tokens(&env, &caller).await.unwrap().unwrap().len(),
            1
        );
        let events = sqlx::query_scalar!(
            r#"SELECT count(*) AS "count!" FROM account_events WHERE user_id = $1"#,
            user_id
        )
        .fetch_one(&db)
        .await
        .unwrap();
        assert_eq!(events, 0);
    }

    #[sqlx::test]
    async fn a_passkey_confirmation_can_stand_in_for_the_password(db: PgPool) {
        use crate::auth::reauth::{PasskeyProof, ReauthProblem};

        let user = active_user("holder@example.test", &db).await;
        let user_id = user.id;
        let app = App::for_tests(db.clone());
        let env = app.env(None);
        let caller = Caller::browser(user);
        let input = CreateToken {
            name: "Deploy".to_string(),
            access: ApiScope::ProfileRead,
            lifetime: TokenLifetime::Year,
            audience: TokenAudience::Api,
            current_password: String::new(),
        };

        let refused = create_api_token(&env, &caller, &input, None).await.unwrap();
        let proof = Some(PasskeyProof::for_tests(user_id));
        let created = create_api_token(&env, &caller, &input, proof)
            .await
            .unwrap();

        assert_eq!(
            refused,
            Err(ActionError::Problem(CreateTokenProblem::Reauth(
                ReauthProblem::Missing
            )))
        );
        assert!(created.is_ok());
    }

    #[sqlx::test]
    async fn the_token_created_email_is_sent_after_anonymous_emails_used_the_budget(db: PgPool) {
        let user = active_user("budget@example.test", &db).await;
        let app = App::for_tests(db.clone());
        let env = app.env(None);
        while env.limits().allow_email_to(&user.email).await.unwrap() {}
        let caller = Caller::browser(user.clone());
        let input = CreateToken {
            name: "Deploy".to_string(),
            access: ApiScope::ProfileRead,
            lifetime: TokenLifetime::Year,
            audience: TokenAudience::Api,
            current_password: TEST_PASSWORD.to_string(),
        };

        assert!(
            create_api_token(&env, &caller, &input, None)
                .await
                .unwrap()
                .is_ok()
        );

        let sent = sqlx::query_scalar!(
            r#"SELECT count(*) AS "count!" FROM jobs WHERE kind = 'send_email' AND payload->>'to' = $1 AND payload->>'subject' = 'A new API token was created'"#,
            user.email
        )
        .fetch_one(&db)
        .await
        .unwrap();
        assert_eq!(sent, 1);
    }

    #[sqlx::test]
    async fn expired_tokens_do_not_count_towards_the_cap(db: PgPool) {
        let user = active_user("many@example.test", &db).await;
        for _ in 0..50 {
            issue_token(user.id, &["profile:read"], time::Duration::days(1), &db).await;
        }
        sqlx::query!(
            "UPDATE api_tokens SET created_at = now() - interval '3 days', expires_at = now() - interval '1 day'"
        )
        .execute(&db)
        .await
        .unwrap();
        let app = App::for_tests(db.clone());
        let env = app.env(None);
        let caller = Caller::browser(user.clone());
        let input = CreateToken {
            name: "Fresh".to_string(),
            access: ApiScope::ProfileRead,
            lifetime: TokenLifetime::Year,
            audience: TokenAudience::Api,
            current_password: TEST_PASSWORD.to_string(),
        };

        assert!(
            create_api_token(&env, &caller, &input, None)
                .await
                .unwrap()
                .is_ok()
        );
    }
}
