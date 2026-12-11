use strum::VariantArray;

use super::{Expect, Labeled, Machine, Writer};

#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr, strum::VariantArray)]
#[strum(serialize_all = "snake_case")]
pub enum ChangeState {
    Unchanged,
    Pending,
    PendingTaken,
    Changed,
    Disabled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr, strum::VariantArray)]
#[strum(serialize_all = "snake_case")]
pub enum ChangeEvent {
    Request,
    RequestTakenAddress,
    OpenLink,
    Confirm,
    AddressTakenFirst,
    LinkExpires,
    ChangePassword,
    PasswordReset,
    SignOutOthers,
    AdminSignsOut,
    AdminDisables,
}

use ChangeEvent as E;
use ChangeState as S;

pub const EMAIL_CHANGE: Machine<ChangeState, ChangeEvent> = Machine {
    name: "Email change",
    summary: "Moving an account to a new email address: asked for with the password, confirmed from a link sent to the new address.",
    states: S::VARIANTS,
    terminal: &[S::Disabled],
    events: E::VARIANTS,
    stored_in: &["users.email", "user_tokens (row)"],
    rules: &[
        OPENING_KEEPS_THE_LINK,
        NEWEST_LINK_ONLY,
        SAME_ANSWER_EITHER_WAY,
        CONFIRMING_TELLS_THE_OLD_ADDRESS,
        CONFIRMING_SIGNS_OUT_EVERYWHERE,
    ],
    writers: &[
        writer(SWITCH, "query_update_user_email", &[E::Confirm]),
        writer(SWITCH, "query_delete_user_tokens", &[E::Confirm]),
        writer(CONFIRM, "query_consume_user_token", &[E::Confirm]),
        writer(REPLACE, "query_insert_user_token", &[E::Request]),
        writer(REPLACE, "query_delete_user_tokens", &[E::Request]),
        writer(CHANGE, "query_delete_user_tokens", &[E::ChangePassword]),
        writer(
            RESET,
            "query_delete_user_tokens",
            &[E::ChangePassword, E::PasswordReset],
        ),
        writer(RESET_LINK, "query_consume_user_token", &[E::PasswordReset]),
        writer(RESET_LINK, "query_delete_user_tokens", &[E::PasswordReset]),
        writer(
            SIGN_OUT,
            "query_delete_user_tokens",
            &[E::SignOutOthers, E::AdminSignsOut],
        ),
        writer(DISABLE, "query_delete_all_user_tokens", &[E::AdminDisables]),
        writer(CLEANUP, "query_delete_expired_user_tokens", &[]),
    ],
};

const SWITCH: &str = "src/auth/actions/confirm_email.rs:switch_email";
const CONFIRM: &str = "src/auth/actions/confirm_email.rs:confirm_email_change";
const REPLACE: &str = "src/auth/links/send.rs:replace_token";
const CHANGE: &str = "src/auth/actions/change_password.rs:change_password";
const RESET: &str = "src/auth/actions/change_password.rs:after_password_change";
const RESET_LINK: &str = "src/auth/actions/link_password.rs:consume_link";
const SIGN_OUT: &str = "src/auth/links.rs:cancel_email_change";
const DISABLE: &str = "src/auth/links.rs:delete_every_link";
const CLEANUP: &str = "src/auth/links.rs:delete_stale_sign_ups";

pub const OPENING_KEEPS_THE_LINK: &str =
    "Opening the link only shows the confirm page; only the button press uses it up.";
pub const NEWEST_LINK_ONLY: &str = "Asking again replaces the link: only the newest one works.";
pub const SAME_ANSWER_EITHER_WAY: &str =
    "The request gets the same answer whether or not the new address already has an account.";
pub const CONFIRMING_TELLS_THE_OLD_ADDRESS: &str = "Confirming sends a notice to the old address.";
pub const CONFIRMING_SIGNS_OUT_EVERYWHERE: &str = "Confirming signs out every device.";

const fn writer(
    caller: &'static str,
    query: &'static str,
    events: &'static [ChangeEvent],
) -> Writer<ChangeEvent> {
    Writer {
        caller,
        query,
        events,
    }
}

pub fn expect(from: ChangeState, event: ChangeEvent) -> Expect<ChangeState> {
    use Expect::{Moves, Refused};
    match (from, event) {
        (S::Disabled, _) => Refused,
        (_, E::AdminDisables) => Moves(S::Disabled),
        (_, E::Request) => Moves(S::Pending),
        (S::Pending, E::Confirm) => Moves(S::Changed),
        (S::Pending, E::AddressTakenFirst) => Moves(S::PendingTaken),
        (
            S::Pending | S::PendingTaken,
            E::LinkExpires
            | E::ChangePassword
            | E::PasswordReset
            | E::SignOutOthers
            | E::AdminSignsOut,
        ) => Moves(S::Unchanged),
        _ => Refused,
    }
}

impl Labeled for ChangeState {
    fn label(self) -> &'static str {
        match self {
            S::Unchanged => "No change asked for",
            S::Pending => "Waiting for confirmation",
            S::PendingTaken => "Waiting, but the address was taken",
            S::Changed => "Changed",
            S::Disabled => "Account disabled",
        }
    }
}

impl Labeled for ChangeEvent {
    fn label(self) -> &'static str {
        match self {
            E::Request => "Asks to move to a free address",
            E::RequestTakenAddress => "Asks to move to an address in use",
            E::OpenLink => "Opens the link",
            E::Confirm => "Confirms from the link",
            E::AddressTakenFirst => "Someone takes the address, then they confirm",
            E::LinkExpires => "The link runs out",
            E::ChangePassword => "Changes the password",
            E::PasswordReset => "Password reset by email link",
            E::SignOutOthers => "Signs out other devices",
            E::AdminSignsOut => "Admin signs them out everywhere",
            E::AdminDisables => "Admin disables the account",
        }
    }
}

#[cfg(test)]
mod tests;
