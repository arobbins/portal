use topcoat::{
    Result,
    context::Cx,
    runtime::{Event, Signal, signal},
    view::{View, ViewExt, attributes, component, view},
};

use super::button::{ButtonVariant, button};
use super::form::{form_group, form_label};
use super::label::LabelSize;

const INPUT_CLASS: &str = "a-form-input a-copy-field__input";
const COPIED_INPUT_CLASS: &str = "a-form-input a-copy-field__input a-copy-field__input--is-copied";
const TEXT_CLASS: &str = "a-copy-field__text";
const COPIED_TEXT_CLASS: &str = "a-copy-field__text a-copy-field__text--is-copied";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CopyFieldVariant {
    #[default]
    Input,
    Text,
}

#[component]
pub async fn copy_field(
    cx: &Cx,
    label: &str,
    id: &str,
    #[default] value: &str,
    #[default] source: Option<&Signal<String>>,
    #[default] variant: CopyFieldVariant,
    #[default] button_label: Option<&str>,
) -> Result<impl View> {
    let copied = signal(cx, || false);
    let fixed = signal(cx, || value.to_string());
    let shown = source.cloned().unwrap_or(fixed);
    let button_label = button_label.unwrap_or("Copy");

    if variant == CopyFieldVariant::Text {
        return Ok(view! {
            copy_text(
                label: label,
                id: id,
                shown: &shown,
                copied: &copied,
                button_label: button_label
            )
        }
        .boxed());
    }

    Ok(view! {
        form_group(
            form_label(for_id: id, (label))
            <div class="a-copy-field">
                <input
                    :class=$(if copied.get() { COPIED_INPUT_CLASS } else { INPUT_CLASS })
                    id=(id)
                    type="text"
                    :value=$(shown.get())
                    readonly=(true)
                >
                copy_button(
                    shown: &shown,
                    copied: &copied,
                    target: id,
                    label: button_label
                )
            </div>
        )
    }
    .boxed())
}

#[component]
async fn copy_text(
    cx: &Cx,
    label: &str,
    id: &str,
    shown: &Signal<String>,
    copied: &Signal<bool>,
    button_label: &str,
) -> Result<impl View> {
    let label_id = format!("{id}-label");

    Ok(view! {
        <div class="a-form-group">
            <p class=(LabelSize::Md.class()) id=(label_id.as_str())>(label)</p>
            <div class="a-copy-field" role="group" aria-labelledby=(label_id.as_str())>
                <code
                    :class=$(if copied.get() { COPIED_TEXT_CLASS } else { TEXT_CLASS })
                    id=(id)
                >
                    $(shown.get())
                </code>
                copy_button(
                    shown: shown,
                    copied: copied,
                    target: id,
                    label: button_label
                )
            </div>
        </div>
    })
}

#[component]
async fn copy_button(
    cx: &Cx,
    shown: &Signal<String>,
    copied: &Signal<bool>,
    target: &str,
    label: &str,
) -> Result<impl View> {
    let shown = shown.clone();
    let copied = copied.clone();
    let target = target.to_string();
    let label = label.to_string();
    let copied_label = "Copied".to_string();
    let copy_ok: std::result::Result<bool, bool> = Ok(true);
    let copy_failed: std::result::Result<bool, bool> = Err(false);

    Ok(view! {
        button(
            variant: ButtonVariant::Secondary,
            needs_js: true,
            attrs: attributes! {
                @click=$(async |_e: Event| {
                    let _copy_value = shown.get();
                    let result = raw!(
                        "await navigator.clipboard.writeText(String(${_copy_value})).then(() => ${copy_ok}, () => ${copy_failed})",
                        copy_failed,
                    );
                    copied.set(result.is_ok());
                    if result.is_ok() {
                        let _selected = raw!(
                            "((field) => field.tagName === 'INPUT' ? (field.focus(), field.select()) : window.getSelection().selectAllChildren(field))(document.getElementById(String(${target})))",
                            {
                                let _ = target.clone();
                            },
                        );
                    }
                    let _waited = raw!(
                        "await new Promise((resolve) => setTimeout(resolve, 2000))",
                        (),
                    );
                    copied.set(false);
                })
            },
            $(if copied.get() { copied_label.clone() } else { label.clone() })
        )
        <span class="u-visually-hidden" role="status">
            $(if copied.get() { "Copied to clipboard" } else { "" })
        </span>
    })
}
