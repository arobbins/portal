mod app_secret;
mod database;
mod local_only;
mod log_format;
mod postmark;
mod reader;
mod stripe;
mod urls;
#[cfg(test)]
mod walks;

use std::env;
use std::path::PathBuf;
use std::time::Duration;

use crate::mail::{Mailer, Postmark};
use crate::postmark::{PostmarkApi, PostmarkWebhook};
use crate::rate_limit::RateLimitMode;
use crate::stripe::Stripe;
pub use app_secret::AppSecret;
use app_secret::parse_app_secret;
pub use database::database_url;
use database::parse_database_connections;
use local_only::{parse_local_tunnel, refuse_local_only_settings};
pub use log_format::LogFormat;
use postmark::{parse_postmark_api, parse_postmark_webhook};
use reader::Reader;
use stripe::parse_stripe;
use urls::{SiteAddress, parse_app_base_url, parse_dev_tools_origin};
#[cfg(test)]
pub use walks::state_machine_walks;

const MAIL_TIMEOUT: Duration = Duration::from_secs(10);
const DEFAULT_JOB_WORKERS: usize = 2;

fn parse_mailer(reader: &mut Reader<'_>) -> Mailer {
    match reader.optional("MAIL_TRANSPORT").as_deref() {
        None | Some("postmark") => postmark_mailer(reader),
        Some("log") => Mailer::Log,
        Some("file") => Mailer::File {
            dir: PathBuf::from(reader.require("MAIL_DIR", "when MAIL_TRANSPORT=file")),
        },
        Some(other) => {
            reader.problems.push(format!(
                "MAIL_TRANSPORT must be postmark, log or file (got `{other}`)"
            ));
            Mailer::Log
        }
    }
}

#[expect(clippy::expect_used, reason = "the TLS backend is compiled in")]
fn postmark_mailer(reader: &mut Reader<'_>) -> Mailer {
    let why = "when MAIL_TRANSPORT=postmark";
    Mailer::Postmark(Postmark {
        client: reqwest::Client::builder()
            .timeout(MAIL_TIMEOUT)
            .build()
            .expect("the HTTP client's TLS backend initializes"),
        server_token: reader.require("POSTMARK_SERVER_TOKEN", why),
        base_url: reader.require("POSTMARK_BASE_URL", why),
        from: reader.require("POSTMARK_FROM_EMAIL", why),
    })
}

fn parse_rate_limit_mode(reader: &mut Reader<'_>) -> RateLimitMode {
    match reader.optional("RATE_LIMITS").as_deref() {
        None | Some("strict") => RateLimitMode::Strict,
        Some("relaxed") => RateLimitMode::Relaxed,
        Some(other) => {
            reader.problems.push(format!(
                "RATE_LIMITS must be strict or relaxed (got `{other}`)"
            ));
            RateLimitMode::Strict
        }
    }
}

fn check_log_format(reader: &mut Reader<'_>) {
    if let Err(problem) = LogFormat::parse(reader.optional(LogFormat::KEY).as_deref()) {
        reader.problems.push(problem);
    }
}

fn parse_bind_address(reader: &mut Reader<'_>) -> String {
    let host = reader
        .optional("HOST")
        .unwrap_or_else(|| "127.0.0.1".to_string());
    let port = reader
        .optional("PORT")
        .unwrap_or_else(|| "3000".to_string());
    if port.parse::<u16>().is_err() {
        reader
            .problems
            .push(format!("PORT must be a port number (got `{port}`)"));
    }
    format!("{host}:{port}")
}

fn parse_job_workers(reader: &mut Reader<'_>) -> usize {
    reader
        .parse_optional("JOB_WORKERS", "a whole number")
        .unwrap_or(DEFAULT_JOB_WORKERS)
}

#[cfg(test)]
pub const TEST_APP_SECRET: &str = "test-app-secret-that-is-long-enough-0123456789";

