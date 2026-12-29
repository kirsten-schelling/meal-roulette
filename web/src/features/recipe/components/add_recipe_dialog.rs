use crate::components::ui::{
    Alert, Button, ButtonVariant, ComboOption, Combobox, ConfirmDialog, Heading, Modal, Picker,
    Size, Text, Textarea, Tone,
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
use crate::features::recipe::components::review_row::ReviewRow;
use crate::features::recipe::hooks::use_recipe::{
    import_ingredient_lines, save_recipe_draft, use_add_recipe,
};
use crate::features::unit::hooks::use_unit::use_get_units;
use crate::hooks::use_toast::use_toast;
use crate::models::{difficulty_label, error_message};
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

/// Which part of the form is open. One at a time, so the list stays short on a phone.
#[derive(Clone, Copy, PartialEq)]
enum Open {
    Protein,
    Line(usize),
    Lines,
    Details,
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
    let source = idea.as_ref().map(|draft| &draft.content);
    use_hook(|| match source {
        Some(saved) => form.restore(saved.form.clone()),
        None => form.prefill(&seed),
    });
    // Older drafts kept whatever was in the link box here, link or not.
    let (kept_link, kept_text) = source
        .map(|s| s.url.trim().to_owned())
        .map(|text| {
            if is_web_link(&text) {
                (text, String::new())
            } else {
                (String::new(), text)
            }
        })
        .unwrap_or_default();
    let mut url = use_signal(|| kept_link);
    let entry = use_signal(|| kept_text);
    let mut pasted = use_signal(|| source.map(|s| s.pasted.clone()).unwrap_or_default());
    let mut paste_open = use_signal(|| !pasted.peek().is_empty());
    let mut open = use_signal(|| None as Option<Open>);
    // The draft's id and revision once there is one.
    let mut draft_key = use_signal(|| idea.as_ref().map(|draft| draft.key));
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
    let current = move || DraftContent {
        form: form.snapshot(),
        url: url(),
        lines: lines(),
        pasted: pasted(),
    };
    // The content as last saved, or as the form opened.
    let mut stored = use_signal(current);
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

    let dirty = *stored.read() != current() || !entry().trim().is_empty();
    let duplicate = |index: usize| taken[..index].contains(&taken[index]);
    let has_duplicates = (0..line_count).any(duplicate);
    let to_review: Vec<(RecipeLine, String)> = lines_now
        .iter()
        .enumerate()
        .filter_map(|(index, line)| {
            let reason = if duplicate(index) {
                Some("Already in this recipe".to_string())
            } else {
                line.review_reason()
            };
            reason.map(|reason| (line.clone(), reason))
        })
        .collect();
    let settled: Vec<RecipeLine> = lines_now
        .iter()
        .filter(|line| !to_review.iter().any(|(other, _)| other.id == line.id))
        .cloned()
        .collect();
    let needs_protein = !form.protein.read().is_resolved();
    let detail_issues = form.missing_details();
    let review_count = to_review.len() + detail_issues.len() + usize::from(needs_protein);
    let complete = form.missing().is_empty()
        && !has_duplicates
        && pasted().trim().is_empty()
        && editing_id().is_none();
    let has_title = !form.title.read().trim().is_empty();
    let has_link = !url().is_empty();
    let started = has_title || has_link || line_count > 0;
    let can_keep = has_title || has_link;
    let busy = saving || saving_draft() || importing();
    let store = use_callback(move |then_close: bool| {
        if saving_draft() {
            return;
        }
        let content = current();
        let payload = match serde_json::to_value(&content) {
            Ok(data) => data,
            Err(e) => {
                action_error.set(Some(e.to_string()));
                return;
            }
        };
        saving_draft.set(true);
        action_error.set(None);
        spawn(async move {
            match save_recipe_draft(draft_key(), payload).await {
                Ok(key) => {
                    draft_key.set(Some(key));
                    stored.set(content);
                    if then_close {
                        toast.show(
                            Some("Draft saved".to_string()),
                            "Find it under Saved ideas in Recipes.".to_string(),
                            Tone::Green,
                        );
                        on_saved.call(());
                    }
                }
                Err(e) => action_error.set(Some(error_message(&e))),
            }
            saving_draft.set(false);
        });
    });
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
            recipe.from_draft = draft_key();
            recipe.source_url = Some(url()).filter(|link| !link.is_empty());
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
                        reviewed: false,
                    }),
                }
            })
            .collect();
        next_id.set(first + imported.len());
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
        open.set(None);
        store.call(false);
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
            import.reviewed = true;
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
            import.reviewed = true;
        }
    };

    let mut settle = move |id: usize| {
        if let Some(import) = lines
            .write()
            .iter_mut()
            .find(|l| l.id == id)
            .and_then(|l| l.import.as_mut())
        {
            import.reviewed = true;
        }
    };
    let mut toggle = move |part: Open| {
        open.set((open() != Some(part)).then_some(part));
        editing_id.set(None);
    };
    let line_editor = |line: &RecipeLine| {
        rsx! {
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
                    let id = updated.id;
                    if let Some(l) = lines.write().iter_mut().find(|l| l.id == id) {
                        *l = updated;
                    }
                    settle(id);
                    editing_id.set(None);
                },
                on_remove: move |id: usize| lines.write().retain(|l| l.id != id),
            }
        }
    };

    let mut about = Vec::new();
    if let Ok(mins @ 1..) = form.time_mins.read().trim().parse::<i16>() {
        about.push(format!("{mins} min"));
    }
    if let Ok(servings @ 1..) = form.servings.read().trim().parse::<i16>() {
        about.push(format!("Serves {servings}"));
    }
    if (form.difficulty)() > 0 {
        about.push(difficulty_label(i32::from((form.difficulty)())).to_owned());
    }
    let about = about.join(" · ");
    let heading = if has_title {
        form.title.read().trim().to_owned()
    } else {
        "Untitled recipe".to_string()
    };
    let new_count = settled
        .iter()
        .filter(|l| matches!(l.ingredient, IngredientEntry::New { .. }))
        .count();
    let settled_title = match (to_review.is_empty(), settled.len()) {
        (true, 1) => "1 ingredient".to_string(),
        (true, n) => format!("{n} ingredients"),
        (false, 1) => "1 other ingredient".to_string(),
        (false, n) => format!("{n} other ingredients"),
    };
    let settled_hint = match new_count {
        0 => "Matched".to_string(),
        n if n == settled.len() => "New to your library".to_string(),
        n => format!("Matched · {n} new to your library"),
    };
    let details_hint = if needs_protein {
        "Servings, time, difficulty, tags and more".to_string()
    } else {
        format!(
            "{} · Servings, time, tags and more",
            form.protein.read().query.trim()
        )
    };

    rsx! {
        Modal {
            wide: true,
            focus_dialog: true,
            on_close: move |_| request_close(),
            title: (if idea.is_some() { "Finish recipe" } else { "Add recipe" }).to_string(),
            div { class: "mr-recipe-dialog",
                div { class: "mr-recipe-dialog__content",
                    ImportFromLink {
                        entry,
                        loading: importing,
                        on_import: move |recipe: RecipeImport| {
                            if lines.read().is_empty() && form.title.read().trim().is_empty() {
                                apply_import.call(recipe);
                            } else {
                                pending.set(Some(recipe));
                            }
                        },
                        on_failed: move |link: String| {
                            if url.peek().is_empty() {
                                url.set(link);
                            }
                        },
                        has_title,
                        on_title: move |text: String| {
                            let mut form = form;
                            form.title.set(text);
                        },
                    }
                    if started {
                        section {
                            div { class: "mr-linesection",
                                h2 {
                                    if has_link {
                                        "From link"
                                    } else {
                                        "New recipe"
                                    }
                                }
                                span { role: "status",
                                    if saving_draft() {
                                        "Saving…"
                                    } else if dirty {
                                        "Not saved yet"
                                    } else if draft_key().is_some() {
                                        "Draft saved"
                                    }
                                }
                            }
                            Heading { level: 2, "{heading}" }
                            p { class: "mr-recipe-about",
                                "{about}"
                                if has_link {
                                    " · "
                                    a {
                                        class: "mr-textlink",
                                        href: "{url}",
                                        target: "_blank",
                                        rel: "noopener noreferrer",
                                        "View source"
                                    }
                                }
                            }
                        }
                        section {
                            if review_count > 0 {
                                div { class: "mr-linesection",
                                    h2 { "Needs review" }
                                    span { "{review_count}" }
                                }
                            }
                            for issue in detail_issues {
                                ReviewRow {
                                    key: "{issue}",
                                    title: issue.clone(),
                                    hint: "Needed before you can save the recipe".to_string(),
                                    action: "Fix".to_string(),
                                    open: false,
                                    ontoggle: move |_| open.set(Some(Open::Details)),
                                }
                            }
                            if needs_protein {
                                ReviewRow {
                                    title: "Main protein".to_string(),
                                    hint: "Required for rolling".to_string(),
                                    action: "Choose".to_string(),
                                    open: open() == Some(Open::Protein),
                                    ontoggle: move |_| toggle(Open::Protein),
                                    Combobox {
                                        placeholder: "Search or type a new protein".to_string(),
                                        options: catalogs.protein_options(),
                                        picker: form.protein,
                                    }
                                }
                            }
                            for (line, reason) in to_review.iter() {
                                {
                                    let id = line.id;
                                    let candidate = line
                                        .import
                                        .as_ref()
                                        .filter(|i| !i.matched && !i.reviewed)
                                        .and_then(|i| i.suggestion.as_ref())
                                        .and_then(|s| match s.line.ingredient {
                                            IngredientEntry::Existing(existing) => {
                                                Some(
                                                    ComboOption::new(existing, s.line.name.clone())
                                                        .with_hint(s.line.unit.clone()),
                                                )
                                            }
                                            _ => None,
                                        });
                                    let keep = if candidate.is_some() {
                                        format!("Keep “{}”", line.name)
                                    } else {
                                        "Looks right".to_string()
                                    };
                                    let use_label = candidate.as_ref().map(|c| format!("Use {}", c.label));
                                    let is_open = open() == Some(Open::Line(id));
                                    let settles = line.review_reason().is_some();
                                    rsx! {
                                        ReviewRow {
                                            key: "{id}",
                                            title: line.name.clone(),
                                            hint: reason.clone(),
                                            action: "Review".to_string(),
                                            open: is_open,
                                            ontoggle: move |_| toggle(Open::Line(id)),
                                            if is_open {
                                                {line_editor(line)}
                                                if settles {
                                                    div { class: "mr-fixes",
                                                        if let Some((option, label)) = candidate.zip(use_label) {
                                                            Button {
                                                                variant: ButtonVariant::Outline,
                                                                onclick: move |_| {
                                                                    let mut picked = Picker::default();
                                                                    picked.pick(option.clone());
                                                                    change_line((id, picked));
                                                                },
                                                                "{label}"
                                                            }
                                                        }
                                                        Button {
                                                            variant: ButtonVariant::Outline,
                                                            onclick: move |_| settle(id),
                                                            "{keep}"
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            if !settled.is_empty() {
                                ReviewRow {
                                    title: settled_title,
                                    hint: settled_hint,
                                    action: "View".to_string(),
                                    open: open() == Some(Open::Lines),
                                    ontoggle: move |_| toggle(Open::Lines),
                                    for line in settled.iter() {
                                        {line_editor(line)}
                                    }
                                }
                            }
                            ReviewRow {
                                title: "Details".to_string(),
                                hint: details_hint,
                                action: "Edit".to_string(),
                                open: open() == Some(Open::Details),
                                ontoggle: move |_| toggle(Open::Details),
                                RecipeFields {
                                    form,
                                    cuisine_options: catalogs.cuisine_options(),
                                    protein_options: catalogs.protein_options(),
                                    tag_options: catalogs.tag_options(),
                                    on_manage: move |tab: ManageTab| managing.set(Some(tab)),
                                }
                            }
                        }
                    }
                    if paste_open() {
                        div {
                            class: "mr-recipe-lines",
                            onmounted: move |e: MountedEvent| async move {
                                let _ = e.scroll_to(ScrollBehavior::Smooth).await;
                            },
                            Textarea {
                                label: "Paste ingredient lines".to_string(),
                                value: pasted(),
                                oninput: move |e: FormEvent| pasted.set(e.value()),
                                placeholder: "180 g orzo\n1 lemon\nSalt".to_string(),
                            }
                            Button {
                                variant: ButtonVariant::Outline,
                                disabled: busy || pasted().trim().is_empty(),
                                onclick: parse_paste,
                                "Add these ingredients"
                            }
                        }
                    }
                    if composing() {
                        div {
                            class: "mr-recipe-lines",
                            onmounted: move |e: MountedEvent| async move {
                                let _ = e.scroll_to(ScrollBehavior::Smooth).await;
                            },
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
                    }
                    if let Some(msg) = action_error().or(save_error) {
                        Alert {
                            tone: Tone::Red,
                            title: "Couldn’t finish that step",
                            "{msg}"
                        }
                    }
                }
                div { class: "mr-dialog-foot",
                    if complete {
                        Button {
                            size: Size::Lg,
                            full_width: true,
                            disabled: busy,
                            loading: saving,
                            onclick: save,
                            "Save recipe"
                        }
                    } else if started {
                        Button {
                            size: Size::Lg,
                            full_width: true,
                            disabled: busy || !can_keep || editing_id().is_some(),
                            loading: saving_draft(),
                            onclick: move |_| store.call(true),
                            "Done for now"
                        }
                    }
                    div { class: "mr-recipe-dialog__links",
                        button {
                            r#type: "button",
                            class: "mr-textlink",
                            aria_expanded: paste_open(),
                            onclick: move |_| paste_open.toggle(),
                            if paste_open() {
                                "Hide paste box"
                            } else {
                                "Paste ingredient lines"
                            }
                        }
                        button {
                            r#type: "button",
                            class: "mr-textlink",
                            aria_expanded: composing(),
                            onclick: move |_| composing.toggle(),
                            if composing() {
                                "Done adding"
                            } else {
                                "Add one ingredient"
                            }
                        }
                        if complete {
                            button {
                                r#type: "button",
                                class: "mr-textlink",
                                disabled: busy,
                                onclick: move |_| store.call(true),
                                "Save for later"
                            }
                        }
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
                title: (if draft_key().is_some() {
                    "Discard your changes?"
                } else {
                    "Discard this recipe?"
                })
                    .to_string(),
                confirm_label: "Discard".to_string(),
                danger: true,
                on_confirm: move |_| on_close.call(()),
                on_cancel: move |_| confirm_discard.set(false),
                Text {
                    if draft_key().is_some() {
                        "Your saved draft stays in Saved ideas. Changes since then will be lost."
                    } else {
                        "You've started filling it in. Closing now loses what you've entered."
                    }
                }
            }
        }
    }
}
