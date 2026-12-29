use crate::components::ui::{Button, ButtonVariant, Input};
use crate::features::recipe::components::import_from_link::is_web_link;
use crate::features::recipe::hooks::use_recipe::set_recipe_source;
use crate::models::error_message;
use dioxus::prelude::*;
use uuid::Uuid;

/// Adds, changes or (left blank) removes a saved recipe's original link.
#[component]
pub fn SourceLink(recipe_id: Uuid, saved: Option<String>, on_saved: EventHandler<()>) -> Element {
    let saved = saved.unwrap_or_default();
    let mut url = use_signal(|| saved.clone());
    let mut saving = use_signal(|| false);
    let mut error = use_signal(|| None::<String>);

    let submit = move |e: FormEvent| {
        e.prevent_default();
        if saving() {
            return;
        }
        let link = url().trim().to_owned();
        if !link.is_empty() && !is_web_link(&link) {
            error.set(Some(
                "Enter a full web link, starting with https://.".to_string(),
            ));
            return;
        }
        saving.set(true);
        spawn(async move {
            match set_recipe_source(recipe_id, (!link.is_empty()).then_some(link)).await {
                Ok(()) => on_saved.call(()),
                Err(e) => error.set(Some(error_message(&e))),
            }
            saving.set(false);
        });
    };

    rsx! {
        form { class: "mr-inline-add", onsubmit: submit,
            Input {
                label: "Original recipe link".to_string(),
                inputmode: "url".to_string(),
                autocomplete: "off".to_string(),
                value: url(),
                placeholder: "https://…".to_string(),
                error: error(),
                oninput: move |e: FormEvent| {
                    url.set(e.value());
                    error.set(None);
                },
            }
            Button {
                variant: ButtonVariant::Outline,
                submit: true,
                loading: saving(),
                disabled: url().trim() == saved,
                "Save link"
            }
        }
    }
}
