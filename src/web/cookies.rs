use axum::http::{HeaderMap, header::COOKIE};

pub struct CookieAttributes {
    pub max_age_seconds: i64,
    pub http_only: bool,
    pub secure: bool,
}

pub fn read_cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value)
}

pub fn cookie_header(name: &str, value: &str, attributes: CookieAttributes) -> String {
    let http_only = if attributes.http_only {
        "; HttpOnly"
    } else {
        ""
    };
    let secure = if attributes.secure { "; Secure" } else { "" };
    format!(
        "{name}={value}; Path=/; Max-Age={}{http_only}; SameSite=Lax{secure}",
        attributes.max_age_seconds
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    #[test]
    fn reads_a_cookie_from_any_cookie_header() {
        let mut headers = HeaderMap::new();
        headers.append(COOKIE, HeaderValue::from_static("a=1; b=2"));
        headers.append(COOKIE, HeaderValue::from_static("c=3"));
        assert_eq!(read_cookie(&headers, "b"), Some("2"));
        assert_eq!(read_cookie(&headers, "c"), Some("3"));
        assert_eq!(read_cookie(&headers, "d"), None);
    }

    #[test]
    fn builds_the_set_cookie_value() {
        let attributes = CookieAttributes {
            max_age_seconds: 60,
            http_only: true,
            secure: true,
        };
        assert_eq!(
            cookie_header("k", "v", attributes),
            "k=v; Path=/; Max-Age=60; HttpOnly; SameSite=Lax; Secure"
        );
    }
}
