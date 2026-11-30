use time::Date;
use time::macros::date;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TermsVersion(Date);

pub const CURRENT_TERMS: TermsVersion = TermsVersion(date!(2026 - 11 - 29));

impl TermsVersion {
    pub fn parse(version: &str) -> Option<Self> {
        [CURRENT_TERMS]
            .into_iter()
            .find(|known| known.name() == version)
    }

    pub fn of(date: Date) -> Self {
        Self(date)
    }

    pub fn date(self) -> Date {
        self.0
    }

    pub fn name(self) -> String {
        self.0.to_string()
    }

    pub fn written_out(self) -> String {
        jiff::civil::Date::new(
            self.0.year() as i16,
            u8::from(self.0.month()) as i8,
            self.0.day() as i8,
        )
        .map(|date| date.strftime("%B %-d, %Y").to_string())
        .unwrap_or_else(|_| self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_current_version_is_named_by_its_date() {
        assert_eq!(CURRENT_TERMS.name(), "2026-11-29");
        assert_eq!(CURRENT_TERMS.written_out(), "November 29, 2026");
        assert_eq!(TermsVersion::parse("2026-11-29"), Some(CURRENT_TERMS));
        assert_eq!(TermsVersion::parse("2025-01-01"), None);
    }
}
