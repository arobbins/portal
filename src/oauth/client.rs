use serde::Serialize;

use crate::action::{Outcome, fail};
use crate::env::Env;
use crate::oauth::client_metadata::{
    CheckedClient, ClientMetadata, PUBLIC_CLIENT, RegistrationProblem, check_metadata,
};
use crate::oauth::metadata_document::fetch_client_metadata;
use crate::oauth::queries::{NewClient, OAuthClient, query_get_client, query_insert_client};
use crate::secret::PublicIdKind;

const METADATA_CACHE: time::Duration = time::Duration::hours(1);
const GRANT_TYPES: [&str; 2] = ["authorization_code", "refresh_token"];
const RESPONSE_TYPES: [&str; 1] = ["code"];

#[derive(Debug, Clone, Serialize)]
pub struct RegisteredClient {
    pub client_id: String,
    pub client_name: String,
    pub redirect_uris: Vec<String>,
    pub token_endpoint_auth_method: &'static str,
    pub grant_types: [&'static str; 2],
    pub response_types: [&'static str; 1],
    pub client_id_issued_at: i64,
}

pub async fn register_client(
    env: &Env<'_>,
    metadata: &ClientMetadata,
) -> Outcome<RegisteredClient, RegistrationProblem> {
    if !env.limits().allow_client_registration(env.ip).await? {
        return fail(RegistrationProblem::TooManyRegistrations);
    }
    let client = match check_metadata(metadata) {
        Ok(client) => client,
        Err(problem) => return fail(problem),
    };
    let client_id = PublicIdKind::OAuthClient.generate();
    let row = NewClient {
        client_id: &client_id,
        name: &client.name,
        redirect_uris: &client.redirect_uris,
        fetched_at: None,
    };
    query_insert_client(&row, env.db()).await?;

    Ok(Ok(RegisteredClient {
        client_id,
        client_name: client.name,
        redirect_uris: client.redirect_uris,
        token_endpoint_auth_method: PUBLIC_CLIENT,
        grant_types: GRANT_TYPES,
        response_types: RESPONSE_TYPES,
        client_id_issued_at: env.now().unix_timestamp(),
    }))
}

pub async fn find_client(env: &Env<'_>, client_id: &str) -> topcoat::Result<Option<OAuthClient>> {
    if PublicIdKind::OAuthClient.is_valid(client_id) {
        return Ok(query_get_client(client_id, env.db()).await?);
    }
    if !client_id.starts_with("https://") {
        return Ok(None);
    }
    let cached = query_get_client(client_id, env.db()).await?;
    let fresh = cached
        .as_ref()
        .and_then(|client| client.fetched_at)
        .is_some_and(|at| env.now() - at < METADATA_CACHE);
    if fresh {
        return Ok(cached);
    }
    let Some(client) = fetch_client_metadata(client_id).await else {
        return Ok(cached);
    };
    Ok(remember_document(env, client_id, &client).await?)
}

pub(super) async fn remember_document(
    env: &Env<'_>,
    client_id: &str,
    client: &CheckedClient,
) -> Result<Option<OAuthClient>, sqlx::Error> {
    let row = NewClient {
        client_id,
        name: &client.name,
        redirect_uris: &client.redirect_uris,
        fetched_at: Some(env.now()),
    };
    query_insert_client(&row, env.db()).await?;
    query_get_client(client_id, env.db()).await
}

#[cfg(test)]
mod tests;
