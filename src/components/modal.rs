use topcoat::{
    Result,
    context::Cx,
    runtime::Expr,
    view::{Attributes, Child, View, ViewExt, attributes, component, view},
};

use super::button::{ButtonSize, ButtonVariant, button};
use super::panel::{PanelMark, panel_marks};

#[component]
pub async fn modal(
    cx: &Cx,
    id: &str,
    heading: &str,
    #[default] mark: Option<PanelMark<'_>>,
    #[default] intro: &str,
    #[into]
    #[default(false.into())]
    locked: Expr<bool>,
    #[into]
    #[default(String::new().into())]
    labelled_by: Expr<String>,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    let heading_id = format!("{id}-heading");
    let titled = !heading.is_empty();
    let described_by = (titled && !intro.is_empty()).then(|| format!("{id}-intro"));
    let header_class = match mark {
        Some(_) => "a-modal__header a-modal__header--marked",
        None => "a-modal__header",
    };
    let labelled_by = if titled {
        Expr::from(heading_id.clone())
    } else {
        labelled_by
    };

    Ok(view! {
        <dialog
            id=(id)
            class="a-modal"
            :closedby=$(if locked { "none" } else { "any" })
            :aria-labelledby=$(labelled_by)
            aria-describedby=(described_by.as_deref())
            (attrs)
        >
            if titled {
                <header class=(header_class)>
                    if let Some(mark) = mark {
                        panel_marks(mark: mark)
                    }
                    <h2 id=(heading_id.as_str()) class="a-modal__heading">(heading)</h2>
                    if let Some(intro_id) = described_by.as_deref() {
                        <p id=(intro_id) class="a-modal__intro">(intro)</p>
                    }
                </header>
            }
            (child)
            <button
                type="button"
                command="close"
                commandfor=(id)
                aria-label="Close"
                class="a-modal__close-icon"
            >
                "✕"
            </button>
        </dialog>
    }
    .boxed())
}

#[component]
pub async fn modal_cancel(cx: &Cx, modal_id: &str) -> Result<impl View> {
    Ok(view! {
        button(
            variant: ButtonVariant::Secondary,
            attrs: attributes! { command="close" commandfor=(modal_id) },
            "Cancel"
        )
    })
}

#[component]
pub async fn open_modal_button(
    cx: &Cx,
    modal_id: &str,
    #[default] about: Option<&str>,
    #[default(ButtonVariant::Secondary)] variant: ButtonVariant,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        button(
            variant: variant,
            size: ButtonSize::Sm,
            attrs: attributes! {
                command="show-modal"
                commandfor=(modal_id)
                aria-label=(about)
            },
            (child)
        )
    })
}
