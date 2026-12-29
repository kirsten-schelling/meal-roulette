use crate::components::ui::{Alert, Button, ButtonVariant, Checkbox, Modal, Spinner, Tone};
use crate::features::shopping_list::hooks::use_shopping_list::{include_in_shop, shop_preview};
use crate::models::error_message;
use crate::router::Route;
use dioxus::prelude::*;
use uuid::Uuid;

#[component]
pub fn AddToShop(
    plan_id: Option<Uuid>,
    recipe_id: Option<Uuid>,
    /// A quiet text link, for a section heading.
    #[props(default)]
    link: bool,
) -> Element {
    let mut open = use_signal(|| false);
    rsx! {
        if link {
            button {
                r#type: "button",
                class: "mr-textlink",
                onclick: move |_| open.set(true),
                "Add to shop"
            }
        } else {
            Button { onclick: move |_| open.set(true), "Add to shopping" }
        }
        if open() {
            Preview {
                plan_id,
                recipe_id,
                on_close: move |_| open.set(false),
            }
        }
    }
}
#[component]
fn Preview(plan_id: Option<Uuid>, recipe_id: Option<Uuid>, on_close: EventHandler<()>) -> Element {
    let choices = use_resource(move || shop_preview(plan_id, recipe_id));
    let mut changed = use_signal(Vec::<Uuid>::new);
    let mut saving = use_signal(|| false);
    let mut error = use_signal(String::new);
    let navigator = use_navigator();
    rsx! {
        Modal {
            title: "Add to shopping".to_string(),
            on_close: move |_| on_close.call(()),
            match choices() {
                None => rsx! {
                    Spinner {}
                },
                Some(Err(e)) => rsx! {
                    Alert { tone: Tone::Red, title: "Couldn’t load ingredients", "{error_message(&e)}" }
                },
                Some(Ok(items)) => {
                    let selected: Vec<_> = items
                        .iter()
                        .filter(|i| {
                            (!i.asleep && !i.optional && !i.listed)
                                != changed.read().contains(&i.id)
                        })
                        .map(|i| i.id)
                        .collect();
                    let count = selected.len();
                    rsx! {
                        if items.is_empty() {
                            p { "No more ingredients to add." }
                        } else {
                            p { "Untick anything you already have. Choose sleeping items to buy them just this time." }
                        }
                        for item in items {
                            {
                                let id = item.id;
                                let hint = if item.asleep {
                                    " · Sleeping"
                                } else if item.listed {
                                    " · On list"
                                } else if item.optional {
                                    " · Optional"
                                } else {
                                    ""
                                };
                                rsx! {
                                    div { class: "mr-preview-row", key: "{id}",
                                        Checkbox {
                                            label: format!("{}{hint}", item.name),
                                            checked: selected.contains(&id),
                                            onchange: move |_| {
                                                if changed.read().contains(&id) {
                                                    changed.write().retain(|i| *i != id);
                                                } else {
                                                    changed.write().push(id);
                                                }
                                            },
                                        }
                                    }
                                }
                            }
                        }
                        if !error().is_empty() {
                            Alert { tone: Tone::Red, title: "Couldn’t add ingredients", "{error}" }
                        }
                        div { class: "mr-dialog-foot",
                            Link { class: "mr-textlink", to: Route::ShoppingList {}, "Open shopping list" }
                            Button {
                                variant: ButtonVariant::Solid,
                                loading: saving(),
                                disabled: count == 0,
                                onclick: move |_| {
                                    if saving() {
                                        return;
                                    }
                                    saving.set(true);
                                    let ids = selected.clone();
                                    spawn(async move {
                                        match include_in_shop(plan_id, recipe_id, ids).await {
                                            Ok(()) => {
                                                on_close.call(());
                                                navigator.push(Route::ShoppingList {});
                                            }
                                            Err(e) => error.set(error_message(&e)),
                                        }
                                        saving.set(false);
                                    });
                                },
                                "Add {count} to list"
                            }
                        }
                    }
                }
            }
        }
    }
}
