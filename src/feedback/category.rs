use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    JsonSchema,
    sqlx::Type,
    strum::IntoStaticStr,
)]
#[strum(serialize_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum FeedbackCategory {
    ConfusingDocs,
    UnexpectedError,
    MissingCapability,
    WrongSchema,
    Other,
}

impl FeedbackCategory {
    #[cfg(test)]
    pub const ALL: [Self; 5] = [
        Self::ConfusingDocs,
        Self::UnexpectedError,
        Self::MissingCapability,
        Self::WrongSchema,
        Self::Other,
    ];

    pub fn as_str(self) -> &'static str {
        self.into()
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::ConfusingDocs => "Confusing docs",
            Self::UnexpectedError => "Unexpected error",
            Self::MissingCapability => "Missing capability",
            Self::WrongSchema => "Wrong schema",
            Self::Other => "Other",
        }
    }
}
