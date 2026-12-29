use crate::components::ui::{Icon, IconName};
use crate::models::{date_label, difficulty_label};
use crate::router::Route;
use dioxus::prelude::*;
use domain::recipe::RecipeOverview;

/// One recipe as a compact row: the title over its time, effort and when it was last
/// cooked. The whole row opens the recipe; in select mode a tap ticks it instead.
#[component]
pub fn RecipeRow(
    overview: RecipeOverview,
    #[props(default)] selecting: bool,
    #[props(default)] selected: bool,
    #[props(optional)] on_toggle: Option<EventHandler<()>>,
) -> Element {
    let recipe = &overview.recipe;
    let mut about = Vec::new();
    if recipe.time_mins > 0 {
        about.push(format!("{} min", recipe.time_mins));
    }
    if recipe.difficulty > 0 {
        about.push(difficulty_label(i32::from(recipe.difficulty)).to_owned());
    }
    about.push(match overview.last_cooked {
        Some(date) => format!("Last cooked {}", date_label(date)),
        None => "Never cooked".to_string(),
    });
    let about = about.join(" · ");
    let toggle = move || {
        if let Some(on_toggle) = on_toggle {
            on_toggle.call(());
        }
    };

    if selecting {
        return rsx! {
            div {
                class: "mr-reciperow",
                role: "checkbox",
                aria_checked: "{selected}",
                tabindex: "0",
                onclick: move |_| toggle(),
                onkeydown: move |e: KeyboardEvent| {
                    let key = e.key();
                    if key == Key::Enter || matches!(&key, Key::Character(c) if c == " ") {
                        e.prevent_default();
                        toggle();
                    }
                },
                span { class: "mr-reciperow__tick", aria_hidden: "true",
                    if selected {
                        Icon { name: IconName::Check }
                    }
                }
                span { class: "mr-reciperow__text",
                    strong { "{recipe.title}" }
                    span { "{about}" }
                }
            }
        };
    }
    rsx! {
        Link { class: "mr-reciperow", to: Route::RecipePage { id: recipe.id },
            span { class: "mr-reciperow__text",
                strong { "{recipe.title}" }
                span { "{about}" }
            }
            span { class: "mr-reciperow__go", aria_hidden: "true", "›" }
        }
    }
}
