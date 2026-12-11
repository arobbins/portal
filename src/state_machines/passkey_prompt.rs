use strum::VariantArray;

use super::{Expect, Labeled, Machine, Writer};

#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr, strum::VariantArray)]
#[strum(serialize_all = "snake_case")]
pub enum PromptState {
    Due,
    Snoozed,
    Declined,
    HasPasskey,
    HasPasskeySnoozed,
    HasPasskeyDeclined,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr, strum::VariantArray)]
#[strum(serialize_all = "snake_case")]
pub enum PromptEvent {
    SignIn,
    PickNotNow,
    PickNeverAsk,
    ThirtyDaysPass,
    AddPasskey,
    RemovePasskey,
    ResetPassword,
    ResetRemovingPasskeys,
}

use PromptEvent as E;
use PromptState as S;

pub const PASSKEY_PROMPT: Machine<PromptState, PromptEvent> = Machine {
    name: "Passkey prompt",
    summary: "Whether a password sign-in offers to add a passkey: until the person adds one, says \"Not now\" (30 days) or \"Don't ask again\".",
    states: S::VARIANTS,
    terminal: &[],
    events: E::VARIANTS,
    stored_in: &["users.passkey_prompt_after", "user_passkeys (row)"],
    rules: &[
        PROMPT_ONLY_WHEN_DUE,
        RESETS_NEVER_PROMPT,
        ANSWERS_ARE_RECORDED,
        PAGE_ONLY_WHEN_DUE,
    ],
    writers: &[
        writer(ANSWER, "query_snooze_passkey_prompt", &[E::PickNotNow]),
        writer(ANSWER, "query_decline_passkey_prompt", &[E::PickNeverAsk]),
        writer(
            "src/passkeys/actions/prompt.rs:never_prompt_for_passkeys",
            "query_decline_passkey_prompt",
            &[],
        ),
        writer(
            "src/passkeys/actions/registration.rs:save_passkey",
            "query_insert_passkey",
            &[E::AddPasskey],
        ),
        writer(
            "src/passkeys/actions/manage.rs:remove_passkey",
            "query_delete_passkey",
            &[E::RemovePasskey],
        ),
        writer(
            "src/passkeys/lifecycle.rs:remove_every_passkey",
            "query_delete_all_passkeys",
            &[E::ResetRemovingPasskeys],
        ),
    ],
};

const ANSWER: &str = "src/passkeys/actions/prompt.rs:answer_passkey_prompt";

pub const PROMPT_ONLY_WHEN_DUE: &str = "A password sign-in shows the prompt exactly when it's due.";
pub const RESETS_NEVER_PROMPT: &str =
    "Signing in by resetting the password never shows the prompt.";
pub const ANSWERS_ARE_RECORDED: &str =
    "An answer that counts records one account event; an ignored one records none.";
pub const PAGE_ONLY_WHEN_DUE: &str = "The prompt page only opens while the prompt is due.";

const NO_PASSKEY: &str = "There's no passkey to remove.";

const fn writer(
    caller: &'static str,
    query: &'static str,
    events: &'static [PromptEvent],
) -> Writer<PromptEvent> {
    Writer {
        caller,
        query,
        events,
    }
}

pub fn expect(from: PromptState, event: PromptEvent) -> Expect<PromptState> {
    use Expect::{Moves, Refused, Unreachable};
    match (from, event) {
        (S::Due, E::PickNotNow) => Moves(S::Snoozed),
        (S::Due, E::PickNeverAsk) => Moves(S::Declined),
        (S::Snoozed, E::ThirtyDaysPass) => Moves(S::Due),
        (S::HasPasskeySnoozed, E::ThirtyDaysPass) => Moves(S::HasPasskey),
        (S::Due, E::AddPasskey) => Moves(S::HasPasskey),
        (S::Snoozed, E::AddPasskey) => Moves(S::HasPasskeySnoozed),
        (S::Declined, E::AddPasskey) => Moves(S::HasPasskeyDeclined),
        (S::HasPasskey, E::RemovePasskey) => Moves(S::Due),
        (S::HasPasskeySnoozed, E::RemovePasskey) => Moves(S::Snoozed),
        (S::HasPasskeyDeclined, E::RemovePasskey) => Moves(S::Declined),
        (_, E::RemovePasskey) => Unreachable(NO_PASSKEY),
        (S::HasPasskey, E::ResetRemovingPasskeys) => Moves(S::Due),
        (S::HasPasskeySnoozed, E::ResetRemovingPasskeys) => Moves(S::Snoozed),
        (S::HasPasskeyDeclined, E::ResetRemovingPasskeys) => Moves(S::Declined),
        _ => Refused,
    }
}

impl Labeled for PromptState {
    fn label(self) -> &'static str {
        match self {
            S::Due => "Due",
            S::Snoozed => "Snoozed for 30 days",
            S::Declined => "Declined for good",
            S::HasPasskey => "Has a passkey",
            S::HasPasskeySnoozed => "Has a passkey, snoozed before",
            S::HasPasskeyDeclined => "Has a passkey, declined before",
        }
    }
}

impl Labeled for PromptEvent {
    fn label(self) -> &'static str {
        match self {
            E::SignIn => "Signs in with the password",
            E::PickNotNow => "Picks \"Not now\"",
            E::PickNeverAsk => "Picks \"Don't ask again\"",
            E::ThirtyDaysPass => "The snooze runs out",
            E::AddPasskey => "Adds a passkey",
            E::RemovePasskey => "Removes every passkey",
            E::ResetPassword => "Signs in through a reset link",
            E::ResetRemovingPasskeys => "Resets the password, removing every passkey",
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod limits {
    use super::*;
    use crate::passkeys::actions::PROMPT_SNOOZE_DAYS;

    #[test]
    fn the_snooze_in_the_labels_matches_the_limit() {
        let days = format!("{PROMPT_SNOOZE_DAYS} days");
        assert!(PASSKEY_PROMPT.summary.contains(&days));
        assert!(S::Snoozed.label().contains(&days));
    }
}
