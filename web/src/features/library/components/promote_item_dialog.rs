use crate::components::ui::{Alert, Button, ButtonVariant, Modal, Spinner, Text, Tone};
use crate::features::ingredient::hooks::use_ingredient::get_ingredient_references;
use crate::features::shopping_list::hooks::use_shopping_items::promote_shopping_item;
use crate::models::error_message;
use dioxus::prelude::*;
use domain::ingredient::Ingredient;
use domain::shopping_item::ShoppingItem;
use domain::usage::ReferenceKind;
use std::collections::HashMap;
use uuid::Uuid;

#[component]
pub fn PromoteItemDialog(
    item: ShoppingItem,
    matches: Vec<Ingredient>,
    categories: HashMap<Uuid, String>,
    on_close: EventHandler<()>,
    on_saved: EventHandler<()>,
) -> Element {
    let mut saving = use_signal(|| false);
    let mut error = use_signal(|| None::<String>);
    let category = |id: Option<Uuid>| {
        id.and_then(|id| categories.get(&id))
            .map_or("Uncategorised", String::as_str)
    };
    let create = matches.is_empty();
    let mut link = move |existing| {
        if saving() {
            return;
        }
        saving.set(true);
        error.set(None);
        spawn(async move {
            match promote_shopping_item(item.id, existing).await {
                Ok(_) => on_saved.call(()),
                Err(e) => error.set(Some(error_message(&e))),
            }
            saving.set(false);
        });
    };

    rsx! {
        Modal {
            title: format!("Use {} as an ingredient?", item.name),
            focus_dialog: true,
            on_close: move |_| {
                if !saving() {
                    on_close.call(())
                }
            },
            div { class: "mr-dialog-form",
                Text { "Shopping category · {category(item.shopping_category_id)}" }
                if create {
                    Text {
                        "Create an ingredient with the same name and category. Past lists stay unchanged."
                    }
                } else {
                    Text {
                        "Link to a matching ingredient for future shopping and recipes, or keep both entries separate. Past lists stay unchanged."
                    }
                    for ingredient in matches {
                        div { key: "{ingredient.id}",
                            strong { "{ingredient.name} · {category(ingredient.shopping_category_id)}" }
                            if !ingredient.unit.is_empty() {
                                span { " · {ingredient.unit}" }
                            }
                            RecipeUsage { id: ingredient.id }
                            Button {
                                variant: ButtonVariant::Solid,
                                loading: saving(),
                                onclick: move |_| link(Some(ingredient.id)),
                                "Link to this ingredient"
                            }
                        }
                    }
                }
                if let Some(message) = error() {
                    Alert { tone: Tone::Red, title: "Couldn't link this item", "{message}" }
                }
            }
            div { class: "mr-dialog-foot",
                Button {
                    variant: ButtonVariant::Ghost,
                    disabled: saving(),
                    onclick: move |_| on_close.call(()),
                    if create {
                        "Cancel"
                    } else {
                        "Keep both"
                    }
                }
                if create {
                    Button {
                        variant: ButtonVariant::Solid,
                        loading: saving(),
                        onclick: move |_| link(None),
                        "Create ingredient"
                    }
                }
            }
        }
    }
}

#[component]
fn RecipeUsage(id: Uuid) -> Element {
    let references = use_resource(move || get_ingredient_references(id));
    match references() {
        None => rsx! {
            Spinner {}
        },
        Some(Err(e)) => rsx! {
            Text { "Couldn't check recipes. {error_message(&e)}" }
        },
        Some(Ok(list)) => {
            let recipes = list
                .into_iter()
                .filter(|r| r.kind == ReferenceKind::Recipe)
                .map(|r| r.name)
                .collect::<Vec<_>>();
            let titles = recipes.join(", ");
            rsx! {
                Text {
                    if recipes.is_empty() {
                        "No recipes use this yet."
                    } else {
                        "Used in {titles}"
                    }
                }
            }
        }
    }
}
