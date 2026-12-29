use crate::components::ui::{Alert, Button, ButtonVariant, Input, Tone};
use crate::features::recipe::hooks::use_recipe::import_recipe_from_url;
use crate::models::error_message;
use dioxus::prelude::*;
use domain::recipe_import::RecipeImport;

#[component]
pub fn ImportFromLink(
    on_import: EventHandler<RecipeImport>,
    on_title: EventHandler<String>,
    has_title: bool,
    mut url: Signal<String>,
    mut loading: Signal<bool>,
) -> Element {
    let mut hint = use_signal(|| None as Option<String>);
    let mut error = use_signal(|| None as Option<String>);

    let can_import = !loading() && !url().trim().is_empty();
    let mut import = move || {
        if loading() || !can_import {
            return;
        }
        let link = url().trim().to_string();
        if !is_web_link(&link) {
            if has_title {
                hint.set(Some("That doesn't look like a link".to_string()));
            } else {
                on_title.call(link);
                url.set(String::new());
            }
            return;
        }
        loading.set(true);
        spawn(async move {
            error.set(None);
            match import_recipe_from_url(link).await {
                Ok(recipe) => on_import.call(recipe),
                Err(e) => error.set(Some(error_message(&e))),
            }
            loading.set(false);
        });
    };

    rsx! {
        div { class: "mr-inline-add",
            Input {
                label: "Link or title".to_string(),
                enterkeyhint: "go".to_string(),
                autocomplete: "off".to_string(),
                disabled: loading(),
                value: url(),
                oninput: move |e: FormEvent| {
                    url.set(e.value());
                    hint.set(None);
                    error.set(None);
                },
                onkeydown: move |e: KeyboardEvent| {
                    if e.key() == Key::Enter {
                        import();
                    }
                },
                error: hint(),
                placeholder: "Paste a link or type a title".to_string(),
            }
            Button {
                variant: ButtonVariant::Outline,
                disabled: !can_import,
                loading: loading(),
                onclick: move |_| import(),
                if !has_title && can_import && !is_web_link(url().trim()) {
                    "Use title"
                } else {
                    "Import"
                }
            }
        }
        if let Some(msg) = error() {
            Alert { tone: Tone::Red, title: "Couldn’t import this page",
                "{msg} Keep the link as an idea or paste the ingredients below."
            }
        }
    }
}

/// Whether `value` is an http(s) address rather than something typed in the wrong box.
pub(super) fn is_web_link(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"));
    rest.is_some_and(|r| !r.is_empty() && !r.contains(char::is_whitespace))
}

#[cfg(test)]
mod tests {
    use super::is_web_link;

    #[test]
    fn accepts_http_and_https_links() {
        assert!(is_web_link("https://example.com/pad-thai"));
        assert!(is_web_link("HTTP://example.com"));
    }

    #[test]
    fn rejects_text_that_is_not_a_link() {
        assert!(!is_web_link("Pad Thai"));
        assert!(!is_web_link("example.com/pad-thai"));
        assert!(!is_web_link("https://"));
        assert!(!is_web_link("https://example.com pad thai"));
        assert!(!is_web_link("ftp://example.com"));
    }
}
