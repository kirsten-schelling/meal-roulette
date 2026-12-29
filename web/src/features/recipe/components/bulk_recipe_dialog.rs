use crate::components::ui::{
    Alert, Button, ButtonVariant, ComboOption, Input, Modal, Select, SelectOption, Spinner, Tone,
};
use crate::features::recipe::components::recipe_fields::{positive_count, use_recipe_catalogs};
use crate::features::recipe::components::tag_picker::{TagChoice, TagPicker};
use crate::features::recipe::hooks::use_recipe::update_recipes;
use crate::models::{difficulty_label, error_message};
use dioxus::prelude::*;
use domain::field_change::FieldChange;
use domain::recipe::{BulkRecipeUpdate, RecipeOverview};
use std::str::FromStr;
use uuid::Uuid;

/// The select value meaning "leave each recipe as it is".
const KEEP: &str = "keep";

/// Sets the protein, cuisine, difficulty, healthiness, time and servings of every recipe
/// in `recipes` at once, and adds or removes tags. Each field starts on "leave as is",
/// so only what is changed here changes. `on_saved` gets how many recipes changed.
#[component]
pub fn BulkRecipeDialog(
    recipes: Vec<RecipeOverview>,
    on_close: EventHandler<()>,
    on_saved: EventHandler<u64>,
) -> Element {
    let catalogs = use_recipe_catalogs();
    let mut protein = use_signal(|| KEEP.to_string());
    let mut cuisine = use_signal(|| KEEP.to_string());
    let mut difficulty = use_signal(|| KEEP.to_string());
    let mut healthiness = use_signal(|| KEEP.to_string());
    let mut time_mins = use_signal(String::new);
    let mut servings = use_signal(String::new);
    let add_tags = use_signal(Vec::<TagChoice>::new);
    let remove_tags = use_signal(Vec::<TagChoice>::new);
    let mut saving = use_signal(|| false);
    let mut error = use_signal(|| None as Option<String>);

    let ids: Vec<Uuid> = recipes.iter().map(|r| r.recipe.id).collect();
    let count = ids.len();
    let title = match count {
        1 => "Edit 1 recipe".to_string(),
        n => format!("Edit {n} recipes"),
    };

    let mut protein_options = vec![SelectOption::new(KEEP, "Leave as is")];
    protein_options.extend(catalogs.protein_options().into_iter().map(select_option));
    let mut cuisine_options = vec![
        SelectOption::new(KEEP, "Leave as is"),
        SelectOption::new("", "No cuisine"),
    ];
    cuisine_options.extend(catalogs.cuisine_options().into_iter().map(select_option));
    let mut difficulty_options = vec![
        SelectOption::new(KEEP, "Leave as is"),
        SelectOption::new("0", "Not rated"),
    ];
    difficulty_options.extend(
        (1..=5).map(|d| SelectOption::new(d.to_string(), format!("{d} {}", difficulty_label(d)))),
    );
    let mut healthiness_options = vec![
        SelectOption::new(KEEP, "Leave as is"),
        SelectOption::new("", "Not rated"),
    ];
    healthiness_options.extend((1..=5).map(|h| SelectOption::new(h.to_string(), format!("{h}/5"))));

    let adding = add_tags();
    let removing = remove_tags();
    let add_options: Vec<ComboOption> = catalogs
        .tag_options()
        .into_iter()
        .filter(|o| !removing.iter().any(|t| t.id == Some(o.id)))
        .collect();
    let mut remove_options: Vec<ComboOption> = Vec::new();
    for tag in recipes.iter().flat_map(|r| r.tags.iter()) {
        let taken = adding.iter().any(|t| t.id == Some(tag.id));
        if !taken && !remove_options.iter().any(|o| o.id == tag.id) {
            remove_options.push(ComboOption::new(tag.id, tag.name.clone()));
        }
    }
    remove_options.sort_by(|a, b| a.label.cmp(&b.label));

    let time_check = count_change(&time_mins(), "Time");
    let servings_check = count_change(&servings(), "Servings");
    let changes = match (&time_check, &servings_check) {
        (Ok(time), Ok(serves)) => Some(BulkRecipeUpdate {
            main_protein_id: required(picked(&protein())),
            cuisine_id: picked(&cuisine()),
            difficulty: required(picked(&difficulty())),
            time_mins: time.clone(),
            servings: serves.clone(),
            healthiness: picked(&healthiness()),
            add_tags: adding.iter().map(TagChoice::entry).collect(),
            remove_tags: removing.iter().filter_map(|t| t.id).collect(),
        }),
        _ => None,
    };
    let unchanged = changes.as_ref().is_some_and(|c| {
        c.main_protein_id == FieldChange::Keep
            && c.cuisine_id == FieldChange::Keep
            && c.difficulty == FieldChange::Keep
            && c.time_mins == FieldChange::Keep
            && c.servings == FieldChange::Keep
            && c.healthiness == FieldChange::Keep
            && c.add_tags.is_empty()
            && c.remove_tags.is_empty()
    });
    let can_save = changes.is_some() && !unchanged;

    let save = move |_| {
        let Some(changes) = changes.clone() else {
            return;
        };
        if saving() {
            return;
        }
        saving.set(true);
        error.set(None);
        let ids = ids.clone();
        spawn(async move {
            match update_recipes(ids, changes).await {
                Ok(changed) => on_saved.call(changed),
                Err(e) => error.set(Some(error_message(&e))),
            }
            saving.set(false);
        });
    };

    rsx! {
        Modal {
            title,
            focus_dialog: true,
            on_close: move |_| on_close.call(()),

            div { class: "mr-dialog-form",
                Select {
                    label: "Main protein".to_string(),
                    value: protein(),
                    options: protein_options,
                    searchable: true,
                    onchange: move |v: String| protein.set(v),
                }
                Select {
                    label: "Cuisine".to_string(),
                    value: cuisine(),
                    options: cuisine_options,
                    onchange: move |v: String| cuisine.set(v),
                }
                div { class: "mr-form-grid",
                    Select {
                        label: "Difficulty".to_string(),
                        value: difficulty(),
                        options: difficulty_options,
                        onchange: move |v: String| difficulty.set(v),
                    }
                    Select {
                        label: "Healthiness".to_string(),
                        value: healthiness(),
                        options: healthiness_options,
                        onchange: move |v: String| healthiness.set(v),
                    }
                    Input {
                        label: "Time (mins)".to_string(),
                        inputmode: "numeric".to_string(),
                        value: time_mins(),
                        oninput: move |e: FormEvent| time_mins.set(e.value()),
                        placeholder: "Leave as is".to_string(),
                        error: time_check.clone().err(),
                    }
                    Input {
                        label: "Servings".to_string(),
                        inputmode: "numeric".to_string(),
                        value: servings(),
                        oninput: move |e: FormEvent| servings.set(e.value()),
                        placeholder: "Leave as is".to_string(),
                        error: servings_check.clone().err(),
                    }
                }
                TagPicker {
                    label: "Add tags".to_string(),
                    options: add_options,
                    selected: add_tags,
                }
                TagPicker {
                    label: "Remove tags".to_string(),
                    options: remove_options,
                    selected: remove_tags,
                    can_create: false,
                }

                if let Some(msg) = error() {
                    Alert { tone: Tone::Red, title: "Couldn't save the changes", "{msg}" }
                }
            }

            div { class: "mr-dialog-foot",
                Button {
                    variant: ButtonVariant::Ghost,
                    onclick: move |_| on_close.call(()),
                    "Cancel"
                }
                Button {
                    variant: ButtonVariant::Solid,
                    disabled: saving() || !can_save,
                    onclick: save,
                    if saving() {
                        Spinner {}
                    } else {
                        "Apply to {count}"
                    }
                }
            }
        }
    }
}

