use sqlx::PgPool;

use super::*;
use crate::env::App;
use crate::oauth::testing::chatgpt_metadata_document;
use crate::rate_limit::CLIENT_REGISTRATIONS_PER_IP_PER_HOUR;

fn metadata(uris: &[&str]) -> ClientMetadata {
    ClientMetadata {
        client_name: Some("Claude".to_string()),
        redirect_uris: uris.iter().map(|uri| uri.to_string()).collect(),
        token_endpoint_auth_method: Some("none".to_string()),
        ..ClientMetadata::default()
    }
}

#[test]
fn only_public_clients_with_safe_redirects_may_register() {
    assert!(check_metadata(&metadata(&["https://claude.ai/cb"])).is_ok());
    assert_eq!(
        check_metadata(&metadata(&["http://claude.ai/cb"])).err(),
        Some(RegistrationProblem::InvalidRedirectUri)
    );
    assert_eq!(
        check_metadata(&metadata(&[])).err(),
        Some(RegistrationProblem::InvalidRedirectUri)
    );
    let confidential = ClientMetadata {
        token_endpoint_auth_method: Some("client_secret_basic".to_string()),
        ..metadata(&["https://claude.ai/cb"])
    };
    assert_eq!(
        check_metadata(&confidential).err(),
        Some(RegistrationProblem::InvalidMetadata)
    );
    let multiline = ClientMetadata {
        client_name: Some("Claude\r\nBcc: someone".to_string()),
        ..metadata(&["https://claude.ai/cb"])
    };
    assert_eq!(
        check_metadata(&multiline).err(),
        Some(RegistrationProblem::InvalidMetadata)
    );
}

fn parsed(document: serde_json::Value) -> ClientMetadata {
    serde_json::from_value(document).unwrap()
}

#[test]
fn a_client_that_also_offers_none_registers_as_a_public_client() {
    let chatgpt = parsed(chatgpt_metadata_document());

    let client = check_metadata(&chatgpt).unwrap();

    assert_eq!(client.name, "ChatGPT");
    assert_eq!(
        client.redirect_uris,
        vec!["https://chatgpt.com/connector_platform_oauth_redirect"]
    );
    let listed_only = parsed(serde_json::json!({
        "redirect_uris": ["https://claude.ai/cb"],
        "token_endpoint_auth_methods_supported": ["none", "private_key_jwt"],
    }));
    assert!(check_metadata(&listed_only).is_ok());
}

#[test]
fn a_client_offering_only_secrets_or_signed_jwts_is_refused() {
    for document in [
        serde_json::json!({ "token_endpoint_auth_method": "private_key_jwt" }),
        serde_json::json!({ "token_endpoint_auth_method": "client_secret_post" }),
        serde_json::json!({
            "token_endpoint_auth_method": "private_key_jwt",
            "token_endpoint_auth_methods_supported": ["client_secret_basic", "private_key_jwt"],
        }),
        serde_json::json!({ "token_endpoint_auth_methods_supported": ["private_key_jwt"] }),
    ] {
        let mut client = parsed(document.clone());
        client.redirect_uris = vec!["https://claude.ai/cb".to_string()];
        assert_eq!(
            check_metadata(&client).err(),
            Some(RegistrationProblem::InvalidMetadata),
            "{document}"
        );
    }
}

#[test]
fn grant_and_response_types_the_app_does_not_offer_are_ignored() {
    let extra = parsed(serde_json::json!({
        "redirect_uris": ["http://127.0.0.1/callback"],
        "grant_types": [
            "authorization_code",
            "refresh_token",
            "urn:ietf:params:oauth:grant-type:device_code",
        ],
        "response_types": ["code", "token"],
    }));

    assert!(check_metadata(&extra).is_ok());
}

#[sqlx::test]
async fn a_registered_client_only_ever_gets_the_code_flow_as_a_public_client(db: PgPool) {
    let app = App::for_tests(db);
    let env = app.env(Some("203.0.113.10".parse().unwrap()));
    let extra = parsed(serde_json::json!({
        "client_name": "Agent",
        "redirect_uris": ["http://127.0.0.1/callback"],
        "token_endpoint_auth_methods_supported": ["none", "private_key_jwt"],
        "grant_types": ["authorization_code", "refresh_token", "client_credentials"],
    }));

    let registered = register_client(&env, &extra).await.unwrap().unwrap();

    assert_eq!(registered.token_endpoint_auth_method, "none");
    assert_eq!(
        registered.grant_types,
        ["authorization_code", "refresh_token"]
    );
    assert_eq!(registered.response_types, ["code"]);
}

#[test]
fn a_client_without_a_name_is_named_after_its_return_host() {
    let unnamed = ClientMetadata {
        client_name: None,
        ..metadata(&["http://127.0.0.1:4000/cb"])
    };

    assert_eq!(check_metadata(&unnamed).unwrap().name, "127.0.0.1");
}

#[sqlx::test]
async fn registration_is_limited_per_ip(db: PgPool) {
    let app = App::for_tests(db);
    let env = app.env(Some("203.0.113.9".parse().unwrap()));
    let input = metadata(&["https://claude.ai/cb"]);

    for _ in 0..CLIENT_REGISTRATIONS_PER_IP_PER_HOUR {
        let client = register_client(&env, &input).await.unwrap().unwrap();
        assert!(PublicIdKind::OAuthClient.is_valid(&client.client_id));
        let found = find_client(&env, &client.client_id).await.unwrap().unwrap();
        assert_eq!(found.redirect_uris, input.redirect_uris);
    }
    assert_eq!(
        register_client(&env, &input).await.unwrap().err(),
        Some(RegistrationProblem::TooManyRegistrations)
    );
    assert_eq!(CLIENT_REGISTRATIONS_PER_IP_PER_HOUR, 20);
}

#[sqlx::test]
async fn unknown_client_ids_find_nothing(db: PgPool) {
    let app = App::for_tests(db);
    let env = app.env(None);

    for unknown in [
        PublicIdKind::OAuthClient.generate(),
        "http://claude.ai/client.json".to_string(),
        "https://localhost/client.json".to_string(),
        "anything".to_string(),
    ] {
        assert_eq!(
            find_client(&env, &unknown).await.unwrap(),
            None,
            "{unknown}"
        );
    }
}

#[sqlx::test]
async fn metadata_documents_are_cached_for_an_hour(db: PgPool) {
    let app = App::for_tests(db.clone());
    let env = app.env(None);
    let client_id = "https://client.invalid/oauth/client.json";
    let row = NewClient {
        client_id,
        name: "Cached",
        redirect_uris: &["https://client.invalid/cb".to_string()],
        fetched_at: Some(env.now()),
    };
    query_insert_client(&row, &db).await.unwrap();

    let cached = find_client(&env, client_id).await.unwrap().unwrap();
    assert_eq!(cached.name, "Cached");
    assert_eq!(METADATA_CACHE, time::Duration::hours(1));
}