#[derive(Debug, Clone)]
pub struct Config {
    app_base_url: String,
    pub passkey_domain: String,
    pub bind_address: String,
    pub mailer: Mailer,
    pub rate_limit_mode: RateLimitMode,
    pub trusted_proxy_hops: Option<usize>,
    pub job_workers: usize,
    pub database_connections: u32,
    pub support_url: Option<String>,
    pub status_url: Option<String>,
    pub stripe: Option<Stripe>,
    pub postmark_webhook: Option<PostmarkWebhook>,
    pub postmark_api: Option<PostmarkApi>,
    pub app_secret: AppSecret,
    pub dev_tools_origin: Option<String>,
    pub local_tunnel: bool,
    https: bool,
}

impl Config {
    pub fn from_env() -> Result<Self, Vec<String>> {
        Self::from_lookup(|key| env::var(key).ok().filter(|value| !value.is_empty()))
    }

    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, Vec<String>> {
        let mut reader = Reader::new(&get);
        let base = parse_app_base_url(&mut reader);
        check_log_format(&mut reader);
        let site = SiteAddress::of(base.as_ref());
        let local_tunnel = parse_local_tunnel(&mut reader);
        let config = Self {
            passkey_domain: site.passkey_domain,
            app_base_url: site.origin,
            https: site.https,
            bind_address: parse_bind_address(&mut reader),
            mailer: parse_mailer(&mut reader),
            rate_limit_mode: parse_rate_limit_mode(&mut reader),
            trusted_proxy_hops: reader.parse_optional("TRUSTED_PROXY_HOPS", "a whole number"),
            job_workers: parse_job_workers(&mut reader),
            database_connections: parse_database_connections(&mut reader),
            support_url: reader.optional_url("SUPPORT_URL"),
            status_url: reader.optional_url("STATUS_URL"),
            stripe: parse_stripe(&mut reader),
            postmark_webhook: parse_postmark_webhook(&mut reader),
            postmark_api: parse_postmark_api(&mut reader),
            app_secret: parse_app_secret(&mut reader),
            dev_tools_origin: parse_dev_tools_origin(&mut reader, base.as_ref(), local_tunnel),
            local_tunnel,
        };
        refuse_local_only_settings(
            &mut reader,
            base.as_ref(),
            &config.mailer,
            config.rate_limit_mode,
            local_tunnel,
        );

        if reader.problems.is_empty() {
            Ok(config)
        } else {
            Err(reader.problems)
        }
    }

    #[cfg(test)]
    pub fn for_tests() -> Self {
        Self::from_lookup(|key| match key {
            "APP_BASE_URL" => Some("http://localhost".to_string()),
            "MAIL_TRANSPORT" => Some("log".to_string()),
            "APP_SECRET" => Some(TEST_APP_SECRET.to_string()),
            _ => None,
        })
        .expect("the test configuration is valid")
    }

