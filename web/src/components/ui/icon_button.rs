use dioxus::prelude::*;

/// A small square button holding a single `Icon`. `label` is the accessible
/// name, since the icon alone says nothing to a screen reader.
/// `danger` colors the hover state for destructive actions.
#[component]
pub fn IconButton(
    label: String,
    onclick: EventHandler<MouseEvent>,
    #[props(default)] danger: bool,
    children: Element,
) -> Element {
    let cls = if danger {
        "mr-iconbtn mr-iconbtn--danger"
    } else {
        "mr-iconbtn"
    };

    rsx! {
        button {
            r#type: "button",
            class: "{cls}",
            aria_label: "{label}",
            title: "{label}",
            onclick: move |e| onclick.call(e),
            {children}
        }
    }
}
