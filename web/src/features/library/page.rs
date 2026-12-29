use crate::components::ui::{
    Alert, Button, ButtonVariant, CellAlign, Checkbox, Column, ConfirmDialog, DataTable, Heading,
    Icon, IconButton, IconName, Input, Size, Spinner, Tabs, Text, Tone,
};
use crate::features::cuisine::hooks::use_cuisine::use_get_cuisines;
use crate::features::ingredient::hooks::use_ingredient::{
    delete_ingredient, delete_ingredient_cascade, get_ingredient_references, use_get_ingredients,
};
use crate::features::library::components::{
    BlockedDeleteDialog, BulkIngredientDialog, IngredientDialog, LookupCard, ManageListsDialog,
    ManageTab, OtherItemDialog, PromoteItemDialog,
};
use crate::features::protein::hooks::use_protein::use_get_proteins;
use crate::features::shopping_list::components::ManageCategoriesDialog;
use crate::features::shopping_list::hooks::use_shopping_categories::use_shopping_categories;
use crate::features::shopping_list::hooks::use_shopping_items::{
    delete_shopping_item, use_shopping_items,
};
use crate::features::tag::hooks::use_tag::use_get_tags;
use crate::features::unit::hooks::use_unit::use_get_units;
use crate::hooks::use_toast::use_toast;
use crate::models::error_message;
use dioxus::prelude::*;
use domain::ingredient::Ingredient;
use domain::shopping_category::ShoppingCategory;
use domain::shopping_item::ShoppingItem;
use domain::usage::Reference;
use std::collections::HashMap;
use uuid::Uuid;

/// Flattens a lookup fetch into the names the rail cards show — the error
/// becomes a plain message so the card's props stay simple.
fn names_from<T>(
    fetched: &Option<Result<Vec<T>, ServerFnError>>,
    name: impl Fn(&T) -> String,
) -> Option<Result<Vec<String>, String>> {
    match fetched {
        None => None,
        Some(Ok(items)) => Some(Ok(items.iter().map(name).collect())),
        Some(Err(e)) => Some(Err(error_message(e))),
    }
}

/// A cell naming the category `id` points at, muted when there is none.
fn category_cell(names: &HashMap<Uuid, String>, id: Option<Uuid>) -> Element {
    match id.and_then(|id| names.get(&id)) {
        Some(name) => rsx! { "{name}" },
        None => rsx! {
            span { class: "mr-text--muted", "None" }
        },
    }
}

/// Which other-item dialog is open: none, a fresh one, or one editing a row.
#[derive(Clone, PartialEq)]
enum ItemForm {
    Closed,
    Adding,
    Editing(ShoppingItem),
}

/// Which ingredient dialog is open: none, a fresh one, or one editing a row.
#[derive(Clone, PartialEq)]
enum IngredientForm {
    Closed,
    Adding,
    Editing(Ingredient),
}

