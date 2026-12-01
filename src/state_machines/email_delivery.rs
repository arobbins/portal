use super::{Expect, Labeled, Machine, Writer};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryState {
    Ok,
    Bouncing,
    ReportedAsSpam,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryEvent {
    HardBounce,
    SpamComplaint,
    SoftBounce,
    Replayed,
    Forged,
    OtherAddressBounces,
    TriesAgain,
    ConfirmsNewAddress,
}

use DeliveryEvent as E;
use DeliveryState as S;

const MARK: &str = "src/deliverability/actions/webhook.rs:mark";

pub const EMAIL_DELIVERY: Machine<DeliveryState, DeliveryEvent> = Machine {
    name: "Email delivery",
    summary: "Whether email still reaches an account's address: Postmark reports a hard bounce or a spam complaint; Try again or a new address clears it.",
    states: &[S::Ok, S::Bouncing, S::ReportedAsSpam],
    terminal: &[],
    events: &[
        E::HardBounce,
        E::SpamComplaint,
        E::SoftBounce,
        E::Replayed,
        E::Forged,
        E::OtherAddressBounces,
        E::TriesAgain,
        E::ConfirmsNewAddress,
    ],
    stored_in: &["email_deliverability", "email_deliverability.*"],
    rules: &[
        ONE_EVENT_PER_CHANGE,
        ALERTS_ONLY_WHEN_OK,
        LATEST_BOUNCE_KEPT,
    ],
    writers: &[
        Writer {
            caller: MARK,
            query: "query_mark_email_undeliverable",
            events: &[E::HardBounce, E::SpamComplaint],
        },
        Writer {
            caller: MARK,
            query: "query_update_email_mark_bounce",
            events: &[E::HardBounce],
        },
        Writer {
            caller: "src/deliverability/actions/reactivate.rs:reactivate_email",
            query: "query_delete_email_mark_by_bounce",
            events: &[E::TriesAgain],
        },
        Writer {
            caller: "src/deliverability/actions/reactivate.rs:follow_email_change",
            query: "query_delete_email_mark",
            events: &[E::ConfirmsNewAddress],
        },
    ],
};

pub const ONE_EVENT_PER_CHANGE: &str =
    "Each change of state logs exactly one email delivery event; anything else logs none.";
pub const ALERTS_ONLY_WHEN_OK: &str =
    "A sign-in from a new browser emails an alert only while the address is Ok.";
pub const LATEST_BOUNCE_KEPT: &str = "While bouncing, the stored bounce is the latest hard bounce Postmark reported, so Try again reactivates that one.";

pub fn expect(from: DeliveryState, event: DeliveryEvent) -> Expect<DeliveryState> {
    use Expect::{Moves, Refused};
    match (from, event) {
        (S::Ok, E::HardBounce) => Moves(S::Bouncing),
        (S::Ok | S::Bouncing, E::SpamComplaint) => Moves(S::ReportedAsSpam),
        (S::Bouncing, E::TriesAgain) => Moves(S::Ok),
        (S::Bouncing | S::ReportedAsSpam, E::ConfirmsNewAddress) => Moves(S::Ok),
        (S::Bouncing | S::ReportedAsSpam, E::HardBounce)
        | (S::ReportedAsSpam, E::SpamComplaint | E::TriesAgain)
        | (S::Ok, E::TriesAgain | E::ConfirmsNewAddress)
        | (_, E::SoftBounce | E::Replayed | E::Forged | E::OtherAddressBounces) => Refused,
    }
}

impl Labeled for DeliveryState {
    fn id(self) -> &'static str {
        match self {
            S::Ok => "ok",
            S::Bouncing => "bouncing",
            S::ReportedAsSpam => "reported_as_spam",
        }
    }

    fn label(self) -> &'static str {
        match self {
            S::Ok => "Ok",
            S::Bouncing => "Bouncing",
            S::ReportedAsSpam => "Reported as spam",
        }
    }
}

impl Labeled for DeliveryEvent {
    fn id(self) -> &'static str {
        match self {
            E::HardBounce => "hard_bounce",
            E::SpamComplaint => "spam_complaint",
            E::SoftBounce => "soft_bounce",
            E::Replayed => "replayed",
            E::Forged => "forged",
            E::OtherAddressBounces => "other_address_bounces",
            E::TriesAgain => "tries_again",
            E::ConfirmsNewAddress => "confirms_new_address",
        }
    }

    fn label(self) -> &'static str {
        match self {
            E::HardBounce => "Postmark reports a hard bounce",
            E::SpamComplaint => "Postmark reports a spam complaint",
            E::SoftBounce => "Postmark reports a soft bounce",
            E::Replayed => "Postmark sends an earlier report again",
            E::Forged => "A hard bounce arrives with the wrong credentials",
            E::OtherAddressBounces => {
                "A hard bounce arrives for an address that isn't the account's"
            }
            E::TriesAgain => "Clicks Try again",
            E::ConfirmsNewAddress => "Confirms a new email address",
        }
    }
}

#[cfg(test)]
mod tests;
