use crate::components::difficulty_badge::DifficultyBadge;
use crate::components::ui::{Badge, Icon, IconName};
use crate::models::date_label;
use crate::router::Route;
use dioxus::prelude::*;
use domain::recipe::RecipeOverview;

/// Tags a card shows before summarising the rest as "+N".
const TAGS_SHOWN: usize = 3;

/// A stable hue (0-359) for a cuisine, so every recipe of one cuisine gets the
/// same placeholder colour. Not `DefaultHasher`: its output may differ between
/// the server and the browser build, which would break hydration.
fn cuisine_hue(cuisine: &str) -> u32 {
    cuisine
        .trim()
        .to_lowercase()
        .bytes()
        .fold(7u32, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u32))
        % 360
}

fn initial(title: &str) -> String {
    title
        .trim()
        .chars()
        .next()
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_default()
}

/// One recipe as a card: a generated cuisine-coloured placeholder, the title in
/// display type, time and difficulty, last cooked and up to three tags. The
/// whole card opens the recipe; in select mode a tap ticks it instead.
#[component]
pub fn RecipeCard(
    overview: RecipeOverview,
    selecting: bool,
    selected: bool,
    on_toggle: EventHandler<()>,
) -> Element {
    let recipe = &overview.recipe;
    let extra = overview.tags.len().saturating_sub(TAGS_SHOWN);
    let (art_class, art_style) = match overview.cuisine.as_deref() {
        Some(cuisine) => (
            "mr-recipecard__art",
            format!("--mr-card-hue:{}", cuisine_hue(cuisine)),
        ),
        None => (
            "mr-recipecard__art mr-recipecard__art--plain",
            String::new(),
        ),
    };

    let class = match (selecting, selected) {
        (true, true) => "mr-recipecard mr-recipecard--selecting mr-recipecard--selected",
        (true, false) => "mr-recipecard mr-recipecard--selecting",
        (false, _) => "mr-recipecard",
    };

    rsx! {
        article {
            class: "{class}",
            role: selecting.then_some("checkbox"),
            aria_checked: selecting.then(|| selected.to_string()),
            tabindex: selecting.then_some("0"),
            onclick: move |_| {
                if selecting {
                    on_toggle.call(());
                }
            },
            onkeydown: move |e: KeyboardEvent| {
                let key = e.key();
                let pressed = key == Key::Enter || matches!(&key, Key::Character(c) if c == " ");
                if selecting && pressed {
                    e.prevent_default();
                    on_toggle.call(());
                }
            },
            if selecting {
                span { class: "mr-recipecard__tick", aria_hidden: "true",
                    if selected {
                        Icon { name: IconName::Check }
                    }
                }
            }
            div {
                class: "{art_class}",
                style: "{art_style}",
                aria_hidden: "true",
                span { class: "mr-recipecard__initial", "{initial(&recipe.title)}" }
                if let Some(cuisine) = overview.cuisine.as_deref() {
                    span { class: "mr-recipecard__cuisine", "{cuisine}" }
                }
            }
            div { class: "mr-recipecard__body",
                h3 { class: "mr-recipecard__title",
                    if selecting {
                        "{recipe.title}"
                    } else {
                        Link {
                            class: "mr-recipecard__link",
                            to: Route::RecipePage { id: recipe.id },
                            "{recipe.title}"
                        }
                    }
                }
                div { class: "mr-recipecard__meta",
                    if recipe.time_mins > 0 {
                        span { class: "mr-recipecard__time", "{recipe.time_mins} min" }
                    }
                    DifficultyBadge { difficulty: recipe.difficulty }
                    if let Some(date) = overview.last_cooked {
                        span { "Last cooked {date_label(date)}" }
                    } else {
                        span { "Never cooked" }
                    }
                }
                if !overview.tags.is_empty() {
                    div { class: "mr-tagcell",
                        for tag in overview.tags.iter().take(TAGS_SHOWN) {
                            Badge { key: "{tag.id}", "{tag.name}" }
                        }
                        if extra > 0 {
                            span { class: "mr-text--muted", "+{extra}" }
                        }
                    }
                }
            }
        }
    }
}
