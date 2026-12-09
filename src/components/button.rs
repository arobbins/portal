use topcoat::{
    Result,
    context::Cx,
    runtime::Expr,
    view::{Attributes, Child, View, ViewExt, component, view},
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ButtonVariant {
    #[default]
    Primary,
    Secondary,
    Danger,
    Text,
}

impl ButtonVariant {
    fn modifier(self) -> &'static str {
        match self {
            Self::Primary => "a-button--primary",
            Self::Secondary => "a-button--secondary",
            Self::Danger => "a-button--danger",
            Self::Text => "a-button--text",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ButtonSize {
    Sm,
    #[default]
    Md,
    Lg,
}

impl ButtonSize {
    fn modifier(self) -> &'static str {
        match self {
            Self::Sm => "a-button--sm",
            Self::Md => "a-button--md",
            Self::Lg => "a-button--lg",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum ButtonType {
    #[default]
    Button,
    Submit,
    Reset,
}

impl ButtonType {
    fn as_str(self) -> &'static str {
        self.into()
    }
}

#[component]
pub async fn button(
    cx: &Cx,
    #[default] variant: ButtonVariant,
    #[default] size: ButtonSize,
    #[default] button_type: ButtonType,
    #[into]
    #[default(false.into())]
    busy: Expr<bool>,
    #[into]
    #[default(false.into())]
    disabled: Expr<bool>,
    #[default] href: Option<&str>,
    #[default] needs_js: bool,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    let needs_js = if needs_js { " u-needs-js" } else { "" };
    let class = format!(
        "a-button {} {}{needs_js}",
        variant.modifier(),
        size.modifier()
    );
    let busy_class = format!("{class} a-button--is-busy");

    if let Some(href) = href {
        let class = format!("{class} a-button--link");
        return Ok(view! { <a class=(class.as_str()) href=(href) (attrs)>(child)</a> }.boxed());
    }

    Ok(view! {
        <button
            type=(button_type.as_str())
            :class=$(if busy { busy_class.clone() } else { class.clone() })
            :disabled=$(if busy { true } else { disabled })
            (attrs)
        >
            (child)
        </button>
    }
    .boxed())
}
