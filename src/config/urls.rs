use url::{Host, Url};

use super::reader::Reader;

pub(super) fn is_https_or_loopback(url: &str) -> bool {
    Url::parse(url).is_ok_and(|url| url.scheme() == "https" || is_loopback(&url))
}

pub(super) fn is_loopback(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(domain)) => domain == "localhost",
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

pub(super) fn parse_app_base_url(reader: &mut Reader<'_>) -> Option<Url> {
    let raw = reader.require("APP_BASE_URL", "(e.g. http://localhost:3000)");
    if raw.is_empty() {
        return None;
    }
    match app_base_url(&raw) {
        Ok(url) => Some(url),
        Err(problem) => {
            reader.problems.push(problem);
            None
        }
    }
}

fn app_base_url(raw: &str) -> Result<Url, String> {
    let url = Url::parse(raw)
        .map_err(|e| format!("APP_BASE_URL must be a full URL (got `{raw}`: {e})"))?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err("APP_BASE_URL must not contain a user name or password".to_string());
    }
    if !matches!(url.scheme(), "http" | "https") {
        return Err(format!(
            "APP_BASE_URL must start with http:// or https:// (got `{raw}`)"
        ));
    }
    if url.path() != "/" || url.query().is_some() || url.fragment().is_some() {
        return Err(format!(
            "APP_BASE_URL must be the site's address only, with no path, query or fragment (got `{raw}`)"
        ));
    }
    passkey_domain(&url)?;
    Ok(url)
}

pub(super) fn parse_dev_tools_origin(
    reader: &mut Reader<'_>,
    base: Option<&Url>,
    local_tunnel: bool,
) -> Option<String> {
    let url = reader.optional_url("TOPCOAT_DEV_URL")?;
    if !local_tunnel && base.is_some_and(|base| base.scheme() == "https") {
        reader.problems.push(
            "TOPCOAT_DEV_URL is set by `topcoat dev`; unset it when APP_BASE_URL is https (LOCAL_TUNNEL=1 allows it for a tunnel to this machine)"
                .to_string(),
        );
        return None;
    }
    Url::parse(&url)
        .ok()
        .map(|url| url.origin().ascii_serialization())
}

fn passkey_domain(url: &Url) -> Result<String, String> {
    match url.host() {
        Some(Host::Domain(domain)) => Ok(domain.to_string()),
        _ => Err(format!(
            "APP_BASE_URL must use a domain name such as localhost, not an IP address (got `{url}`); passkeys don't work on IP addresses"
        )),
    }
}

pub(super) struct SiteAddress {
    pub(super) origin: String,
    pub(super) passkey_domain: String,
    pub(super) https: bool,
}

impl SiteAddress {
    pub(super) fn of(base: Option<&Url>) -> Self {
        Self {
            origin: base
                .map(|url| url.origin().ascii_serialization())
                .unwrap_or_default(),
            passkey_domain: base
                .and_then(|url| passkey_domain(url).ok())
                .unwrap_or_default(),
            https: base.is_some_and(|url| url.scheme() == "https"),
        }
    }
}