/// The Library: everything recipes are built from. Ingredients are the main
/// table (they grow into the base ingredient library); the tiny lookup lists
/// (cuisines / proteins / units / tags) live in a rail, managed through a dialog.
#[component]
pub fn Library(manage: String) -> Element {
    let mut ingredients = use_get_ingredients();
    let mut cuisines = use_get_cuisines();
    let mut proteins = use_get_proteins();
    let mut units = use_get_units();
    let mut tags = use_get_tags();
    let toast = use_toast();
    let mut categories = use_shopping_categories();
    let mut items = use_shopping_items();
    let mut managing_categories = use_signal(|| false);
    let mut item_form = use_signal(|| ItemForm::Closed);
    let mut deleting_item = use_signal(|| None as Option<ShoppingItem>);
    let mut promoting = use_signal(|| None::<ShoppingItem>);
    let mut query = use_signal(String::new);
    let mut tab = use_signal(|| 0usize);
    let mut by_category = use_signal(|| false);
    let mut selecting = use_signal(|| false);
    let mut selected = use_signal(Vec::<Uuid>::new);
    let mut bulk_editing = use_signal(|| false);

    // Which manage tab is open, if any — `None` means the dialog is closed.
    let mut managing = use_signal(|| match manage.as_str() {
        "cuisines" => Some(ManageTab::Cuisines),
        "proteins" => Some(ManageTab::Proteins),
        "units" => Some(ManageTab::Units),
        "tags" => Some(ManageTab::Tags),
        _ => None,
    });
    let mut form = use_signal(|| IngredientForm::Closed);
    let mut deleting = use_signal(|| None as Option<Ingredient>);
    let mut delete_busy = use_signal(|| false);
    let mut blocked = use_signal(|| None as Option<(Ingredient, Vec<Reference>)>);

    let mut delete_confirmed = move |ingredient: Ingredient| {
        if delete_busy() {
            return;
        }
        delete_busy.set(true);
        spawn(async move {
            match delete_ingredient(ingredient.id).await {
                Ok(_) => {
                    ingredients.restart();
                    toast.show(
                        Some("Deleted".to_string()),
                        format!("{} was deleted.", ingredient.name),
                        Tone::Green,
                    );
                }
                Err(e) => match get_ingredient_references(ingredient.id).await {
                    Ok(references) if !references.is_empty() => {
                        blocked.set(Some((ingredient, references)));
                    }
                    _ => toast.show(
                        Some("Couldn't delete".to_string()),
                        error_message(&e),
                        Tone::Red,
                    ),
                },
            }
            deleting.set(None);
            delete_busy.set(false);
        });
    };

    let mut cascade_confirmed = move |ingredient: Ingredient| {
        if delete_busy() {
            return;
        }
        delete_busy.set(true);
        spawn(async move {
            match delete_ingredient_cascade(ingredient.id).await {
                Ok(_) => {
                    ingredients.restart();
                    toast.show(
                        Some("Deleted".to_string()),
                        format!("{} was deleted.", ingredient.name),
                        Tone::Green,
                    );
                }
                Err(e) => toast.show(
                    Some("Couldn't delete".to_string()),
                    error_message(&e),
                    Tone::Red,
                ),
            }
            blocked.set(None);
            delete_busy.set(false);
        });
    };

    let category_names: HashMap<Uuid, String> = match &*categories.read() {
        Some(Ok(list)) => list
            .iter()
            .map(|c: &ShoppingCategory| (c.id, c.name.clone()))
            .collect(),
        _ => HashMap::new(),
    };

    let mut delete_item_confirmed = move |item: ShoppingItem| {
        if delete_busy() {
            return;
        }
        delete_busy.set(true);
        spawn(async move {
            match delete_shopping_item(item.id).await {
                Ok(_) => {
                    items.restart();
                    toast.show(
                        Some("Deleted".to_string()),
                        format!("{} was deleted.", item.name),
                        Tone::Green,
                    );
                }
                Err(e) => toast.show(
                    Some("Couldn't delete".to_string()),
                    error_message(&e),
                    Tone::Red,
                ),
            }
            deleting_item.set(None);
            delete_busy.set(false);
        });
    };

    let search = query().trim().to_lowercase();
    let category = |id: Option<Uuid>| {
        id.and_then(|id| category_names.get(&id))
            .map_or("", String::as_str)
    };
    let matches = |name: &str, id| {
        name.to_lowercase().contains(&search) || category(id).to_lowercase().contains(&search)
    };
    let sort_key = |name: &str, id| {
        (
            by_category().then(|| category(id).to_lowercase()),
            name.to_lowercase(),
        )
    };
    let mut filtered = ingredients();
    if let Some(Ok(list)) = &mut filtered {
        list.retain(|i| matches(&i.name, i.shopping_category_id));
        list.sort_by_cached_key(|i| sort_key(&i.name, i.shopping_category_id));
    }
    let mut shopping = items();
    if let Some(Ok(list)) = &mut shopping {
        list.retain(|i| i.ingredient_id.is_none() && matches(&i.name, i.shopping_category_id));
        list.sort_by_cached_key(|i| sort_key(&i.name, i.shopping_category_id));
    }
    let item_names = category_names.clone();
    let item_columns: Vec<Column<ShoppingItem>> = vec![
        Column::new("Item", |i: &ShoppingItem| {
            rsx! {
                span { class: "mr-cell-strong", "{i.name}" }
            }
        }),
        Column::new("Category", move |i: &ShoppingItem| {
            category_cell(&item_names, i.shopping_category_id)
        }),
        Column::new("", move |i: &ShoppingItem| {
            let to_promote = i.clone();
            let to_edit = i.clone();
            let to_delete = i.clone();
            rsx! {
                div { class: "mr-rowactions",
                    Button {
                        variant: ButtonVariant::Outline,
                        size: Size::Sm,
                        disabled: !matches!(&*ingredients.read(), Some(Ok(_))),
                        onclick: move |_| promoting.set(Some(to_promote.clone())),
                        "Use as ingredient"
                    }
                    IconButton {
                        label: format!("Edit {}", i.name),
                        onclick: move |_| item_form.set(ItemForm::Editing(to_edit.clone())),
                        Icon { name: IconName::Edit }
                    }
                    IconButton {
                        label: format!("Delete {}", i.name),
                        danger: true,
                        onclick: move |_| deleting_item.set(Some(to_delete.clone())),
                        Icon { name: IconName::X }
                    }
                }
            }
        })
        .align(CellAlign::End)
        .interactive(),
    ];

    let ingredient_names = category_names.clone();
    let columns: Vec<Column<Ingredient>> = vec![
        Column::new("Ingredient", |i: &Ingredient| {
            rsx! {
                span { class: "mr-cell-strong", "{i.name}" }
            }
        }),
        Column::new("Category", move |i: &Ingredient| {
            category_cell(&ingredient_names, i.shopping_category_id)
        }),
        Column::new("", move |i: &Ingredient| {
            let to_edit = i.clone();
            let to_delete = i.clone();
            rsx! {
                div { class: "mr-rowactions",
                    IconButton {
                        label: format!("Edit {}", i.name),
                        onclick: move |_| form.set(IngredientForm::Editing(to_edit.clone())),
                        Icon { name: IconName::Edit }
                    }
                    IconButton {
                        label: format!("Delete {}", i.name),
                        danger: true,
                        onclick: move |_| deleting.set(Some(to_delete.clone())),
                        Icon { name: IconName::X }
                    }
                }
            }
        })
        .align(CellAlign::End)
        .interactive(),
    ];

    let open_form = form();
    let visible: Vec<_> = match &filtered {
        Some(Ok(list)) => list.iter().map(|i| i.id).collect(),
        _ => Vec::new(),
    };
    let selected_rows: Vec<_> = visible
        .iter()
        .enumerate()
        .filter_map(|(index, id)| selected.read().contains(id).then_some(index))
        .collect();
    let selected_ids: Vec<_> = selected_rows.iter().map(|&i| visible[i]).collect();

    rsx! {
        div { class: "mr-page",
            div { class: "mr-pagehead",
                div { class: "mr-pagehead__titles",
                    Heading { level: 1, "Library" }
                }
                div { class: "mr-pagehead__actions",
                    Button {
                        variant: ButtonVariant::Outline,
                        onclick: move |_| managing.set(Some(ManageTab::Cuisines)),
                        "Manage lists"
                    }
                    Button {
                        variant: ButtonVariant::Outline,
                        onclick: move |_| item_form.set(ItemForm::Adding),
                        Icon { name: IconName::Plus }
                        "Add shopping item"
                    }
                    Button {
                        variant: ButtonVariant::Solid,
                        onclick: move |_| form.set(IngredientForm::Adding),
                        Icon { name: IconName::Plus }
                        "Add ingredient"
                    }
                }
            }

            if let Some(tab) = managing() {
                ManageListsDialog {
                    initial_tab: tab,
                    on_close: move |_| {
                        managing.set(None);
                        cuisines.restart();
                        proteins.restart();
                        units.restart();
                        tags.restart();
                        // A renamed unit shows in the ingredient table too.
                        ingredients.restart();
                    },
                }
            }

            match open_form {
                IngredientForm::Closed => rsx! {},
                IngredientForm::Adding => rsx! {
                    IngredientDialog {
                        on_close: move |_| form.set(IngredientForm::Closed),
                        on_saved: move |_| {
                            ingredients.restart();
                            units.restart();
                            form.set(IngredientForm::Closed);
                        },
                    }
                },
                IngredientForm::Editing(ingredient) => rsx! {
                    IngredientDialog {
                        existing: ingredient,
                        on_close: move |_| form.set(IngredientForm::Closed),
                        on_saved: move |_| {
                            ingredients.restart();
                            units.restart();
                            form.set(IngredientForm::Closed);
                            toast
                                .show(
                                    Some("Saved".to_string()),
                                    "The ingredient is updated.".to_string(),
                                    Tone::Green,
                                );
                        },
                    }
                },
            }

            match item_form() {
                ItemForm::Closed => rsx! {},
                ItemForm::Adding => rsx! {
                    OtherItemDialog {
                        on_close: move |_| item_form.set(ItemForm::Closed),
                        on_saved: move |_| {
                            items.restart();
                            item_form.set(ItemForm::Closed);
                        },
                    }
                },
                ItemForm::Editing(item) => rsx! {
                    OtherItemDialog {
                        existing: item,
                        on_close: move |_| item_form.set(ItemForm::Closed),
                        on_saved: move |_| {
                            items.restart();
                            item_form.set(ItemForm::Closed);
                        },
                    }
                },
            }

            if let Some(item) = promoting() {
                if let Some(Ok(list)) = ingredients() {
                    PromoteItemDialog {
                        matches: list.into_iter()
                            .filter(|i| i.name.trim().to_lowercase() == item.name.trim().to_lowercase())
                            .collect::<Vec<_>>(),
                        item: item.clone(),
                        categories: category_names.clone(),
                        on_close: move |_| promoting.set(None),
                        on_saved: move |_| {
                            promoting.set(None);
                            items.restart();
                            ingredients.restart();
                            toast.show(None, "Available in recipes.".to_string(), Tone::Green);
                        },
                    }
                }
            }

            if let Some(item) = deleting_item() {
                ConfirmDialog {
                    title: format!("Delete {}?", item.name),
                    confirm_label: "Delete".to_string(),
                    danger: true,
                    loading: delete_busy(),
                    on_confirm: move |_| delete_item_confirmed(item.clone()),
                    on_cancel: move |_| {
                        if !delete_busy() {
                            deleting_item.set(None);
                        }
                    },
                    Text { "This removes it for good, along with any shopping list lines for it." }
                }
            }

            if bulk_editing() {
                BulkIngredientDialog {
                    ids: selected_ids.clone(),
                    on_close: move |_| bulk_editing.set(false),
                    on_saved: move |_| {
                        bulk_editing.set(false);
                        selected.set(Vec::new());
                        selecting.set(false);
                        ingredients.restart();
                        toast
                            .show(
                                Some("Saved".to_string()),
                                "The ingredients are updated.".to_string(),
                                Tone::Green,
                            );
                    },
                }
            }

            if !selected_ids.is_empty() && !bulk_editing() {
                div { class: "mr-bulkbar",
                    Text { small: true, "{selected_ids.len()} selected" }
                    Button {
                        variant: ButtonVariant::Solid,
                        size: Size::Sm,
                        onclick: move |_| bulk_editing.set(true),
                        "Edit selected"
                    }
                }
            }

            if managing_categories() {
                ManageCategoriesDialog {
                    categories: categories(),
                    on_changed: move |_| categories.restart(),
                    on_close: move |_| managing_categories.set(false),
                }
            }

            if let Some(ingredient) = deleting() {
                ConfirmDialog {
                    title: format!("Delete {}?", ingredient.name),
                    confirm_label: "Delete".to_string(),
                    danger: true,
                    loading: delete_busy(),
                    on_confirm: move |_| delete_confirmed(ingredient.clone()),
                    on_cancel: move |_| {
                        if !delete_busy() {
                            deleting.set(None);
                        }
                    },
                    Text {
                        "This removes it for good. If a recipe or a shopping list still uses it, the delete is refused."
                    }
                }
            }

            if let Some((ingredient, references)) = blocked() {
                BlockedDeleteDialog {
                    name: ingredient.name.clone(),
                    references,
                    cascade_warning: Some(
                        "Delete anyway takes it out of these recipes and shopping lists, then deletes it. The recipes and lists themselves are kept."
                            .to_string(),
                    ),
                    busy: delete_busy(),
                    on_cascade: move |_| cascade_confirmed(ingredient.clone()),
                    on_close: move |_| {
                        if !delete_busy() {
                            blocked.set(None);
                        }
                    },
                }
            }

            div { class: "mr-library",
                div { class: "mr-library__main",
                    div { class: "mr-library__filters",
                        Input {
                            label: "Search by name or category".to_string(),
                            kind: "search".to_string(),
                            value: query(),
                            oninput: move |e: FormEvent| {
                                selected.set(Vec::new());
                                query.set(e.value());
                            },
                        }
                        Tabs {
                            labels: vec!["All".into(), "Ingredients".into(), "Shopping".into()],
                            selected: tab(),
                            panel_id: "mr-library-results".to_string(),
                            on_select: move |index| {
                                selected.set(Vec::new());
                                selecting.set(false);
                                tab.set(index);
                            },
                        }
                        div { class: "mr-pagehead__actions",
                            Checkbox {
                                label: "Sort by category".to_string(),
                                checked: by_category(),
                                onchange: move |value| {
                                    selected.set(Vec::new());
                                    by_category.set(value);
                                },
                            }
                            if tab() != 2 {
                                Button {
                                    variant: ButtonVariant::Outline,
                                    onclick: move |_| {
                                        selected.set(Vec::new());
                                        selecting.set(!selecting());
                                    },
                                    if selecting() {
                                        "Cancel selection"
                                    } else {
                                        "Select ingredients"
                                    }
                                }
                            }
                        }
                    }
                    div { id: "mr-library-results", role: "tabpanel",
                        if tab() != 2 {
                            Heading { level: 2, "Ingredients" }
                            match filtered {
                                None => rsx! {
                                    div { class: "mr-tablepanel mr-tablestate", Spinner {} }
                                },
                                Some(Err(e)) => rsx! {
                                    Alert { tone: Tone::Red, title: "Couldn't load ingredients", "{error_message(&e)}" }
                                },
                                Some(Ok(list)) => rsx! {
                                    div { class: "mr-tablepanel",
                                        DataTable::<Ingredient> {
                                            columns: columns.clone(),
                                            rows: list,
                                            selectable: selecting(),
                                            selected: selected_rows.clone(),
                                            on_select: move |v: Vec<usize>| selected.set(v.iter().map(|&i| visible[i]).collect()),
                                            empty: "No ingredients to show. Try another search or add one."
                                                                                            .to_string(),
                                        }
                                    }
                                },
                            }
                        }
                        if tab() != 1 {
                            div { class: "mr-library__section",
                                Heading { level: 2, "Shopping items" }
                            }
                            match shopping {
                                None => rsx! {
                                    div { class: "mr-tablepanel mr-tablestate", Spinner {} }
                                },
                                Some(Err(e)) => rsx! {
                                    Alert { tone: Tone::Red, title: "Couldn't load other items", "{error_message(&e)}" }
                                },
                                Some(Ok(list)) => rsx! {
                                    div { class: "mr-tablepanel",
                                        DataTable::<ShoppingItem> {
                                            columns: item_columns.clone(),
                                            rows: list,
                                            empty: "No shopping items to show. Try another search or add one."
                                                                                            .to_string(),
                                        }
                                    }
                                },
                            }
                        }
                    }
                }

                aside { class: "mr-library__rail",
                    LookupCard {
                        title: "Shopping categories".to_string(),
                        names: names_from(&categories(), |c| c.name.clone()),
                        on_manage: move |_| managing_categories.set(true),
                    }
                    LookupCard {
                        title: "Cuisines".to_string(),
                        names: names_from(&cuisines(), |c| c.cuisine.name.clone()),
                        on_manage: move |_| managing.set(Some(ManageTab::Cuisines)),
                    }
                    LookupCard {
                        title: "Proteins".to_string(),
                        names: names_from(&proteins(), |p| p.protein.name.clone()),
                        on_manage: move |_| managing.set(Some(ManageTab::Proteins)),
                    }
                    LookupCard {
                        title: "Units".to_string(),
                        names: names_from(&units(), |u| u.unit.name.clone()),
                        on_manage: move |_| managing.set(Some(ManageTab::Units)),
                    }
                    LookupCard {
                        title: "Tags".to_string(),
                        names: names_from(&tags(), |t| t.tag.name.clone()),
                        on_manage: move |_| managing.set(Some(ManageTab::Tags)),
                    }
                }
            }
        }
    }
}
