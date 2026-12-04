use topcoat::{
    Result,
    context::Cx,
    runtime::Expr,
    view::{Attributes, Child, View, ViewExt, attributes, component, view},
};

use super::button::{ButtonVariant, button};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ClosedBy {
    #[default]
    Any,
    CloseRequest,
    None,
}

impl ClosedBy {
    fn as_str(self) -> &'static str {
        match self {
            Self::Any => "any",
            Self::CloseRequest => "closerequest",
            Self::None => "none",
        }
    }
}

#[component]
pub async fn modal(
    cx: &Cx,
    id: &str,
    heading: &str,
    #[default] closed_by: ClosedBy,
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
    let labelled_by = if titled {
        Expr::from(heading_id.clone())
    } else {
        labelled_by
    };
    let closed_by = closed_by.as_str();
    let none = ClosedBy::None.as_str();

    Ok(view! {
        <dialog
            id=(id)
            class="a-modal"
            :closedby=$(if locked { none } else { closed_by })
            :aria-labelledby=$(labelled_by)
            (attrs)
        >
            if titled {
                <h2 id=(heading_id.as_str()) class="a-modal__heading">(heading)</h2>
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
