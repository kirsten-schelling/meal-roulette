use crate::components::layout::sidebar::NavLinks;
use crate::components::layout::{NavEntry, PalettePicker, ThemeToggle, VersionLine};
use crate::components::ui::{Icon, IconName, Modal};
use crate::router::Route;
use dioxus::prelude::*;

#[component]
pub fn MobileNav(primary: Vec<NavEntry>, manage: Vec<NavEntry>) -> Element {
    let mut open = use_signal(|| false);
    let route = use_route::<Route>();
    let more = open() || !primary.iter().any(|entry| entry.active(&route));

    rsx! {
        nav { class: "mr-mobile-nav", aria_label: "Main",
            NavLinks { entries: primary }
            button {
                r#type: "button",
                class: "mr-nav__link",
                class: if more { "mr-nav__link--active" },
                aria_haspopup: "dialog",
                aria_expanded: open(),
                onclick: move |_| open.set(true),
                span { class: "mr-nav__icon",
                    Icon { name: IconName::Menu }
                }
                span { class: "mr-nav__label", "More" }
            }
        }
        if open() {
            Modal { title: "More".to_string(), on_close: move |_| open.set(false),
                nav { class: "mr-nav", aria_label: "More sections",
                    Link {
                        class: "mr-nav__link",
                        active_class: "mr-nav__link--active".to_string(),
                        to: Route::Home {},
                        onclick: move |_| open.set(false),
                        span { class: "mr-nav__icon",
                            Icon { name: IconName::ChefHat }
                        }
                        "Home"
                    }
                    NavLinks {
                        entries: manage,
                        on_navigate: move |_| open.set(false),
                    }
                }
                div { class: "mr-more-options",
                    PalettePicker {}
                    ThemeToggle {}
                    VersionLine {}
                }
            }
        }
    }
}
