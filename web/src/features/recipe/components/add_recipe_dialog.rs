use crate::components::ui::{
    Alert, Button, ButtonVariant, ComboOption, ConfirmDialog, Heading, Icon, IconName, Modal,
    Picker, Text, Textarea, Tone,
};
use crate::features::ingredient::hooks::use_ingredient::use_get_ingredients;
use crate::features::library::components::{ManageListsDialog, ManageTab};
use crate::features::recipe::components::import_from_link::{is_web_link, ImportFromLink};
use crate::features::recipe::components::ingredient_composer::{parse_qty, IngredientComposer};
use crate::features::recipe::components::ingredient_line::{
    ImportChoice, IngredientLine, RecipeLine,
};
use crate::features::recipe::components::recipe_fields::{
    options_from, use_recipe_catalogs, use_recipe_form, RecipeFields, Snapshot,
};
use crate::features::recipe::components::recipe_seed::RecipeSeed;
use crate::features::recipe::hooks::use_recipe::{
    import_ingredient_lines, save_recipe_draft, use_add_recipe,
};
use crate::features::unit::hooks::use_unit::use_get_units;
use crate::hooks::use_toast::use_toast;
use crate::models::error_message;
use dioxus::prelude::*;
use domain::ingredient::IngredientEntry;
use domain::recipe::RecipeDraft;
use domain::recipe_import::{ImportedIngredient, RecipeImport};
use domain::recipe_ingredient::RecipeIngredientEntry;
use domain::unit::UnitEntry;

#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct DraftContent {
    form: Snapshot,
    url: String,
    lines: Vec<RecipeLine>,
    pasted: String,
}

#[derive(Clone, PartialEq)]
pub struct SavedIdea {
    pub key: (uuid::Uuid, i32),
    pub label: String,
    content: DraftContent,
}

impl TryFrom<RecipeDraft> for SavedIdea {
    type Error = serde_json::Error;

    fn try_from(row: RecipeDraft) -> Result<Self, Self::Error> {
        let content: DraftContent = serde_json::from_value(row.content)?;
        let label = if content.form.title.trim().is_empty() {
            content.url.clone()
        } else {
            content.form.title.clone()
        };
        Ok(Self {
            key: (row.id, row.revision),
            label,
            content,
        })
    }
}

/// Units typed as new on earlier lines, offered again (tagged "New") so the next new
/// ingredient can be measured in them before anything is saved.
fn pending_units(lines: &[RecipeLine], saved: &[ComboOption]) -> Vec<ComboOption> {
    let mut pending: Vec<ComboOption> = Vec::new();
    for line in lines {
        let IngredientEntry::New {
            unit: Some(UnitEntry::New(name)),
            ..
        } = &line.ingredient
        else {
            continue;
        };
        let known = saved
            .iter()
            .chain(pending.iter())
            .any(|o| o.label.eq_ignore_ascii_case(name));
        if !known {
            pending.push(ComboOption::pending(name.clone()));
        }
    }
    pending
}

fn seeded_lines(seed: &RecipeSeed) -> Vec<RecipeLine> {
    seed.ingredient
        .iter()
        .map(|option| RecipeLine {
            id: 1,
            name: option.label.clone(),
            unit: option.hint.clone(),
            qty: String::new(),
            note: String::new(),
            optional: false,
            ingredient: IngredientEntry::Existing(option.id),
            import: None,
        })
        .collect()
}

// Lines are validated as they are added or edited, so the qty always parses here.
fn line_entries(lines: &[RecipeLine]) -> Vec<RecipeIngredientEntry> {
    lines
        .iter()
        .map(|l| RecipeIngredientEntry {
            ingredient: l.ingredient.clone(),
            qty: parse_qty(&l.qty).ok().flatten(),
            note: (!l.note.is_empty()).then(|| l.note.clone()),
            is_optional: l.optional,
            import_phrase: l.import.as_ref().map(|i| i.phrase.clone()),
        })
        .collect()
}

