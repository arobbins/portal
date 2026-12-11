use url::Url;

use super::reader::Reader;
use super::urls::{is_https_or_loopback, is_loopback};
use crate::mail::Mailer;
use crate::rate_limit::RateLimitMode;

pub(super) fn refuse_local_only_settings(
    reader: &mut Reader<'_>,
    base: Option<&Url>,
    mailer: &Mailer,
    rate_limits: RateLimitMode,
) {
    let Some(base) = base.filter(|base| !is_loopback(base)) else {
        return;
    };
    if !is_https_or_loopback(base.as_str()) {
        reader.problems.push(plain_http(base));
    }
    if let Some(problem) = local_mail(mailer) {
        reader.problems.push(problem);
    }
    if rate_limits == RateLimitMode::Relaxed {
        reader.problems.push(
            "RATE_LIMITS=relaxed loosens every rate limit for tests, so it only works when APP_BASE_URL is localhost; set RATE_LIMITS=strict (the default)"
                .to_string(),
        );
    }
}

fn plain_http(base: &Url) -> String {
    let mut https = base.clone();
    let _ = https.set_scheme("https");
    format!(
        "APP_BASE_URL must use https:// unless its host is localhost (got `{}`; set `{}`): over http, sign-in cookies aren't Secure and there's no HSTS",
        base.origin().ascii_serialization(),
        https.origin().ascii_serialization()
    )
}

fn local_mail(mailer: &Mailer) -> Option<String> {
    let (transport, destination) = match mailer {
        Mailer::Postmark(_) => return None,
        Mailer::Log => ("log", "the log"),
        Mailer::File { .. } => ("file", "MAIL_DIR"),
    };
    Some(format!(
        "MAIL_TRANSPORT={transport} writes sign-in and password reset links to {destination}, so it only works when APP_BASE_URL is localhost; set MAIL_TRANSPORT=postmark (the default) and the POSTMARK_* settings"
    ))
}
