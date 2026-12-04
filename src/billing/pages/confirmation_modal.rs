use topcoat::{
    Result,
    context::Cx,
    runtime::Event,
    view::{View, ViewExt, attributes, component, view},
};

use super::payment_confirmation::{
    CONFIRM_MODAL, CONTINUE_ID, Confirmation, Stage, confirmation_opener, unlock_marker,
};
use crate::components::button::button;
use crate::components::icon::{IconName, icon};
use crate::components::label::{LabelSize, label};
use crate::components::modal::modal;
use crate::components::status_mark::status_mark;
use crate::entitlement::Feature;

const HEADING_ID: &str = "payment-confirmation-heading";
const CONFIRMING_TEXT: &str = "Confirming your payment…";
const THANKS_TEXT: &str = "Thanks for upgrading.";
const WAITING_TEXT: &str = "Payment received";
const STILL_WAITING_TEXT: &str = "Your payment went through. Your plan will update shortly.";
const UNLOCKED_TEXT: &str = "What's unlocked";
const BODY_CLASS: &str = "p-billing__confirmation-body";
const CONFIRMED_BODY_CLASS: &str =
    "p-billing__confirmation-body p-billing__confirmation-body--is-confirmed";

#[component]
pub async fn confirmation_modal(cx: &Cx, confirmation: &Confirmation) -> Result<impl View> {
    let stage = &confirmation.stage;
    let confirming = Stage::Confirming.name();
    let confirmed = Stage::Confirmed.name();
    let waiting = Stage::Waiting.name();
    let dismissed = Stage::Dismissed.name();

    Ok(view! {
        confirmation_opener(confirmation: confirmation)
        modal(
            id: CONFIRM_MODAL,
            heading: "",
            labelled_by: HEADING_ID.to_string(),
            attrs: attributes! {
                @close=$(|_e: Event| {
                    if stage.get() == confirming {
                        stage.set(dismissed.clone());
                    }
                })
            },
            <div role="status" class="p-billing__confirmation-status">
                <div
                    class="p-billing__confirmation-mark"
                    :hidden=$(stage.get() == waiting)
                >
                    status_mark(done: $(stage.get() == confirmed))
                </div>
                <div
                    :class=$(if stage.get() == confirmed {
                        CONFIRMED_BODY_CLASS
                    } else {
                        BODY_CLASS
                    })
                >
                    confirmation_text(confirmation: confirmation)
                    unlocked_features(confirmation: confirmation)
                </div>
            </div>
            confirmation_actions(confirmation: confirmation)
        )
    }
    .boxed())
}

#[component]
async fn confirmation_text(cx: &Cx, confirmation: &Confirmation) -> Result<impl View> {
    let Confirmation { stage, arrival, .. } = confirmation;
    let confirming = Stage::Confirming.name();
    let confirmed = Stage::Confirmed.name();
    let waiting = Stage::Waiting.name();

    Ok(view! {
        <h2 id=(HEADING_ID) class="p-billing__confirmation-heading">
            $(if stage.get() == confirming {
                CONFIRMING_TEXT.to_owned()
            } else if stage.get() == confirmed {
                arrival.read().heading.to_owned()
            } else if stage.get() == waiting {
                WAITING_TEXT.to_owned()
            } else {
                "".to_owned()
            })
        </h2>
        <p class="p-billing__confirmation-line">
            $(if stage.get() == confirmed {
                THANKS_TEXT
            } else if stage.get() == waiting {
                STILL_WAITING_TEXT
            } else {
                ""
            })
        </p>
        <p class="p-billing__confirmation-renews" :hidden=$(stage.get() != confirmed)>
            $(if stage.get() == confirmed {
                arrival.read().renews.to_owned()
            } else {
                "".to_owned()
            })
        </p>
    }
    .boxed())
}

#[component]
async fn unlocked_features(cx: &Cx, confirmation: &Confirmation) -> Result<impl View> {
    let Confirmation { stage, arrival, .. } = confirmation;
    let confirmed = Stage::Confirmed.name();
    let features: Vec<(String, &'static str)> = Feature::ALL
        .iter()
        .map(|feature| (unlock_marker(*feature), feature.label()))
        .collect();

    Ok(view! {
        <div
            class="p-billing__unlocked"
            :hidden=$(if stage.get() == confirmed {
                arrival.read().unlocks.is_empty()
            } else {
                true
            })
        >
            label(
                size: LabelSize::Sm,
                $(if stage.get() == confirmed {
                    if arrival.read().unlocks.is_empty() { "" } else { UNLOCKED_TEXT }
                } else {
                    ""
                })
            )
            <ul class="p-billing__unlocked-list">
                for (marker, name) in features {
                    <li
                        class="p-billing__unlocked-item"
                        :hidden=$(!arrival.read().unlocks.contains(marker.trim()))
                    >
                        icon(name: IconName::Checkmark)
                        $(if arrival.read().unlocks.contains(marker.trim()) {
                            name
                        } else {
                            ""
                        })
                    </li>
                }
            </ul>
        </div>
    }
    .boxed())
}

#[component]
async fn confirmation_actions(cx: &Cx, confirmation: &Confirmation) -> Result<impl View> {
    let stage = &confirmation.stage;
    let confirmed = Stage::Confirmed.name();
    let waiting = Stage::Waiting.name();

    Ok(view! {
        <div
            class="p-billing__confirmation-actions"
            :hidden=$(if stage.get() == confirmed {
                false
            } else {
                stage.get() != waiting
            })
        >
            <span :hidden=$(stage.get() != confirmed)>
                button(
                    attrs: attributes! {
                        id=(CONTINUE_ID)
                        command="close"
                        commandfor=(CONFIRM_MODAL)
                    },
                    "Continue"
                )
            </span>
            <span :hidden=$(stage.get() != waiting)>
                button(
                    attrs: attributes! { command="close" commandfor=(CONFIRM_MODAL) },
                    "Got it"
                )
            </span>
        </div>
    }
    .boxed())
}
