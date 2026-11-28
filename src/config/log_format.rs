use std::env;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFormat {
    Text,
    Json,
}

impl LogFormat {
    pub const KEY: &'static str = "LOG_FORMAT";

    pub fn parse(value: Option<&str>) -> Result<Self, String> {
        match value {
            None | Some("text") => Ok(Self::Text),
            Some("json") => Ok(Self::Json),
            Some(other) => Err(format!("LOG_FORMAT must be text or json (got `{other}`)")),
        }
    }

    pub fn from_env() -> Self {
        let value = env::var(Self::KEY).ok().filter(|value| !value.is_empty());
        Self::parse(value.as_deref()).unwrap_or(Self::Text)
    }
}
