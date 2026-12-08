use topcoat::{
    Result,
    context::Cx,
    view::{View, component, view},
};

use super::styleguide_section;
use crate::components::badge::badge;
use crate::components::button::{ButtonType, ButtonVariant, button};
use crate::components::form::{Choice, FormVariant, checkbox_group, form, form_actions};
use crate::components::label::{LabelSize, label};
use crate::components::panel::{
    PanelMark, PanelTextVariant, panel, panel_footer, panel_header, panel_text,
};
use crate::components::tone::Tone;

const ACCESS: &[Choice<'static>] = &[
    Choice {
        value: "profile:read",
        label: "Read your profile",
    },
    Choice {
        value: "billing:read",
        label: "Read your billing",
    },
];

#[component]
pub async fn panels_section(cx: &Cx) -> Result<impl View> {
    Ok(view! {
        styleguide_section(
            title: "Panels",
            label(
                size: LabelSize::Sm,
                "A decision on a page of its own: connect an app, its outcomes"
            )
            panel(
                panel_header(
                    heading: "Connect Example app",
                    mark: Some(PanelMark::Connection("Example app")),
                    panel_text(
                        <strong>"Example app"</strong>
                        " "
                        badge(tone: Tone::Warning, "Unverified name")
                    )
                    panel_text(
                        "Returns to "
                        <strong>"example.com"</strong>
                    )
                    panel_text(
                        variant: PanelTextVariant::Fine,
                        "Fine print sits last in the header, smaller and muted."
                    )
                )
                form(
                    variant: FormVariant::Panel,
                    checkbox_group(
                        legend: "Allow it to",
                        id: "styleguide-panel-access",
                        name: "access",
                        options: ACCESS,
                        checked: &["profile:read", "billing:read"]
                    )
                    form_actions(
                        button(button_type: ButtonType::Submit, "Allow access")
                        button(variant: ButtonVariant::Secondary, "Deny")
                    )
                )
                panel_footer(
                    "Signed in as "
                    <strong>"ada@example.com"</strong>
                )
            )
            label(size: LabelSize::Sm, "Header only, with the site's mark")
            panel(
                panel_header(
                    heading: "Can't connect this app",
                    mark: Some(PanelMark::Site),
                    panel_text(
                        "With nothing below the header, the panel ends without a divider."
                    )
                )
            )
        )
    })
}
