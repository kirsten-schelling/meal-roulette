//! Notes on the app, jotted while using it, for an agent to work through later. A note is
//! marked done, which removes it, once it has been dealt with.

use crate::components::ui::{
    Alert, Card, Heading, Icon, IconButton, IconName, Spinner, Text, Tone,
};
use crate::features::feedback::components::AddFeedback;
use crate::features::feedback::hooks::use_feedback::{delete_feedback, use_get_feedback};
use crate::hooks::use_toast::use_toast;
use crate::models::{date_label, error_message};
use dioxus::prelude::*;

#[component]
pub fn Feedback() -> Element {
    let mut feedback = use_get_feedback();
    let toast = use_toast();

    let mark_done = move |id| {
        spawn(async move {
            match delete_feedback(id).await {
                Ok(_) => feedback.restart(),
                Err(e) => toast.show(
                    Some("Couldn't mark it done".to_string()),
                    error_message(&e),
                    Tone::Red,
                ),
            }
        });
    };

    rsx! {
        div { class: "mr-page",
            header { class: "mr-page__head",
                Heading { level: 1, "Feedback" }
                Text { muted: true, "Things to fix or change in the app, kept here until they're dealt with." }
            }

            div { class: "mr-cooklog",
                AddFeedback { on_saved: move |_| feedback.restart() }

                match feedback() {
                    None => rsx! {
                        div { class: "mr-tablestate", Spinner {} }
                    },
                    Some(Err(e)) => rsx! {
                        Alert { tone: Tone::Red, title: "Couldn't load the feedback", "{error_message(&e)}" }
                    },
                    Some(Ok(notes)) if notes.is_empty() => rsx! {
                        div { class: "mr-empty",
                            div { class: "mr-empty__icon", aria_hidden: "true", Icon { name: IconName::Edit } }
                            Heading { level: 3, "Nothing waiting" }
                            Text { muted: true, "Add a note above when something in the app should change." }
                        }
                    },
                    Some(Ok(notes)) => rsx! {
                        Card {
                            for item in notes {
                                div { key: "{item.id}", class: "mr-cooklog__row",
                                    div { class: "mr-cooklog__text",
                                        span { class: "mr-feedback__note", "{item.note}" }
                                        span { class: "mr-cooklog__meta", "{date_label(item.created_at.date())}" }
                                    }
                                    IconButton {
                                        label: "Mark done".to_string(),
                                        onclick: move |_| mark_done(item.id),
                                        Icon { name: IconName::Check }
                                    }
                                }
                            }
                        }
                    },
                }
            }
        }
    }
}