#[component]
pub fn AddRecipeDialog(
    on_close: EventHandler<()>,
    on_saved: EventHandler<()>,
    #[props(default)] seed: RecipeSeed,
    #[props(optional)] idea: Option<SavedIdea>,
) -> Element {
    let form = use_recipe_form(None);
    let previous = idea.as_ref().map(|draft| draft.key);
    let source = idea.as_ref().map(|draft| &draft.content);
    use_hook(|| match source {
        Some(saved) => form.restore(saved.form.clone()),
        None => form.prefill(&seed),
    });
    let mut url = use_signal(|| source.map(|s| s.url.clone()).unwrap_or_default());
    let mut pasted = use_signal(|| source.map(|s| s.pasted.clone()).unwrap_or_default());
    let mut paste_open = use_signal(|| !pasted.peek().is_empty());
    let mut composing = use_signal(|| false);
    let mut importing = use_signal(|| false);
    let mut saving_draft = use_signal(|| false);
    let mut action_error = use_signal(|| None as Option<String>);
    let mut pending = use_signal(|| None as Option<RecipeImport>);
    let catalogs = use_recipe_catalogs();
    let mut units = use_get_units();
    let mut ingredients = use_get_ingredients();

    // The manage-lists dialog stacks over this one so an in-progress recipe
    // survives a quick rename detour. `None` = closed.
    let mut managing = use_signal(|| None as Option<ManageTab>);
    let mut confirm_discard = use_signal(|| false);

    let mut lines = use_signal(|| {
        source
            .map(|s| s.lines.clone())
            .unwrap_or_else(|| seeded_lines(&seed))
    });
    // Hands out unique ids for the in-memory recipe lines (not persisted yet).
    let mut next_id =
        use_signal(|| lines.peek().iter().map(|l| l.id).max().unwrap_or_default() + 1);
    // Inline edit of an already-added line (one at a time).
    let mut editing_id = use_signal(|| None as Option<usize>);

    // Submit handle — hooks must be created during render, not in the click handler.
    let add_recipe = use_add_recipe();
    let toast = use_toast();
    use_effect(move || {
        if matches!(&*add_recipe.result.read(), Some(Ok(_))) {
            on_saved.call(());
            toast.show(
                Some("Success".to_string()),
                format!("{} added successfully!", form.title.peek().trim()),
                Tone::Green,
            );
        }
    });
    let saving = (add_recipe.loading)();
    let save_error = match &*add_recipe.result.read() {
        Some(Err(e)) => Some(error_message(e)),
        _ => None,
    };

    let ingredient_options = options_from(&ingredients(), |i| {
        ComboOption::new(i.id, i.name.clone()).with_hint(i.unit.clone())
    });
    let saved_units = options_from(&units(), |u| {
        ComboOption::new(u.unit.id, u.unit.name.clone())
    });

    let lines_now = lines();
    let line_count = lines_now.len();
    let mut unit_options = saved_units.clone();
    unit_options.extend(pending_units(&lines_now, &saved_units));
    let taken: Vec<String> = lines_now.iter().map(|l| l.name.to_lowercase()).collect();

    let content = DraftContent {
        form: form.snapshot(),
        url: url(),
        lines: lines_now.clone(),
        pasted: pasted(),
    };
    let dirty = source.map_or_else(
        || form.is_dirty() || !lines_now.is_empty() || !url().is_empty() || !pasted().is_empty(),
        |s| *s != content,
    );
    let mut missing = form.missing();
    if !pasted().trim().is_empty() {
        missing.push("Review or clear pasted ingredients".to_string());
    }
    if editing_id().is_some() {
        missing.push("Finish editing the ingredient".to_string());
    }
    let valid_url = is_web_link(url().trim());
    if !url().trim().is_empty() && !valid_url {
        missing.push("Enter a valid link or clear it".to_string());
    }
    let can_keep = valid_url || !form.title.read().trim().is_empty();
    let busy = saving || saving_draft() || importing();
    let keep = move |_: MouseEvent| {
        if saving_draft() || !can_keep {
            return;
        }
        let payload = match serde_json::to_value(&content) {
            Ok(data) => data,
            Err(e) => {
                action_error.set(Some(e.to_string()));
                return;
            }
        };
        saving_draft.set(true);
        spawn(async move {
            match save_recipe_draft(previous, payload).await {
                Ok(()) => {
                    toast.show(
                        Some("Idea saved".to_string()),
                        "Find it under Saved ideas in Recipes.".to_string(),
                        Tone::Green,
                    );
                    on_saved.call(());
                }
                Err(e) => action_error.set(Some(error_message(&e))),
            }
            saving_draft.set(false);
        });
    };
    let mut request_close = move || {
        if busy {
            return;
        }
        if dirty {
            confirm_discard.set(true);
        } else {
            on_close.call(());
        }
    };
    let save = move |_| {
        if let Some(mut recipe) = form.new_recipe(line_entries(&lines())) {
            recipe.from_draft = previous;
            recipe.source_url = valid_url.then(|| url().trim().to_owned());
            add_recipe.submit(recipe);
        }
    };

    let add_import = use_callback(move |items: Vec<ImportedIngredient>| {
        let first = next_id();
        let imported: Vec<RecipeLine> = items
            .into_iter()
            .enumerate()
            .map(|(i, ing)| {
                let matched = ing.use_suggestion;
                let chosen = match (&ing.suggestion, matched) {
                    (Some(s), true) => s.line.clone(),
                    _ => ing.as_new.clone(),
                };
                RecipeLine {
                    id: i + first,
                    name: chosen.name,
                    unit: chosen.unit,
                    qty: chosen
                        .qty
                        .map(|q| q.normalize().to_string())
                        .unwrap_or_default(),
                    note: chosen.note.unwrap_or_default(),
                    optional: false,
                    ingredient: chosen.ingredient,
                    import: Some(ImportChoice {
                        original: ing.original,
                        phrase: ing.phrase,
                        suggestion: ing.suggestion,
                        as_new: ing.as_new,
                        matched,
                    }),
                }
            })
            .collect();
        next_id.set(first + imported.len());
        let mut imported = imported;
        imported.sort_by_key(|line| {
            line.import.as_ref().is_some_and(|i| {
                i.matched
                    && (line.qty.is_empty() == i.as_new.qty.is_none())
                    && !line.note.contains("also ")
            })
        });
        lines.write().extend(imported);
    });
    let apply_import = use_callback(move |recipe: RecipeImport| {
        let mut form = form;
        form.title.set(recipe.title);
        if let Some(mins) = recipe.time_mins {
            form.time_mins.set(mins.to_string());
        }
        if let Some(servings) = recipe.servings {
            form.servings.set(servings.to_string());
        }
        url.set(recipe.source_url);
        lines.write().clear();
        editing_id.set(None);
        add_import.call(recipe.ingredients);
        pending.set(None);
    });
    let parse_paste = move |_| {
        if importing() {
            return;
        }
        importing.set(true);
        action_error.set(None);
        spawn(async move {
            match import_ingredient_lines(pasted()).await {
                Ok(items) => {
                    add_import.call(items);
                    pasted.set(String::new());
                    paste_open.set(false);
                }
                Err(e) => action_error.set(Some(error_message(&e))),
            }
            importing.set(false);
        });
    };
    let change_line = move |(id, picked): (usize, Picker)| {
        let mut lines = lines;
        let mut all = lines.write();
        let name = picked.query.trim().to_string();
        if all
            .iter()
            .any(|o| o.id != id && o.name.eq_ignore_ascii_case(&name))
        {
            return;
        }
        let Some(line) = all.iter_mut().find(|l| l.id == id) else {
            return;
        };
        let Some(import) = line.import.as_mut() else {
            return;
        };
        if let Some(opt) = picked.picked {
            if line.ingredient == IngredientEntry::Existing(opt.id) {
                return;
            }
            if let Some(s) = import
                .suggestion
                .as_ref()
                .filter(|s| s.line.ingredient == IngredientEntry::Existing(opt.id))
            {
                line.qty = s
                    .line
                    .qty
                    .map(|n| n.normalize().to_string())
                    .unwrap_or_default();
                line.note = s.line.note.clone().unwrap_or_default();
            } else if !line.unit.eq_ignore_ascii_case(&opt.hint) && !line.qty.is_empty() {
                line.note = format!("{} {} {}", line.qty, line.unit, line.note)
                    .trim()
                    .to_owned();
                line.qty.clear();
            }
            line.name = opt.label;
            line.unit = opt.hint;
            line.ingredient = IngredientEntry::Existing(opt.id);
            import.matched = import
                .suggestion
                .as_ref()
                .is_some_and(|s| s.line.ingredient == line.ingredient);
        } else if picked.new_name.is_some() {
            if matches!(&line.ingredient, IngredientEntry::New { name: n, .. } if *n == name) {
                return;
            }
            let IngredientEntry::New {
                purchase_size,
                unit,
                ..
            } = import.as_new.ingredient.clone()
            else {
                return;
            };
            line.qty = import
                .as_new
                .qty
                .map(|n| n.normalize().to_string())
                .unwrap_or_default();
            line.note = import.as_new.note.clone().unwrap_or_default();
            line.unit = import.as_new.unit.clone();
            line.ingredient = IngredientEntry::New {
                name: name.clone(),
                purchase_size,
                unit,
            };
            line.name = name;
            import.matched = false;
        }
    };

    if lines_now
        .iter()
        .enumerate()
        .any(|(index, line)| taken[..index].contains(&line.name.to_lowercase()))
    {
        missing.push("Resolve duplicate ingredient names".to_string());
    }
    rsx! {
        Modal {
            wide: true,
            focus_dialog: true,
            on_close: move |_| request_close(),
            title: (if previous.is_some() { "Finish recipe" } else { "Add recipe" }).to_string(),
            div { class: "mr-recipe-dialog",
                div { class: "mr-recipe-dialog__content",
                    ImportFromLink {
                        url,
                        loading: importing,
                        on_import: move |recipe: RecipeImport| {
                            if lines.read().is_empty() && form.title.read().trim().is_empty() {
                                apply_import.call(recipe);
                            } else {
                                pending.set(Some(recipe));
                            }
                        },
                        has_title: !form.title.read().trim().is_empty(),
                        on_title: move |text: String| {
                            let mut form = form;
                            form.title.set(text);
                        },
                    }
                    RecipeFields {
                        form,
                        cuisine_options: catalogs.cuisine_options(),
                        protein_options: catalogs.protein_options(),
                        tag_options: catalogs.tag_options(),
                        on_manage: move |tab: ManageTab| managing.set(Some(tab)),
                        div { class: "mr-recipe-lines",
                            Heading { level: 3, "Ingredients ({line_count})" }
                            div { class: "mr-inline-add",
                                Button {
                                    variant: ButtonVariant::Outline,
                                    onclick: move |_| composing.toggle(),
                                    Icon { name: IconName::Plus }
                                    if composing() {
                                        "Done adding"
                                    } else {
                                        "Add ingredient"
                                    }
                                }
                                Button {
                                    variant: ButtonVariant::Outline,
                                    onclick: move |_| paste_open.toggle(),
                                    if paste_open() {
                                        "Hide paste"
                                    } else {
                                        "Paste ingredients"
                                    }
                                }
                            }
                            if paste_open() {
                                Textarea {
                                    label: "Paste ingredients".to_string(),
                                    value: pasted(),
                                    oninput: move |e: FormEvent| pasted.set(e.value()),
                                    placeholder: "180 g orzo\n1 lemon\nSalt".to_string(),
                                }
                                Button {
                                    variant: ButtonVariant::Outline,
                                    disabled: busy || pasted().trim().is_empty(),
                                    onclick: parse_paste,
                                    "Review ingredients"
                                }
                            }
                            if composing() {
                                IngredientComposer {
                                    on_promoted: move |_| ingredients.restart(),
                                    ingredient_options: ingredient_options.clone(),
                                    unit_options: unit_options.clone(),
                                    taken: taken.clone(),
                                    on_manage_units: move |_| managing.set(Some(ManageTab::Units)),
                                    on_add: move |mut line: RecipeLine| {
                                        line.id = next_id();
                                        next_id += 1;
                                        lines.write().push(line);
                                    },
                                }
                            }
                            for line in lines_now.iter() {
                                IngredientLine {
                                    key: "{line.id}",
                                    line: line.clone(),
                                    editing: editing_id() == Some(line.id),
                                    ingredient_options: ingredient_options.clone(),
                                    on_change: change_line,
                                    taken: taken.clone(),
                                    on_edit: move |id: usize| editing_id.set(Some(id)),
                                    on_cancel: move |_| editing_id.set(None),
                                    on_save: move |updated: RecipeLine| {
                                        if let Some(l) = lines.write().iter_mut().find(|l| l.id == updated.id) {
                                            *l = updated;
                                        }
                                        editing_id.set(None);
                                    },
                                    on_remove: move |id: usize| lines.write().retain(|l| l.id != id),
                                }
                            }
                        }
                    }
                    if let Some(msg) = action_error().or(save_error) {
                        Alert {
                            tone: Tone::Red,
                            title: "Couldn’t finish that step",
                            "{msg}"
                        }
                    }
                }
                if !missing.is_empty() {
                    p { class: "mr-save-reasons",
                        "To save a recipe, check "
                        {missing.join(", ")}
                        "."
                    }
                }
                div { class: "mr-dialog-foot",
                    Button {
                        variant: ButtonVariant::Outline,
                        disabled: busy || !can_keep || editing_id().is_some(),
                        loading: saving_draft(),
                        onclick: keep,
                        "Save for later"
                    }
                    Button {
                        disabled: busy || !missing.is_empty(),
                        loading: saving,
                        onclick: save,
                        "Save recipe"
                    }
                }
            }
        }
        if let Some(recipe) = pending() {
            ConfirmDialog {
                title: "Replace recipe details?".to_string(),
                confirm_label: "Use import".to_string(),
                on_confirm: {
                    let imported = recipe.clone();
                    move |_| apply_import.call(imported.clone())
                },
                on_cancel: move |_| pending.set(None),
                Text {
                    "“{recipe.title}” would replace the title and all ingredient lines. Imported time and servings replace your values when available."
                }
                ul {
                    for item in &recipe.ingredients {
                        li { "{item.original}" }
                    }
                }
            }
        }
        if let Some(tab) = managing() {
            ManageListsDialog {
                initial_tab: tab,
                on_close: move |_| {
                    managing.set(None);
                    // Renames may have landed while it was open — refresh the
                    // catalogs feeding the comboboxes.
                    catalogs.restart();
                    units.restart();
                },
            }
        }

        if confirm_discard() {
            ConfirmDialog {
                title: "Discard this recipe?".to_string(),
                confirm_label: "Discard".to_string(),
                danger: true,
                on_confirm: move |_| on_close.call(()),
                on_cancel: move |_| confirm_discard.set(false),
                Text { "You've started filling it in. Closing now loses what you've entered." }
            }
        }
    }
}
