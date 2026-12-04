use topcoat::{
    Result,
    context::Cx,
    runtime::{Event, signal},
    view::{View, attributes, component, view},
};

use super::styleguide_section;
use crate::components::button::{ButtonSize, ButtonVariant, button};
use crate::components::status_mark::status_mark;

#[component]
pub async fn status_marks_section(cx: &Cx) -> Result<impl View> {
    let done = signal(cx, || false);

    Ok(view! {
        styleguide_section(
            title: "Status marks",
            <p>
                "A spinning ring while something is being confirmed, then a check with one soft glow. Nothing moves under reduced motion."
            </p>
            <div class="p-styleguide__row">
                status_mark(done: false)
                status_mark(done: true)
                status_mark(done: $(done.get()))
                button(
                    variant: ButtonVariant::Secondary,
                    size: ButtonSize::Sm,
                    attrs: attributes! { @click=$(|_e: Event| done.set(!done.get())) },
                    $(if done.get() { "Show loading" } else { "Show done" })
                )
            </div>
        )
    })
}
