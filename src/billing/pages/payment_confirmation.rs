use topcoat::{
    Result,
    context::Cx,
    runtime::{Signal, record, signal},
    view::{View, ViewExt, component, view},
};

use crate::billing::actions::Billing;
use crate::billing::plan_features;
use crate::components::toaster::toaster;
use crate::components::tone::Tone;
use crate::entitlement::Feature;
use crate::time_zone::Zone;

pub const CONFIRM_MODAL: &str = "payment-confirmation";
pub const CONTINUE_ID: &str = "payment-confirmation-continue";
const ARRIVED_TOAST: &str = "plan-arrived";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Idle,
    Confirming,
    Confirmed,
    Waiting,
    Dismissed,
}

impl Stage {
    pub fn name(self) -> String {
        match self {
            Self::Idle => "idle",
            Self::Confirming => "confirming",
            Self::Confirmed => "confirmed",
            Self::Waiting => "waiting",
            Self::Dismissed => "dismissed",
        }
        .to_string()
    }
}

#[record]
#[derive(Debug, Clone, Default)]
pub struct Arrival {
    pub arrived: bool,
    pub heading: String,
    pub renews: String,
    pub unlocks: String,
}

#[derive(Clone)]
pub struct Confirmation {
    pub stage: Signal<String>,
    pub waited: Signal<bool>,
    pub arrival: Signal<Arrival>,
    pub toast: Signal<String>,
}

impl Confirmation {
    pub fn new(cx: &Cx, toast: Signal<String>) -> Self {
        Self {
            stage: signal(cx, || Stage::Idle.name()),
            waited: signal(cx, || false),
            arrival: signal(cx, Arrival::default),
            toast,
        }
    }

    pub fn of(
        stage: Signal<String>,
        waited: Signal<bool>,
        arrival: Signal<Arrival>,
        toast: Signal<String>,
    ) -> Self {
        Self {
            stage,
            waited,
            arrival,
            toast,
        }
    }
}

pub fn unlock_marker(feature: Feature) -> String {
    format!("|{}|", feature.key())
}

fn unlocks_of(plan: &str) -> String {
    plan_features(plan)
        .iter()
        .copied()
        .map(unlock_marker)
        .collect()
}

fn arrival_text(billing: &Billing, zone: &Zone) -> (String, String, String) {
    let heading = format!("You're on {}!", billing.plan_name);
    let renews = billing
        .renews_at
        .map(|at| format!("Renews {}", zone.date(at)))
        .unwrap_or_default();
    (heading, renews, unlocks_of(&billing.plan))
}

#[component]
pub async fn plan_arrived(
    cx: &Cx,
    confirmation: &Confirmation,
    billing: &Billing,
    zone: &Zone,
) -> Result<impl View> {
    let Confirmation {
        stage,
        waited,
        arrival,
        toast,
    } = confirmation;
    let (heading, renews, unlocks) = arrival_text(billing, zone);
    let message = format!("You're on {}", billing.plan_name);
    let confirming = Stage::Confirming.name();
    let confirmed = Stage::Confirmed.name();
    let waiting = Stage::Waiting.name();
    let dismissed = Stage::Dismissed.name();
    let toast_name = ARRIVED_TOAST.to_string();
    let continue_id = CONTINUE_ID.to_string();

    Ok(view! {
        <span
            class="p-billing__signal"
            aria-hidden="true"
            :hidden=$(arrival.get().arrived)
            @animationiteration=$(|_e| {
                arrival.set(
                    Arrival {
                        arrived: true,
                        heading: heading.clone(),
                        renews: renews.clone(),
                        unlocks: unlocks.clone(),
                    },
                );
                let now = stage.get();
                let late = if now == waiting { true } else { now == dismissed };
                if late {
                    toast.set(toast_name.clone());
                }
                let ready = if now == confirming { waited.get() } else { false };
                if ready {
                    stage.set(confirmed.clone());
                    raw!(
                        "setTimeout(() => document.getElementById(String(${continue_id}))?.focus())",
                        (),
                    );
                }
            })
        ></span>
        toaster(
            toast: toast,
            name: ARRIVED_TOAST,
            tone: Tone::Success,
            (message.as_str())
        )
    }
    .boxed())
}

#[component]
pub async fn confirmation_opener(cx: &Cx, confirmation: &Confirmation) -> Result<impl View> {
    let Confirmation {
        stage,
        waited,
        arrival,
        ..
    } = confirmation;
    let idle = Stage::Idle.name();
    let confirming = Stage::Confirming.name();
    let confirmed = Stage::Confirmed.name();
    let waiting = Stage::Waiting.name();
    let modal_id = CONFIRM_MODAL.to_string();
    let continue_id = CONTINUE_ID.to_string();

    Ok(view! {
        <span
            class="p-billing__signal"
            aria-hidden="true"
            :hidden=$(stage.get() != idle)
            @animationiteration=$(async |_e| {
                stage.set(confirming.clone());
                let _opened = raw!(
                    "document.getElementById(String(${modal_id})).showModal()",
                    (),
                );
                let _min = raw!(
                    "await new Promise((resolve) => setTimeout(resolve, 2000))",
                    (),
                );
                waited.set(true);
                let ready = if stage.get() == confirming {
                    arrival.get().arrived
                } else {
                    false
                };
                if ready {
                    stage.set(confirmed.clone());
                    raw!(
                        "setTimeout(() => document.getElementById(String(${continue_id}))?.focus())",
                        (),
                    );
                }
                let _max = raw!(
                    "await new Promise((resolve) => setTimeout(resolve, 28000))",
                    (),
                );
                if stage.get() == confirming {
                    stage.set(waiting.clone());
                }
            })
        ></span>
    }
    .boxed())
}
