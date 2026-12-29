use crate::components::ui::*;
use crate::features::roll::settings::MAX_ROLL_DAYS;
use dioxus::prelude::*;

/// The top of the roll page: the wheel and how many dinners to plan. Tapping the count
/// opens its stepper. The Roll button follows in `RollBar`.
#[component]
pub fn RollHero(days: ReadSignal<u32>, on_days: EventHandler<u32>, spinning: bool) -> Element {
    let mut changing = use_signal(|| false);
    let wheel = if spinning {
        "mr-wheel mr-wheel--sm mr-wheel--spin"
    } else {
        "mr-wheel mr-wheel--sm"
    };

    rsx! {
        header { class: "mr-roll-hero",
            div { class: "mr-hero__stage",
                div { class: "mr-hero__pointer" }
                div { class: "{wheel}", "aria-hidden": "true",
                    div { class: "mr-wheel__hub" }
                }
            }
            Heading { level: 1, "Roll" }
            button {
                r#type: "button",
                class: "mr-textlink",
                aria_expanded: changing(),
                aria_label: "Change number of dinners, now {days}",
                onclick: move |_| changing.toggle(),
                if days() == 1 {
                    "1 dinner"
                } else {
                    "{days} dinners"
                }
                span { class: if changing() { "mr-sel__chevron mr-sel__chevron--open" } else { "mr-sel__chevron" } }
            }
            if changing() {
                div { class: "mr-roll-plan",
                    NumberStepper {
                        value: days,
                        onchange: move |n| on_days.call(n),
                        label: "Number of dinners".to_string(),
                        min: 1,
                        max: MAX_ROLL_DAYS,
                    }
                }
            }
        }
    }
}

/// The Roll button and the line under it. On a phone it sticks to the bottom
/// of the screen so it is always in reach.
#[component]
pub fn RollBar(
    days: u32,
    rolling: bool,
    disabled: bool,
    on_roll: EventHandler<()>,
    #[props(optional)] note: Option<String>,
    #[props(default)] note_warns: bool,
) -> Element {
    let note_cls = if note_warns {
        "mr-rollbar__note mr-rollbar__note--warn"
    } else {
        "mr-rollbar__note"
    };

    rsx! {
        div { class: "mr-rollbar",
            Button {
                variant: ButtonVariant::Solid,
                size: Size::Lg,
                loading: rolling,
                disabled,
                onclick: move |_| on_roll.call(()),
                if days == 1 {
                    "Roll 1 dinner"
                } else {
                    "Roll {days} dinners"
                }
            }
            if let Some(text) = note.clone() {
                p { class: "{note_cls}", "{text}" }
            }
        }
    }
}