fn select_option(option: ComboOption) -> SelectOption {
    SelectOption::new(option.id.to_string(), option.label)
}

/// A select value as a change: `KEEP` leaves it, empty clears it, a value sets it.
fn picked<T: FromStr>(value: &str) -> FieldChange<Option<T>> {
    match value {
        KEEP => FieldChange::Keep,
        _ => FieldChange::Set(value.parse().ok()),
    }
}

/// For a field with no "none" option: only a real value counts as a change.
fn required<T>(change: FieldChange<Option<T>>) -> FieldChange<T> {
    match change {
        FieldChange::Set(Some(value)) => FieldChange::Set(value),
        _ => FieldChange::Keep,
    }
}

/// A number field where empty means "leave as is".
fn count_change(value: &str, name: &str) -> Result<FieldChange<i16>, String> {
    if value.trim().is_empty() {
        return Ok(FieldChange::Keep);
    }
    positive_count(value, name).map(FieldChange::Set)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_number_leaves_the_field_alone() {
        assert_eq!(count_change("", "Time"), Ok(FieldChange::Keep));
        assert_eq!(count_change("  ", "Time"), Ok(FieldChange::Keep));
    }

    #[test]
    fn a_number_sets_the_field_or_explains_why_not() {
        assert_eq!(count_change("30", "Time"), Ok(FieldChange::Set(30)));
        assert_eq!(
            count_change("0", "Time"),
            Err("Time must be at least 1".to_string())
        );
        assert_eq!(count_change("30", "Time"), Ok(FieldChange::Set(30)));
    }

    #[test]
    fn a_select_value_keeps_clears_or_sets() {
        assert_eq!(picked::<i16>(KEEP), FieldChange::Keep);
        assert_eq!(picked::<i16>(""), FieldChange::Set(None));
        assert_eq!(picked::<i16>("3"), FieldChange::Set(Some(3)));
        assert_eq!(required(picked::<i16>("")), FieldChange::Keep);
    }
}
