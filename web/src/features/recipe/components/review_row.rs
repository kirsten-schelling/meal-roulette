use dioxus::prelude::*;

/// One thing to check in a form: what it is, why it needs a look, and an action that
/// opens the controls for it underneath.
#[component]
pub fn ReviewRow(
    title: String,
    hint: String,
    action: String,
    open: bool,
    ontoggle: EventHandler<()>,
    children: Element,
) -> Element {
    rsx! {
        div { class: "mr-review",
            div { class: "mr-review__head",
                div {
                    strong { "{title}" }
                    span { "{hint}" }
                }
                button {
                    r#type: "button",
                    class: "mr-textlink",
                    aria_expanded: open,
                    onclick: move |_| ontoggle.call(()),
                    if open {
                        "Close"
                    } else {
                        "{action}"
                    }
                    span { class: "mr-sr-only", " {title}" }
                }
            }
            if open {
                div { class: "mr-review__body", {children} }
            }
        }
    }
}
