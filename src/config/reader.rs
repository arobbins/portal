use url::Url;

pub(super) struct Reader<'a> {
    pub(super) get: &'a dyn Fn(&str) -> Option<String>,
    pub(super) problems: Vec<String>,
}

impl<'a> Reader<'a> {
    pub(super) fn new(get: &'a dyn Fn(&str) -> Option<String>) -> Self {
        Self {
            get,
            problems: Vec::new(),
        }
    }

    pub(super) fn optional(&self, key: &str) -> Option<String> {
        (self.get)(key)
    }

    pub(super) fn require(&mut self, key: &str, why: &str) -> String {
        self.optional(key).unwrap_or_else(|| {
            self.problems.push(format!("{key} must be set {why}"));
            String::new()
        })
    }

    pub(super) fn optional_url(&mut self, key: &str) -> Option<String> {
        let raw = self.optional(key)?;
        match Url::parse(&raw) {
            Ok(url) if matches!(url.scheme(), "http" | "https") => Some(raw),
            _ => {
                self.problems
                    .push(format!("{key} must be a full http(s) URL (got `{raw}`)"));
                None
            }
        }
    }

    pub(super) fn parse_optional<T: std::str::FromStr>(
        &mut self,
        key: &str,
        what: &str,
    ) -> Option<T> {
        let raw = self.optional(key)?;
        let parsed = raw.parse::<T>().ok();
        if parsed.is_none() {
            self.problems
                .push(format!("{key} must be {what} (got `{raw}`)"));
        }
        parsed
    }
}
