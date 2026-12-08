use topcoat::{
    Result,
    context::Cx,
    view::{View, component, view},
};

use crate::components::panel::panel_footer;

#[component]
pub(super) async fn switch_link(
    cx: &Cx,
    prompt: &str,
    href: &str,
    label: &str,
) -> Result<impl View> {
    Ok(view! {
        panel_footer(
            (prompt)
            <a class="p-auth__switch-link" href=(href)>(label)</a>
        )
    })
}