    pub fn origin(&self) -> &str {
        &self.app_base_url
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}{path}", self.app_base_url)
    }

    pub fn is_https(&self) -> bool {
        self.https
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn config(pairs: &[(&str, &str)]) -> Result<Config, Vec<String>> {
        let mut values: HashMap<String, String> = pairs
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect();
        values
            .entry("APP_SECRET".to_string())
            .or_insert_with(|| TEST_APP_SECRET.to_string());
        Config::from_lookup(|key| values.get(key).cloned())
    }

    #[test]
    fn the_app_secret_is_required_long_and_never_shown() {
        let local = [
            ("APP_BASE_URL", "http://localhost"),
            ("MAIL_TRANSPORT", "log"),
        ];
        let without = Config::from_lookup(|key| {
            local
                .iter()
                .find(|(name, _)| *name == key)
                .map(|(_, value)| value.to_string())
        })
        .unwrap_err();
        assert_eq!(without.len(), 1, "{without:?}");
        assert!(
            without[0].starts_with("APP_SECRET must be set"),
            "{without:?}"
        );

        let short = config_problems(&[local[0], local[1], ("APP_SECRET", "too-short-secret")]);
        assert_eq!(short.len(), 1, "{short:?}");
        assert!(short[0].contains("at least 32 bytes"), "{short:?}");
        assert!(!short[0].contains("too-short-secret"), "{short:?}");

        let set = config(&local).unwrap();
        assert_eq!(set.app_secret.as_bytes(), TEST_APP_SECRET.as_bytes());
        assert!(!format!("{set:?}").contains(TEST_APP_SECRET));
    }

    #[test]
    fn a_minimal_local_setup_works() {
        let config = config(&[
            ("APP_BASE_URL", "http://localhost:3000/"),
            ("MAIL_TRANSPORT", "log"),
        ])
        .unwrap();

        assert_eq!(config.url("/login"), "http://localhost:3000/login");
        assert_eq!(config.bind_address, "127.0.0.1:3000");
        assert_eq!(config.rate_limit_mode, RateLimitMode::Strict);
        assert!(!config.is_https());
    }

    #[test]
    fn passkeys_need_a_domain_name() {
        let config = config(&[
            ("APP_BASE_URL", "http://localhost:3000"),
            ("MAIL_TRANSPORT", "log"),
        ])
        .unwrap();
        assert_eq!(config.passkey_domain, "localhost");

        let problems = config_problems(&[
            ("APP_BASE_URL", "http://127.0.0.1:3000"),
            ("MAIL_TRANSPORT", "log"),
        ]);
        assert!(problems[0].contains("domain name"), "{problems:?}");
    }

    fn config_problems(pairs: &[(&str, &str)]) -> Vec<String> {
        config(pairs).unwrap_err()
    }

    const POSTMARK: [(&str, &str); 4] = [
        ("MAIL_TRANSPORT", "postmark"),
        ("POSTMARK_SERVER_TOKEN", "server-token"),
        ("POSTMARK_BASE_URL", "https://api.postmarkapp.com"),
        ("POSTMARK_FROM_EMAIL", "hello@example.com"),
    ];

    fn site(base: &str, more: &[(&'static str, &'static str)]) -> Result<Config, Vec<String>> {
        let mut pairs = vec![("APP_BASE_URL", base)];
        pairs.extend(POSTMARK);
        pairs.extend(more.iter().copied());
        config(&pairs)
    }

    #[test]
    fn https_sites_get_secure_cookies_and_hsts() {
        assert!(site("https://example.com", &[]).unwrap().is_https());
    }

    fn with_base_url(base: &str) -> Result<Config, Vec<String>> {
        site(base, &[])
    }

    #[test]
    fn a_real_site_refuses_plain_http() {
        let problems = with_base_url("http://example.com").unwrap_err();

        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].starts_with("APP_BASE_URL"), "{problems:?}");
        assert!(problems[0].contains("https://example.com"), "{problems:?}");
    }

    #[test]
    fn a_real_site_refuses_to_write_emails_to_the_log_or_files() {
        for transport in [
            &[("MAIL_TRANSPORT", "log")][..],
            &[("MAIL_TRANSPORT", "file"), ("MAIL_DIR", "/tmp/mail")][..],
        ] {
            let mut pairs = vec![("APP_BASE_URL", "https://example.com")];
            pairs.extend(transport.iter().copied());
            let problems = config(&pairs).unwrap_err();

            assert_eq!(problems.len(), 1, "{transport:?}: {problems:?}");
            assert!(problems[0].starts_with("MAIL_TRANSPORT"), "{problems:?}");
            assert!(problems[0].contains("postmark"), "{problems:?}");
        }
    }

    #[test]
    fn a_real_site_refuses_relaxed_rate_limits() {
        let problems = site("https://example.com", &[("RATE_LIMITS", "relaxed")]).unwrap_err();

        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].starts_with("RATE_LIMITS"), "{problems:?}");
        assert!(problems[0].contains("strict"), "{problems:?}");
        assert!(site("https://example.com", &[("RATE_LIMITS", "strict")]).is_ok());
    }

    #[test]
    fn every_unsafe_setting_on_a_real_site_is_listed_at_once() {
        let problems = config(&[
            ("APP_BASE_URL", "http://example.com"),
            ("MAIL_TRANSPORT", "log"),
            ("RATE_LIMITS", "relaxed"),
        ])
        .unwrap_err();

        assert_eq!(problems.len(), 3, "{problems:?}");
    }

    #[test]
    fn the_example_settings_start() {
        let pairs: Vec<(&str, &str)> = include_str!("../.env.example")
            .lines()
            .filter_map(|line| line.split_once('='))
            .filter(|(_, value)| !value.is_empty())
            .collect();
        let example = config(&pairs);

        assert!(example.is_ok(), "{:?}", example.err());
    }

    #[test]
    fn localhost_keeps_every_local_setting() {
        for base in [
            "http://localhost:3000",
            "https://localhost",
            "http://LOCALHOST",
        ] {
            for transport in [
                &[("MAIL_TRANSPORT", "log")][..],
                &[("MAIL_TRANSPORT", "file"), ("MAIL_DIR", "/tmp/mail")][..],
            ] {
                let mut pairs = vec![("APP_BASE_URL", base), ("RATE_LIMITS", "relaxed")];
                pairs.extend(transport.iter().copied());
                let local = config(&pairs);

                assert!(local.is_ok(), "{base} {transport:?}: {:?}", local.err());
            }
        }
    }

    const TUNNEL: &str = "https://abc123.ngrok-free.app";

    #[test]
    fn a_local_tunnel_lifts_each_local_only_refusal_on_https() {
        for local in [
            &[("MAIL_TRANSPORT", "log")][..],
            &[("MAIL_TRANSPORT", "file"), ("MAIL_DIR", "/tmp/mail")][..],
            &[("RATE_LIMITS", "relaxed")][..],
            &[("TOPCOAT_DEV_URL", "http://127.0.0.1:4000")][..],
        ] {
            assert!(site(TUNNEL, local).is_err(), "{local:?} without the opt-in");
            let mut pairs = vec![("LOCAL_TUNNEL", "1")];
            pairs.extend(local.iter().copied());
            let tunnel = site(TUNNEL, &pairs);

            assert!(tunnel.is_ok(), "{local:?}: {:?}", tunnel.err());
            assert!(tunnel.unwrap().local_tunnel);
        }
    }

    #[test]
    fn a_local_tunnel_still_refuses_plain_http() {
        let problems = site("http://example.com", &[("LOCAL_TUNNEL", "1")]).unwrap_err();

        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].starts_with("APP_BASE_URL"), "{problems:?}");
    }

    #[test]
    fn local_tunnel_takes_only_1() {
        let problems = site(TUNNEL, &[("LOCAL_TUNNEL", "yes")]).unwrap_err();

        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].starts_with("LOCAL_TUNNEL"), "{problems:?}");
        assert!(!site(TUNNEL, &[]).unwrap().local_tunnel);
    }

    #[test]
    fn the_base_url_is_stored_as_its_origin() {
        let config = with_base_url("HTTPS://Example.COM:443/").unwrap();

        assert_eq!(config.origin(), "https://example.com");
        assert_eq!(config.url("/login"), "https://example.com/login");
        assert!(config.is_https());
        assert_eq!(config.passkey_domain, "example.com");
        assert_eq!(
            with_base_url("http://localhost:3000").unwrap().origin(),
            "http://localhost:3000"
        );
    }

    #[test]
    fn the_base_url_must_be_a_bare_http_or_https_origin() {
        for base in [
            "ftp://example.com",
            "localhost:3000",
            "https://example.com/app",
            "https://example.com/?next=1",
            "https://example.com/#top",
            "https://admin@example.com",
            "https://admin:secret@example.com",
            "not a url",
        ] {
            let problems = with_base_url(base).unwrap_err();
            assert_eq!(problems.len(), 1, "{base}: {problems:?}");
            assert!(
                problems[0].starts_with("APP_BASE_URL"),
                "{base}: {problems:?}"
            );
            assert!(!problems[0].contains("secret"), "{problems:?}");
        }
    }

    #[test]
    fn only_an_https_scheme_makes_cookies_secure() {
        assert!(!with_base_url("http://localhost").unwrap().is_https());
        assert!(with_base_url("Https://example.com").unwrap().is_https());
    }

    #[test]
    fn topcoat_dev_is_known_by_its_origin_and_absent_otherwise() {
        assert!(
            with_base_url("http://localhost:3000")
                .unwrap()
                .dev_tools_origin
                .is_none()
        );

        let under_dev = config(&[
            ("APP_BASE_URL", "http://localhost:3000"),
            ("MAIL_TRANSPORT", "log"),
            ("TOPCOAT_DEV_URL", "http://127.0.0.1:4000/"),
        ])
        .unwrap();

        assert_eq!(
            under_dev.dev_tools_origin.as_deref(),
            Some("http://127.0.0.1:4000")
        );
    }

    #[test]
    fn a_live_site_refuses_to_start_with_topcoat_dev_switched_on() {
        let problems = site(
            "https://example.com",
            &[("TOPCOAT_DEV_URL", "http://127.0.0.1:4000")],
        )
        .unwrap_err();

        assert!(problems[0].starts_with("TOPCOAT_DEV_URL"), "{problems:?}");
    }

    #[test]
    fn the_pool_size_and_log_format_have_defaults_and_reject_nonsense() {
        let defaults = with_base_url("http://localhost:3000").unwrap();
        assert_eq!(defaults.database_connections, 10);
        assert_eq!(LogFormat::parse(None), Ok(LogFormat::Text));

        let set = config(&[
            ("APP_BASE_URL", "http://localhost:3000"),
            ("MAIL_TRANSPORT", "log"),
            ("DATABASE_MAX_CONNECTIONS", "25"),
            ("LOG_FORMAT", "json"),
        ])
        .unwrap();
        assert_eq!(set.database_connections, 25);
        assert_eq!(LogFormat::parse(Some("json")), Ok(LogFormat::Json));

        let problems = config(&[
            ("APP_BASE_URL", "http://localhost:3000"),
            ("MAIL_TRANSPORT", "log"),
            ("DATABASE_MAX_CONNECTIONS", "0"),
            ("LOG_FORMAT", "xml"),
        ])
        .unwrap_err();
        assert_eq!(problems.len(), 2, "{problems:?}");
    }

    #[test]
    fn support_and_status_links_are_optional_full_urls() {
        let local = [
            ("APP_BASE_URL", "http://localhost"),
            ("MAIL_TRANSPORT", "log"),
        ];
        let unset = config(&local).unwrap();
        assert_eq!(unset.support_url, None);
        assert_eq!(unset.status_url, None);

        let set = config(&[
            local[0],
            local[1],
            ("SUPPORT_URL", "https://help.example.com"),
            ("STATUS_URL", "https://status.example.com/"),
        ])
        .unwrap();
        assert_eq!(set.support_url.as_deref(), Some("https://help.example.com"));
        assert_eq!(
            set.status_url.as_deref(),
            Some("https://status.example.com/")
        );

        let problems = config_problems(&[
            local[0],
            local[1],
            ("SUPPORT_URL", "/support"),
            ("STATUS_URL", "mailto:ops@example.com"),
        ]);
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems[0].starts_with("SUPPORT_URL"), "{problems:?}");
    }

    #[test]
    fn billing_is_off_without_stripe_keys_and_needs_both() {
        let local = [
            ("APP_BASE_URL", "http://localhost"),
            ("MAIL_TRANSPORT", "log"),
        ];
        assert!(config(&local).unwrap().stripe.is_none());

        let set = config(&[
            local[0],
            local[1],
            ("STRIPE_SECRET_KEY", "sk_test_abc"),
            ("STRIPE_WEBHOOK_SECRET", "whsec_abc"),
        ])
        .unwrap();
        let stripe = set.stripe.unwrap();
        assert!(stripe.is_test_mode());
        assert_eq!(stripe.webhook_secret(), "whsec_abc");

        let keys = [
            ("STRIPE_SECRET_KEY", "sk_test_abc"),
            ("STRIPE_WEBHOOK_SECRET", "whsec_abc"),
        ];
        for base in [
            "http://127.0.0.1:4000",
            "http://localhost:4000",
            "https://api.stripe.com",
        ] {
            let set = config(&[
                local[0],
                local[1],
                keys[0],
                keys[1],
                ("STRIPE_API_BASE", base),
            ]);
            assert!(set.is_ok(), "{base}");
        }
        let plain = config_problems(&[
            local[0],
            local[1],
            keys[0],
            keys[1],
            ("STRIPE_API_BASE", "http://stripe.example.com"),
        ]);
        assert_eq!(plain.len(), 1, "{plain:?}");
        assert!(plain[0].starts_with("STRIPE_API_BASE"), "{plain:?}");

        let problems = config_problems(&[local[0], local[1], ("STRIPE_SECRET_KEY", "sk_live_abc")]);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].starts_with("STRIPE_SECRET_KEY"), "{problems:?}");
    }

    #[test]
    fn the_bounce_webhook_is_off_without_credentials_and_needs_both() {
        let local = [
            ("APP_BASE_URL", "http://localhost"),
            ("MAIL_TRANSPORT", "log"),
        ];
        let unset = config(&local).unwrap();
        assert!(unset.postmark_webhook.is_none());
        assert!(unset.postmark_api.is_none());

        let set = config(&[
            local[0],
            local[1],
            ("POSTMARK_WEBHOOK_USER", "hook"),
            ("POSTMARK_WEBHOOK_PASSWORD", "pass"),
            ("POSTMARK_SERVER_TOKEN", "token"),
            ("POSTMARK_API_BASE", "http://127.0.0.1:5100"),
        ])
        .unwrap();
        assert!(set.postmark_webhook.is_some());
        assert!(set.postmark_api.is_some());

        let mailer_base = config(&[
            local[0],
            local[1],
            ("POSTMARK_SERVER_TOKEN", "token"),
            ("POSTMARK_BASE_URL", "http://127.0.0.1:5200"),
        ])
        .unwrap();
        assert!(
            format!("{:?}", mailer_base.postmark_api).contains("127.0.0.1:5200"),
            "{:?}",
            mailer_base.postmark_api
        );

        let half = config_problems(&[local[0], local[1], ("POSTMARK_WEBHOOK_USER", "hook")]);
        assert_eq!(half.len(), 1, "{half:?}");
        assert!(half[0].starts_with("POSTMARK_WEBHOOK_USER"), "{half:?}");

        let plain = config_problems(&[
            local[0],
            local[1],
            ("POSTMARK_API_BASE", "http://postmark.example.com"),
        ]);
        assert_eq!(plain.len(), 1, "{plain:?}");
        assert!(plain[0].starts_with("POSTMARK_API_BASE"), "{plain:?}");
    }

    #[test]
    fn every_problem_is_reported_at_once() {
        let problems = config(&[
            ("MAIL_TRANSPORT", "carrier-pigeon"),
            ("RATE_LIMITS", "relax"),
            ("TRUSTED_PROXY_HOPS", "one"),
            ("PORT", "http"),
        ])
        .unwrap_err();

        assert_eq!(problems.len(), 5, "{problems:?}");
    }

    #[test]
    fn postmark_is_the_default_and_needs_its_settings() {
        let problems = config(&[("APP_BASE_URL", "http://localhost")]).unwrap_err();

        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(
            problems
                .iter()
                .all(|problem| problem.starts_with("POSTMARK_"))
        );
    }
}
