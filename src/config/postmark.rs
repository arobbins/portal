use super::reader::Reader;
use super::urls::is_https_or_loopback;
use crate::postmark::{DEFAULT_API_BASE, PostmarkApi, PostmarkWebhook};

pub(super) fn parse_postmark_webhook(reader: &mut Reader<'_>) -> Option<PostmarkWebhook> {
    let user = reader.optional("POSTMARK_WEBHOOK_USER");
    let password = reader.optional("POSTMARK_WEBHOOK_PASSWORD");
    match (user, password) {
        (Some(user), Some(password)) => Some(PostmarkWebhook::new(user, password)),
        (None, None) => None,
        _ => {
            reader.problems.push(
                "POSTMARK_WEBHOOK_USER and POSTMARK_WEBHOOK_PASSWORD must be set together (leave both empty to turn the bounce webhook off)".to_string(),
            );
            None
        }
    }
}

pub(super) fn parse_postmark_api(reader: &mut Reader<'_>) -> Option<PostmarkApi> {
    let api_base = reader
        .optional_url("POSTMARK_API_BASE")
        .or_else(|| reader.optional("POSTMARK_BASE_URL"))
        .unwrap_or_else(|| DEFAULT_API_BASE.to_string());
    if !is_https_or_loopback(&api_base) {
        reader.problems.push(format!(
            "POSTMARK_API_BASE must use https unless it's this machine (got `{api_base}`)"
        ));
    }
    let token = reader.optional("POSTMARK_SERVER_TOKEN")?;
    Some(PostmarkApi::new(token, &api_base))
}
