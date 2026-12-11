use topcoat::{
    Result,
    context::Cx,
    router::href,
    runtime::{Event, signal},
    view::{View, attributes, component, view},
};

use super::authorize_route::{DECISION_FIELD, DENY, SCOPE_FIELD, authorize_submit};
use super::signed_in_as::signed_in_as;
use crate::action::{ActionProblem, ID_FIELD};
use crate::api::scope::ApiScope;
use crate::auth::pages::reauth_field::reauth_field;
use crate::components::badge::badge;
use crate::components::button::{ButtonType, ButtonVariant, button};
use crate::components::form::{
    Choice, FormVariant, checkbox_group, form, form_actions, form_error,
};
use crate::components::panel::{PanelMark, PanelTextVariant, panel, panel_header, panel_text};
use crate::components::tone::Tone;
use crate::oauth::actions::ConnectProblem;

const DENY_FORM: &str = "deny-app";
const WRITE_SUFFIX: &str = ":write";

pub struct Approval {
    pub request: String,
    pub name: String,
    pub return_host: String,
    pub scopes: Vec<ApiScope>,
    pub account: String,
}

#[component]
pub async fn approval_form(
    cx: &Cx,
    approval: &Approval,
    problem: Option<ConnectProblem>,
) -> Result<impl View> {
    let action = href!(authorize_submit).resolve(cx);
    let is_submitting = signal(cx, || false);

    Ok(view! {
        <section class="l-contain">
            panel(
                app_identity(approval: approval)
                form(
                    submitting: Some(&is_submitting),
                    variant: FormVariant::Panel,
                    attrs: attributes! { method="post" action=(action.as_str()) },
                    <input
                        type="hidden"
                        name=(ID_FIELD)
                        value=(approval.request.as_str())
                    >
                    scope_fields(scopes: &approval.scopes)
                    if let Some(problem) = problem {
                        form_error((problem.message()))
                    }
                    form_actions(
                        button(
                            button_type: ButtonType::Submit,
                            busy: $(is_submitting.get()),
                            "Allow access"
                        )
                        button(
                            variant: ButtonVariant::Secondary,
                            button_type: ButtonType::Submit,
                            attrs: attributes! { form=(DENY_FORM) },
                            "Deny"
                        )
                    )
                )
                signed_in_as(account: &approval.account)
            )
            <form id=(DENY_FORM) method="post" action=(action.as_str()) hidden="">
                <input type="hidden" name=(ID_FIELD) value=(approval.request.as_str())>
                <input type="hidden" name=(DECISION_FIELD) value=(DENY)>
            </form>
        </section>
    })
}

#[component]
async fn scope_fields(cx: &Cx, scopes: &[ApiScope]) -> Result<impl View> {
    let options: Vec<Choice<'_>> = scopes
        .iter()
        .map(|scope| Choice {
            value: scope.as_str(),
            label: scope.choice_label(),
        })
        .collect();
    let checked: Vec<&str> = scopes.iter().map(|scope| scope.as_str()).collect();
    let writes = scopes.iter().filter(|scope| scope.can_write()).count();
    let ticked_writes = signal(cx, || writes);

    Ok(view! {
        if options.is_empty() {
            <p>"It isn't asking to read or change anything in your account."</p>
        } else {
            <div
                @change=$(|e: Event| {
                    if e.target.value.ends_with(WRITE_SUFFIX) {
                        if e.target.checked {
                            ticked_writes.set(ticked_writes.get() + 1);
                        } else {
                            ticked_writes.set(ticked_writes.get() - 1);
                        }
                    }
                })
            >
                checkbox_group(
                    legend: "Allow it to",
                    id: "scopes",
                    name: SCOPE_FIELD,
                    options: &options,
                    checked: &checked
                )
            </div>
        }
        if writes > 0 {
            <fieldset
                class="p-authorize__reauth"
                :hidden=$(ticked_writes.get() == 0)
                :disabled=$(ticked_writes.get() == 0)
            >
                reauth_field(id: "current-password")
            </fieldset>
        }
    })
}

#[component]
async fn app_identity(cx: &Cx, approval: &Approval) -> Result<impl View> {
    let heading = format!("Connect {}", approval.name);

    Ok(view! {
        panel_header(
            heading: &heading,
            mark: Some(PanelMark::Connection(&approval.name)),
            panel_text(
                <strong>(approval.name.as_str())</strong>
                " "
                badge(tone: Tone::Warning, "Unverified name")
            )
            panel_text(
                "Returns to "
                <strong>(approval.return_host.as_str())</strong>
            )
            panel_text(
                variant: PanelTextVariant::Fine,
                "Only allow apps you trust. It can use your account within what you allow until you disconnect it on the Developer tab."
            )
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_live_password_toggle_knows_which_scopes_write() {
        for scope in ApiScope::ALL {
            assert_eq!(
                scope.as_str().ends_with(WRITE_SUFFIX),
                scope.can_write(),
                "{scope:?}"
            );
        }
    }
}
