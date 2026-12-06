use strum::VariantArray;

use super::{Expect, Labeled, Machine, Writer};

#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr, strum::VariantArray)]
#[strum(serialize_all = "snake_case")]
pub enum ProofState {
    None,
    Fresh,
    Stale,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr, strum::VariantArray)]
#[strum(serialize_all = "snake_case")]
pub enum ProofEvent {
    ConfirmWithPasskey,
    UseIt,
    UseItAndFail,
    WaitSixMinutes,
    ChangePassword,
    RemoveAPasskey,
    SignOutAndIn,
    SignInAsSomeoneElse,
}

use ProofEvent as E;
use ProofState as S;

pub const PASSKEY_REAUTH: Machine<ProofState, ProofEvent> = Machine {
    name: "Passkey reauth grant",
    summary: "The proof a passkey confirmation leaves in the session, which lets the next sensitive action skip the password.",
    states: S::VARIANTS,
    terminal: &[],
    events: E::VARIANTS,
    stored_in: &["session:PASSKEY_REAUTH"],
    rules: &[ONLY_FRESH_SKIPS_THE_PASSWORD, ONE_ACTION_PER_PROOF],
    writers: &[
        writer(
            "src/passkeys/actions/verify.rs:finish_passkey_verification",
            "grant_passkey_reauth",
            &[E::ConfirmWithPasskey],
        ),
        writer(
            WITH_PROOF,
            "take_passkey_proof",
            &[E::UseIt, E::RemoveAPasskey],
        ),
        writer(WITH_PROOF, "return_passkey_proof", &[E::UseItAndFail]),
    ],
};

const WITH_PROOF: &str = "src/auth/pages/passkey_proof.rs:with_passkey_proof";

pub const ONLY_FRESH_SKIPS_THE_PASSWORD: &str =
    "A sensitive action goes through without a password only with a fresh proof.";
pub const ONE_ACTION_PER_PROOF: &str =
    "A proof covers one successful action; the next one needs a new confirmation.";

const fn writer(
    caller: &'static str,
    query: &'static str,
    events: &'static [ProofEvent],
) -> Writer<ProofEvent> {
    Writer {
        caller,
        query,
        events,
    }
}

pub fn expect(from: ProofState, event: ProofEvent) -> Expect<ProofState> {
    use Expect::{Moves, Refused};
    match (from, event) {
        (_, E::ConfirmWithPasskey) => Moves(S::Fresh),
        (S::None, _) => Refused,
        (S::Fresh, E::UseItAndFail) => Refused,
        (S::Fresh, E::WaitSixMinutes | E::ChangePassword) => Moves(S::Stale),
        (S::Stale, E::WaitSixMinutes | E::ChangePassword) => Refused,
        (
            _,
            E::UseIt
            | E::UseItAndFail
            | E::RemoveAPasskey
            | E::SignOutAndIn
            | E::SignInAsSomeoneElse,
        ) => Moves(S::None),
    }
}

impl Labeled for ProofState {
    fn label(self) -> &'static str {
        match self {
            S::None => "No proof",
            S::Fresh => "Fresh proof",
            S::Stale => "Stale proof",
        }
    }
}

impl Labeled for ProofEvent {
    fn label(self) -> &'static str {
        match self {
            E::ConfirmWithPasskey => "Confirms with a passkey",
            E::UseIt => "Changes email without a password",
            E::UseItAndFail => "Tries a change that fails",
            E::WaitSixMinutes => "Waits six minutes",
            E::ChangePassword => "Changes the password",
            E::RemoveAPasskey => "Removes a passkey",
            E::SignOutAndIn => "Signs out and back in",
            E::SignInAsSomeoneElse => "Signs in as someone else here",
        }
    }
}

#[cfg(test)]
mod tests;
