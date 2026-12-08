use serde::{Deserialize, Serialize};
use strum::EnumMessage;
use topcoat::{
    Result,
    context::Cx,
    runtime::{Signal, signal},
    view::{View, component, view},
};
use tower_sessions::Session;

use crate::components::toaster::{NO_TOAST, toaster};
use crate::components::tone::Tone;
use crate::web::{mark_toast_open, session};

pub const SESSION_FLASH: &str = "flash";

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    strum::IntoStaticStr,
    strum::EnumMessage,
)]
#[cfg_attr(test, derive(strum::EnumIter))]
#[strum(serialize_all = "kebab-case")]
pub enum Flash {
    #[strum(message = "Check your email to confirm your registration.")]
    RegistrationSent,
    #[strum(message = "Profile saved.")]
    ProfileSaved,
    #[strum(message = "Your email is confirmed. Welcome!")]
    EmailConfirmed,
    #[strum(
        message = "Check your new inbox for a link to confirm the change. Your email stays the same until you do."
    )]
    EmailChangeSent,
    #[strum(message = "Your email has been changed.")]
    EmailChanged,
    #[strum(message = "The other account's email has been changed.")]
    OtherEmailChanged,
    #[strum(
        message = "If an account exists for that email, we've sent a link to reset your password."
    )]
    ResetLinkSent,
    #[strum(message = "Your password has been reset.")]
    PasswordReset,
    #[strum(message = "Your password has been changed. Your other devices have been signed out.")]
    PasswordChanged,
    #[strum(message = "Passkey added. You can now use it to sign in.")]
    PasskeyAdded,
    #[strum(message = "Passkey renamed.")]
    PasskeyRenamed,
    #[strum(message = "Passkey removed.")]
    PasskeyRemoved,
    #[strum(message = "That device has been signed out.")]
    DeviceSignedOut,
    #[strum(message = "Your other devices have been signed out.")]
    OtherDevicesSignedOut,
    #[strum(message = "API token revoked. Apps using it can no longer sign in.")]
    ApiTokenRevoked,
    #[strum(message = "App disconnected. It can no longer use your account.")]
    AppDisconnected,
    #[strum(message = "Your account has been deleted. You've been signed out everywhere.")]
    AccountDeleted,
    #[strum(message = "Account disabled. They've been signed out everywhere.")]
    UserDisabled,
    #[strum(message = "Account enabled. They can sign in again.")]
    UserEnabled,
    #[strum(message = "They've been signed out of every device.")]
    UserSignedOut,
    #[strum(message = "A new confirmation email is on its way.")]
    VerificationResent,
    #[strum(message = "The account has been deleted.")]
    UserDeleted,
    #[strum(message = "Marked fixed.")]
    ApiProblemFixed,
    #[strum(message = "Time zone saved.")]
    TimeZoneSaved,
    #[strum(message = "Notification settings saved.")]
    NotificationsSaved,
    #[strum(message = "Newsletter preferences saved.")]
    NewslettersSaved,
    #[strum(message = "Two-factor authentication is off.")]
    TwoFactorDisabled,
    #[strum(message = "Checkout cancelled. You haven't been charged.")]
    CheckoutCancelled,
    #[strum(message = "We'll send to your address again.")]
    EmailReactivated,
}

impl Flash {
    pub fn name(self) -> &'static str {
        self.into()
    }

    pub fn message(self) -> &'static str {
        self.get_message().unwrap_or_default()
    }
}

pub fn flash_toast(cx: &Cx, flash: Option<Flash>) -> Signal<String> {
    if flash.is_some() {
        mark_toast_open(cx);
    }
    let name = flash.map_or(NO_TOAST, Flash::name);
    signal(cx, move || name.to_string())
}

#[component]
pub async fn flash_toasts(
    cx: &Cx,
    toast: &Signal<String>,
    flashes: &'static [Flash],
    #[default] taken: Option<Flash>,
) -> Result<impl View> {
    let taken = taken.filter(|flash| !flashes.contains(flash));
    let shown: Vec<Flash> = flashes.iter().copied().chain(taken).collect();

    Ok(view! {
        #[key(flash.name())]
        for flash in shown {
            toaster(
                toast: toast,
                name: flash.name(),
                tone: Tone::Success,
                (flash.message())
            )
        }
    })
}

pub async fn set_flash(session: &Session, flash: Flash) -> Result<()> {
    session.insert(SESSION_FLASH, flash).await?;
    Ok(())
}

pub async fn take_flash(cx: &Cx, accepted: &[Flash]) -> Result<Option<Flash>> {
    let session = session(cx)?;
    let Some(flash) = session.get::<Flash>(SESSION_FLASH).await? else {
        return Ok(None);
    };

    if !accepted.contains(&flash) {
        return Ok(None);
    }

    session.remove::<Flash>(SESSION_FLASH).await?;
    Ok(Some(flash))
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use strum::IntoEnumIterator;

    use super::*;

    #[test]
    fn every_flash_has_a_message_and_its_own_kebab_case_name() {
        let names: HashSet<&str> = Flash::iter().map(Flash::name).collect();

        assert_eq!(names.len(), Flash::iter().count());
        for flash in Flash::iter() {
            assert!(!flash.message().is_empty(), "{}", flash.name());
        }
        assert_eq!(Flash::TwoFactorDisabled.name(), "two-factor-disabled");
        assert_eq!(Flash::ProfileSaved.message(), "Profile saved.");
    }
}
