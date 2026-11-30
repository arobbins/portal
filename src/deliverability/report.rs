use serde_json::Value;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use super::model::UndeliverableReason;
use crate::email::parse_email;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostmarkReport {
    pub bounce_id: i64,
    pub email: String,
    pub kind: ReportKind,
    pub at: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportKind {
    Undeliverable(UndeliverableReason),
    Other,
}

pub fn parse_report(payload: &[u8]) -> Option<PostmarkReport> {
    let report: Value = serde_json::from_slice(payload).ok()?;
    let bounce_id = report["ID"].as_i64()?;
    let email = report["Email"].as_str().and_then(parse_email)?;
    let at = report["BouncedAt"]
        .as_str()
        .and_then(|at| OffsetDateTime::parse(at, &Rfc3339).ok());
    Some(PostmarkReport {
        bounce_id,
        email,
        kind: kind_of(&report),
        at,
    })
}

fn kind_of(report: &Value) -> ReportKind {
    let record = report["RecordType"].as_str();
    let kind = report["Type"].as_str();
    match (record, kind) {
        (Some("SpamComplaint"), _) | (Some("Bounce"), Some("SpamComplaint")) => {
            ReportKind::Undeliverable(UndeliverableReason::SpamComplaint)
        }
        (Some("Bounce"), Some("HardBounce")) => {
            ReportKind::Undeliverable(UndeliverableReason::HardBounce)
        }
        _ => ReportKind::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn report(record: &str, kind: &str) -> Vec<u8> {
        json!({
            "RecordType": record, "Type": kind, "ID": 42, "Email": " Ada@Example.TEST ",
            "BouncedAt": "2026-11-29T10:00:00Z", "Description": "<script>ignored</script>",
        })
        .to_string()
        .into_bytes()
    }

    #[test]
    fn hard_bounces_and_spam_complaints_are_undeliverable_and_nothing_else_is() {
        let hard = parse_report(&report("Bounce", "HardBounce")).unwrap();
        assert_eq!(
            hard.kind,
            ReportKind::Undeliverable(UndeliverableReason::HardBounce)
        );
        assert_eq!(hard.email, "ada@example.test");
        assert_eq!(hard.bounce_id, 42);
        assert!(hard.at.is_some());

        let spam = parse_report(&report("SpamComplaint", "SpamComplaint")).unwrap();
        assert_eq!(
            spam.kind,
            ReportKind::Undeliverable(UndeliverableReason::SpamComplaint)
        );
        for (record, kind) in [
            ("Bounce", "SoftBounce"),
            ("Bounce", "Transient"),
            ("Delivery", "HardBounce"),
        ] {
            assert_eq!(
                parse_report(&report(record, kind)).unwrap().kind,
                ReportKind::Other
            );
        }
    }

    #[test]
    fn a_report_without_an_id_or_a_usable_address_is_unreadable() {
        assert!(parse_report(b"not json").is_none());
        assert!(
            parse_report(
                br#"{"RecordType":"Bounce","Type":"HardBounce","Email":"a@example.test"}"#
            )
            .is_none()
        );
        assert!(
            parse_report(br#"{"RecordType":"Bounce","Type":"HardBounce","ID":1,"Email":"nobody"}"#)
                .is_none()
        );
    }
}
