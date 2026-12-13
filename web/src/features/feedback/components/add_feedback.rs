use crate::components::ui::{Button, Card, Textarea, Tone};
use crate::features::feedback::hooks::use_feedback::add_feedback;
use crate::hooks::use_toast::use_toast;
use crate::models::error_message;
use dioxus::prelude::*;

#[component]
pub fn AddFeedback(on_saved: EventHandler<()>) -> Element {
    let toast = use_toast();
    let mut note = use_signal(String::new);
    let mut saving = use_signal(|| false);

    let submit = move |_| {
        saving.set(true);
        spawn(async move {
            match add_feedback(note()).await {
                Ok(_) => {
                    note.set(String::new());
                    on_saved.call(());
                }
                Err(e) => toast.show(
                    Some("Couldn't save the feedback".to_string()),
                    error_message(&e),
                    Tone::Red,
                ),
            }
            saving.set(false);
        });
    };

    rsx! {
        Card { header: "Add feedback".to_string(),
            div { class: "mr-feedback__form",
                Textarea {
                    label: "What should change?".to_string(),
                    placeholder: "A bug, something confusing, an idea…".to_string(),
                    value: note(),
                    oninput: move |e: FormEvent| note.set(e.value()),
                }
                Button {
                    full_width: true,
                    loading: saving(),
                    disabled: note().trim().is_empty(),
                    onclick: submit,
                    "Save feedback"
                }
            }
        }
    }
}
