use axum::http::HeaderMap;

use crate::web::{CookieAttributes, cookie_header, read_cookie};

pub const THEME_COOKIE: &str = "theme";
const ONE_YEAR_SECONDS: i64 = 60 * 60 * 24 * 365;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Theme {
    Light,
    #[default]
    Dark,
    System,
}

impl Theme {
    pub const ALL: [Theme; 3] = [Theme::Light, Theme::Dark, Theme::System];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::System => "system",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Light => "Light",
            Self::Dark => "Dark",
            Self::System => "System",
        }
    }

    pub fn color_scheme(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::System => "light dark",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|theme| theme.as_str() == slug)
    }

    pub fn from_headers(headers: &HeaderMap) -> Self {
        read_cookie(headers, THEME_COOKIE)
            .and_then(Self::from_slug)
            .unwrap_or_default()
    }

    pub fn set_cookie(self) -> String {
        cookie_header(
            THEME_COOKIE,
            self.as_str(),
            CookieAttributes {
                max_age_seconds: ONE_YEAR_SECONDS,
                http_only: false,
                secure: false,
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::{HeaderValue, header::COOKIE};

    fn headers_with_cookie(cookie: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(COOKIE, HeaderValue::from_str(cookie).unwrap());
        headers
    }

    #[test]
    fn defaults_to_dark_without_cookie() {
        assert_eq!(Theme::from_headers(&HeaderMap::new()), Theme::Dark);
    }

    #[test]
    fn reads_theme_among_other_cookies() {
        let headers = headers_with_cookie("id=abc; theme=light; other=1");
        assert_eq!(Theme::from_headers(&headers), Theme::Light);
    }

    #[test]
    fn ignores_unknown_values() {
        let headers = headers_with_cookie("theme=purple");
        assert_eq!(Theme::from_headers(&headers), Theme::Dark);
    }
}
