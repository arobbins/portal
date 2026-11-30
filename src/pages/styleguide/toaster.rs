use topcoat::{
    Result,
    context::Cx,
    runtime::{Event, signal},
    view::{View, attributes, component, view},
};

use super::styleguide_section;
use crate::components::button::button;
use crate::components::toaster::{NO_TOAST, toaster};
use crate::components::tone::Tone;

const DEMO_TOAST: &str = "demo";
const PERSISTENT_TOAST: &str = "persistent";

#[component]
pub async fn toaster_section(cx: &Cx) -> Result<impl View> {
    let toast = signal(cx, || NO_TOAST.to_string());
    let lasting = signal(cx, || NO_TOAST.to_string());

    Ok(view! {
        styleguide_section(
            title: "Toaster",
            <div class="p-styleguide__row">
                button(
                    attrs: attributes! { @click=$(|_e: Event| toast.set(DEMO_TOAST.to_owned())) },
                    "Show toast"
                )
                button(
                    attrs: attributes! {
                        @click=$(|_e: Event| lasting.set(PERSISTENT_TOAST.to_owned()))
                    },
                    "Show persistent toast"
                )
            </div>
            toaster(
                toast: &toast,
                name: DEMO_TOAST,
                tone: Tone::Success,
                "Success! This is a toaster notice."
            )
            toaster(
                toast: &lasting,
                name: PERSISTENT_TOAST,
                tone: Tone::Info,
                persistent: true,
                <p>"This one stays until you close it."</p>
                button(
                    attrs: attributes! { @click=$(|_e: Event| lasting.set(NO_TOAST.to_owned())) },
                    "Close"
                )
            )
        )
    })
}
