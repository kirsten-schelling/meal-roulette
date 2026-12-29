use crate::components::ui::{Button, ButtonVariant, ComboOption, Combobox, Picker, Size};
use crate::features::ingredient::hooks::use_ingredient::use_get_ingredients;
use crate::features::shopping_list::hooks::use_shopping_items::use_shopping_items;
use dioxus::prelude::*;
use domain::shopping_list::BuyAgain;
use domain::shopping_list_item::NewListLine;
use std::collections::HashSet;

use crate::features::shopping_list::hooks::use_shopping_list::add_list_line;
use crate::models::error_message;
use uuid::Uuid;

#[component]
pub fn AddListItem(
    list_id: Uuid,
    mut recent: Resource<Result<Vec<BuyAgain>, ServerFnError>>,
    on_added: EventHandler<Uuid>,
) -> Element {
    let ingredients = use_get_ingredients();
    let mut items = use_shopping_items();
    let mut picker = use_signal(Picker::default);
    let mut busy = use_signal(|| false);
    let mut message = use_signal(String::new);
    let mut options = Vec::new();
    let mut ingredient_ids = HashSet::new();
    if let Some(Ok(list)) = &*ingredients.read() {
        for ingredient in list {
            ingredient_ids.insert(ingredient.id);
            options.push(
                ComboOption::new(ingredient.id, ingredient.name.clone()).with_hint("Ingredient"),
            );
        }
    }
    if let Some(Ok(list)) = &*items.read() {
        options.extend(
            list.iter()
                .filter(|i| i.ingredient_id.is_none())
                .map(|i| ComboOption::new(i.id, i.name.clone()).with_hint("Item")),
        );
    }
    options.sort_by_key(|o| o.label.to_lowercase());
    let submit = use_callback(move |p: Picker| {
        let name = p.query.trim().to_string();
        if busy() {
            message.set(format!(
                "Finish adding {name} with Add when the last save completes."
            ));
            return;
        }
        if name.is_empty() {
            return;
        }
        let line = match p.picked {
            Some(o) if ingredient_ids.contains(&o.id) => NewListLine::Ingredient(o.id),
            _ => NewListLine::Item(name.clone()),
        };
        busy.set(true);
        message.set(format!("Adding {name}…"));
        picker.set(Picker::default());
        spawn(async move {
            match add_list_line(list_id, line).await {
                Ok(row) => {
                    message.set(format!("{name} is on the list."));
                    items.restart();
                    recent.restart();
                    on_added.call(row.id);
                }
                Err(e) => {
                    message.set(format!("Couldn’t add {name}. {}", error_message(&e)));
                    if picker.read().query.is_empty() {
                        picker.write().type_text(name);
                    }
                }
            }
            busy.set(false);
        });
    });
    let mut chosen = picker();
    if let Some(o) = options
        .iter()
        .find(|o| o.label.eq_ignore_ascii_case(chosen.query.trim()))
    {
        chosen.pick(o.clone());
    }
    rsx! {
        div { class: "mr-shop-entry",
            form {
                class: "mr-addcustom",
                onsubmit: move |e| {
                    e.prevent_default();
                    submit.call(chosen.clone());
                },
                Combobox {
                    label: "Add an item".to_string(),
                    placeholder: "Search or type a new item".to_string(),
                    options,
                    picker,
                    enterkeyhint: "done".to_string(),
                    on_accept: move |p| submit.call(p),
                }
                Button {
                    variant: ButtonVariant::Solid,
                    size: Size::Lg,
                    loading: busy(),
                    disabled: picker.read().query.trim().is_empty(),
                    submit: true,
                    "Add"
                }
            }
            if !message().is_empty() {
                div { role: "status", "{message}" }
            }
        }
        if let Some(Ok(rows)) = recent() {
            if !rows.is_empty() {
                div { class: "mr-buy-again",
                    span { "Buy again" }
                    for r in rows {
                        {
                            let due = r.interval.is_some_and(|n| r.days >= n);
                            let label = if due {
                                format!("{} · last bought {} days ago · Due soon", r.name, r.days)
                            } else {
                                format!("{} · {} days ago", r.name, r.days)
                            };
                            rsx! {
                                Button {
                                    variant: ButtonVariant::Outline,
                                    disabled: busy(),
                                    onclick: move |_| {
                                        let mut p = Picker::default();
                                        p.pick(ComboOption::new(r.id, r.name.clone()));
                                        submit.call(p);
                                    },
                                    "+ {label}"
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
