use time::{Date, OffsetDateTime};

use super::version::TermsVersion;

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum TermsRecordKind {
    Agreed,
    Shown,
}

impl TermsRecordKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Agreed => "agreed",
            Self::Shown => "shown",
        }
    }

    pub fn verb(self) -> &'static str {
        match self {
            Self::Agreed => "agreed to",
            Self::Shown => "shown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TermsRecord {
    pub version: Date,
    pub kind: TermsRecordKind,
    pub recorded_at: OffsetDateTime,
}

impl TermsRecord {
    pub fn version(&self) -> TermsVersion {
        TermsVersion::of(self.version)
    }
}
