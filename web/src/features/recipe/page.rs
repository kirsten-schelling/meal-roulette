use crate::components::difficulty_badge::DifficultyBadge;
use crate::components::ui::{
    Alert, Badge, Button, ButtonVariant, CellAlign, Column, ConfirmDialog, DataTable, FilterField,
    Heading, Icon, IconButton, IconName, SearchBar, Size, Spinner, Text, Tone,
};
use crate::features::recipe::components::add_recipe_dialog::SavedIdea;
use crate::features::recipe::components::{
    AddRecipeDialog, BulkRecipeDialog, RecipeCard, ViewToggle,
};
use crate::features::recipe::filter::{
    matching, CUISINE, DIFFICULTY, HEALTHINESS, MAX_TIME, PROTEIN, SERVINGS, TAG,
};
use crate::features::recipe::hooks::use_recipe::{
    delete_recipe, delete_recipe_draft, use_get_recipe_drafts, use_get_recipe_overviews,
};
use crate::features::recipe::hooks::use_recipe_view::{use_recipe_view, RecipeView};
use crate::features::recipe::selection::{ids_at, rows_of, ticked};
use crate::features::roll::settings::DEFAULT_NUM_DAYS;
use crate::hooks::use_toast::use_toast;
use crate::hooks::use_today::use_today;
use crate::models::date_label;
use crate::models::error_message;
use crate::router::Route;
use dioxus::prelude::*;
use domain::recipe::{Recipe, RecipeOverview};
use std::collections::HashSet;
use uuid::Uuid;

/// Recipes needed to roll a first week: one per day of the roll page's default.
const FIRST_WEEK_RECIPES: usize = DEFAULT_NUM_DAYS;

/// How many tags a table row shows before summarising the rest as "+N".
const TAGS_SHOWN: usize = 3;

pub fn healthiness_badge(healthiness: Option<i16>) -> Element {
    match healthiness {
        Some(h) => {
            let tone = match h {
                1 | 2 => Tone::Red,
                3 => Tone::Amber,
                _ => Tone::Green,
            };
            rsx! {
                Badge { tone, "{h}/5" }
            }
        }
        None => rsx! {
            span { class: "mr-text--muted", "Not rated" }
        },
    }
}

fn muted_or(value: &Option<String>) -> Element {
    match value {
        Some(v) => rsx! { "{v}" },
        None => rsx! {
            span { class: "mr-text--muted", "None" }
        },
    }
}

#[component]
pub fn Recipes() -> Element {
    let mut recipes = use_get_recipe_overviews();
    let mut adding = use_signal(|| false);
    static QUERY: GlobalSignal<String> = Signal::global(String::new);
    static CHIPS: GlobalSignal<Vec<String>> = Signal::global(Vec::new);
    static QUICK: GlobalSignal<bool> = Signal::global(|| false);
    static OVERDUE: GlobalSignal<bool> = Signal::global(|| false);
    let mut query = QUERY.resolve();
    let mut chips = CHIPS.resolve();
    let mut quick = QUICK.resolve();
    let mut overdue = OVERDUE.resolve();
    let today = use_today();
    let mut suggestions = use_signal(|| None::<usize>);
    let mut drafts = use_get_recipe_drafts();
    let mut resuming = use_signal(|| None::<SavedIdea>);
    let mut discarding = use_signal(|| None::<SavedIdea>);
    let mut removing = use_signal(|| false);
    // Ticked recipes by id, shared by the table and the cards.
    let mut selection = use_signal(HashSet::<Uuid>::new);
    let mut selecting = use_signal(|| false);
    // The recipes in the bulk edit dialog; empty = no dialog.
    let mut editing = use_signal(Vec::<RecipeOverview>::new);
    let toast = use_toast();
    let navigator = use_navigator();
    // The recipes waiting on the delete confirmation; empty = no dialog.
    let mut deleting = use_signal(Vec::<Recipe>::new);
    let mut delete_busy = use_signal(|| false);
    let mut search_reset = use_signal(|| 0u32);
    let mut view = use_recipe_view();

    // The rows actually on screen; selection indexes and row clicks refer to these.
    let visible = use_memo(move || match &*recipes.read() {
        Some(Ok(list)) => {
            let mut matches = matching(list, &query(), &chips());
            if quick() {
                matches.retain(|row| (1..30).contains(&row.recipe.time_mins));
            }
            if overdue() {
                matches.retain(|row| {
                    row.last_cooked.is_none_or(|date| {
                        today().is_some_and(|now| (now - date).whole_days() >= 28)
                    })
                });
            }
            matches
        }
        _ => Vec::new(),
    });

    // Only recipes on screen stay ticked, so an edit or delete never reaches one the
    // search or filters hide.
    use_effect(move || {
        let shown: HashSet<Uuid> = visible.read().iter().map(|o| o.recipe.id).collect();
        if selection.peek().iter().any(|id| !shown.contains(id)) {
            selection.write().retain(|id| shown.contains(id));
        }
    });
    let chosen = use_memo(move || ticked(&visible.read(), &selection.read()));

    let mut toggle = move |id: Uuid| {
        let mut ticks = selection.write();
        if !ticks.remove(&id) {
            ticks.insert(id);
        }
    };

    let open_row = move |i: usize| {
        if let Some(found) = visible.read().get(i) {
            navigator.push(Route::RecipePage {
                id: found.recipe.id,
            });
        }
    };

    let mut delete_confirmed = move || {
        if delete_busy() {
            return;
        }
        delete_busy.set(true);
        spawn(async move {
            let targets = deleting();
            let mut refused = Vec::new();
            for recipe in &targets {
                if let Err(e) = delete_recipe(recipe.id).await {
                    refused.push(format!("{}: {}", recipe.title, error_message(&e)));
                }
            }
            let deleted = targets.len() - refused.len();
            if deleted > 0 {
                recipes.restart();
            }
            if refused.is_empty() {
                let message = match targets.as_slice() {
                    [only] => format!("“{}” was deleted.", only.title),
                    _ => format!("{deleted} recipes were deleted."),
                };
                toast.show(Some("Deleted".to_string()), message, Tone::Green);
            } else {
                let mut message = refused.join(" ");
                if deleted > 0 {
                    message = format!("Deleted {deleted}. {message}");
                }
                toast.show(Some("Couldn't delete".to_string()), message, Tone::Red);
            }
            deleting.set(Vec::new());
            selection.set(HashSet::new());
            delete_busy.set(false);
        });
    };

    // The table's shape: each column says how to render its own cell from a
    // `&RecipeOverview`. Nothing recipe-specific lives inside `DataTable` itself.
    let columns: Vec<Column<RecipeOverview>> = vec![
        Column::new("Title", |r: &RecipeOverview| {
            rsx! {
                span { class: "mr-cell-strong", "{r.recipe.title}" }
            }
        }),
        Column::new("Cuisine", |r: &RecipeOverview| muted_or(&r.cuisine)),
        Column::new("Protein", |r: &RecipeOverview| muted_or(&r.protein)),
        Column::new("Tags", |r: &RecipeOverview| {
            let extra = r.tags.len().saturating_sub(TAGS_SHOWN);
            rsx! {
                div { class: "mr-tagcell",
                    for tag in r.tags.iter().take(TAGS_SHOWN) {
                        Badge { key: "{tag.id}", "{tag.name}" }
                    }
                    if extra > 0 {
                        span { class: "mr-text--muted", "+{extra}" }
                    }
                }
            }
        }),
        Column::new("Difficulty", |r: &RecipeOverview| {
            rsx! {
                DifficultyBadge { difficulty: r.recipe.difficulty }
            }
        }),
        Column::new("Healthiness", |r: &RecipeOverview| {
            healthiness_badge(r.recipe.healthiness)
        }),
        Column::new(
            "Time",
            |r: &RecipeOverview| rsx! { if r.recipe.time_mins > 0 { "{r.recipe.time_mins}\u{a0}min" } },
        )
        .align(CellAlign::End),
        Column::new(
            "Servings",
            |r: &RecipeOverview| rsx! { "{r.recipe.servings}" },
        )
        .align(CellAlign::End),
        Column::new("", move |r: &RecipeOverview| {
            let recipe = r.recipe.clone();
            rsx! {
                div { class: "mr-rowactions",
                    IconButton {
                        label: "Delete recipe".to_string(),
                        danger: true,
                        onclick: move |_| deleting.set(vec![recipe.clone()]),
                        Icon { name: IconName::X }
                    }
                }
            }
        })
        .align(CellAlign::End)
        .interactive(),
    ];

    let filtering = quick() || overdue() || !query().trim().is_empty() || !chips().is_empty();
    let empty = "No recipes yet. Add your first one.";
    let total = match &*recipes.read() {
        Some(Ok(list)) => list.len(),
        _ => 0,
    };
    let no_matches = filtering && total > 0 && visible.read().is_empty();
    let filter_summary = {
        let mut parts = Vec::new();
        if !query().trim().is_empty() {
            parts.push(format!("“{}”", query().trim()));
        }
        parts.extend(chips());
        if quick() {
            parts.push("Under 30 min".to_string());
        }
        if overdue() {
            parts.push("Not cooked in 4 weeks".to_string());
        }
        parts.join(", ")
    };

    let mut ideas = Vec::new();
    let mut draft_error = None;
    match drafts() {
        Some(Ok(rows)) => {
            for row in rows {
                match SavedIdea::try_from(row) {
                    Ok(idea) => ideas.push(idea),
                    Err(_) => draft_error = Some("A saved idea could not be read.".to_string()),
                }
            }
        }
        Some(Err(e)) => draft_error = Some(error_message(&e)),
        None => {}
    }
    let mut picks = Vec::new();
    if let Some(start) = suggestions() {
        picks = visible();
        picks.sort_by_key(|row| row.last_cooked);
        if !picks.is_empty() {
            let offset = start % picks.len();
            picks.rotate_left(offset);
            picks.truncate(3);
        }
    }
    rsx! {
        div { class: "mr-page",
            // ── Header: titles on the left, the add button on the right.
            div { class: "mr-pagehead",
                div { class: "mr-pagehead__titles",
                    Heading { level: 1, "Recipes" }
                    Text { muted: true, "{total} ready to roll" }
                }
                Button {
                    variant: ButtonVariant::Solid,
                    onclick: move |_| adding.set(true),
                    Icon { name: IconName::Plus }
                    "Add recipe"
                }
            }

            if matches!(&*recipes.read(), Some(Ok(_))) && total < FIRST_WEEK_RECIPES {
                div { class: "mr-guide",
                    div { class: "mr-guide__body",
                        Heading { level: 3, "Add {FIRST_WEEK_RECIPES} recipes to roll your first week" }
                        Text { muted: true,
                            "The roulette picks each dinner from your library, so it needs enough recipes to fill the week."
                        }
                        div { class: "mr-guide__progress",
                            span {
                                class: "mr-guide__track",
                                role: "progressbar",
                                aria_label: "Recipes added",
                                aria_valuemin: "0",
                                aria_valuemax: "{FIRST_WEEK_RECIPES}",
                                aria_valuenow: "{total}",
                                span {
                                    class: "mr-guide__fill",
                                    style: "width:{total * 100 / FIRST_WEEK_RECIPES}%",
                                }
                            }
                            span { class: "mr-guide__count", "{total} of {FIRST_WEEK_RECIPES}" }
                        }
                    }
                    Button {
                        variant: ButtonVariant::Solid,
                        onclick: move |_| adding.set(true),
                        Icon { name: IconName::Plus }
                        "Add recipe"
                    }
                }
            }

            if let Some(msg) = draft_error {
                Alert { tone: Tone::Red, title: "Couldn’t load saved ideas", "{msg}" }
            }
            if !ideas.is_empty() {
                details { class: "mr-card mr-recipe-extra",
                    summary { "Saved ideas ({ideas.len()})" }
                    for idea in ideas {
                        div { class: "mr-saved-idea", key: "{idea.key.0}",
                            strong { "{idea.label}" }
                            Button {
                                size: Size::Sm,
                                variant: ButtonVariant::Outline,
                                onclick: {
                                    let item = idea.clone();
                                    move |_| {
                                        resuming.set(Some(item.clone()));
                                        adding.set(true);
                                    }
                                },
                                "Resume"
                            }
                            IconButton {
                                danger: true,
                                label: format!("Delete idea {}", idea.label),
                                onclick: move |_| discarding.set(Some(idea.clone())),
                                Icon { name: IconName::X }
                            }
                        }
                    }
                }
            }
            if let Some(idea) = discarding() {
                ConfirmDialog {
                    title: "Delete saved idea?".to_string(),
                    confirm_label: "Delete idea".to_string(),
                    danger: true,
                    loading: removing(),
                    on_cancel: move |_| discarding.set(None),
                    on_confirm: move |_| {
                        if removing() {
                            return;
                        }
                        removing.set(true);
                        spawn(async move {
                            if let Err(e) = delete_recipe_draft(idea.key.0, idea.key.1).await {
                                toast
                                    .show(
                                        Some("Couldn’t delete idea".to_string()),
                                        error_message(&e),
                                        Tone::Red,
                                    );
                            }
                            removing.set(false);
                            discarding.set(None);
                            drafts.restart();
                        });
                    },
                    Text { "{idea.label}" }
                }
            }
            if adding() {
                AddRecipeDialog {
                    idea: resuming(),
                    on_close: move |_| {
                        adding.set(false);
                        resuming.set(None);
                    },
                    on_saved: move |_| {
                        recipes.restart();
                        drafts.restart();
                        resuming.set(None);
                        adding.set(false);
                    },
                }
            }

            // ── Combined search + filter bar. Free text plus filter chips added
            //    from the "+" menu. The generic SearchBar owns the interaction;
            //    the page supplies the recipe-specific filter types and applies them.
            div { class: "mr-page__filters",
                div { class: "mr-page__searchrow",
                    SearchBar {
                        placeholder: "Search by name or ingredient",
                        initial_query: query(),
                        initial_filters: chips(),
                        filters: vec![
                            FilterField::new(TAG, "e.g. Vegetarian"),
                            FilterField::new(CUISINE, "e.g. Thai"),
                            FilterField::new(PROTEIN, "e.g. Chicken"),
                            FilterField::new(DIFFICULTY, "1–5, or a range like 2-4"),
                            FilterField::new(MAX_TIME, "minutes"),
                            FilterField::new(SERVINGS, "e.g. 4"),
                            FilterField::new(HEALTHINESS, "1–5, or a range like 3-5"),
                        ],
                        onquery: move |q: String| query.set(q),
                        onfilters: move |list: Vec<String>| chips.set(list),
                        reset: search_reset(),
                    }
                    ViewToggle {
                        view: view.get(),
                        on_change: move |next: RecipeView| {
                            if next == RecipeView::Cards && !selection.read().is_empty() {
                                selecting.set(true);
                            }
                            view.set(next);
                        },
                    }
                    if view.get() == RecipeView::Cards {
                        Button {
                            variant: ButtonVariant::Outline,
                            size: Size::Sm,
                            onclick: move |_| {
                                if selecting() {
                                    selection.set(HashSet::new());
                                }
                                selecting.set(!selecting());
                            },
                            if selecting() {
                                "Done"
                            } else {
                                "Select"
                            }
                        }
                    }
                }
            }

            div { class: "mr-recipe-quick",
                Button {
                    size: Size::Sm,
                    variant: if quick() { ButtonVariant::Solid } else { ButtonVariant::Outline },
                    onclick: move |_| quick.toggle(),
                    if quick() {
                        "✓ "
                    }
                    "Under 30 min"
                }
                Button {
                    size: Size::Sm,
                    disabled: today().is_none(),
                    variant: if overdue() { ButtonVariant::Solid } else { ButtonVariant::Outline },
                    onclick: move |_| overdue.toggle(),
                    if overdue() {
                        "✓ "
                    }
                    "Not cooked in 4 weeks"
                }
                if !visible.read().is_empty() {
                    Button {
                        size: Size::Sm,
                        variant: ButtonVariant::Outline,
                        onclick: move |_| suggestions.set(if suggestions().is_none() { Some(0) } else { None }),
                        if suggestions().is_some() {
                            "Hide ideas"
                        } else {
                            "Suggest dinner"
                        }
                    }
                }
                if !query().trim().is_empty() {
                    form {
                        method: "get",
                        action: "https://www.google.com/search",
                        target: "_blank",
                        "rel": "noopener noreferrer",
                        input {
                            r#type: "hidden",
                            name: "q",
                            value: format!("{} recipes", query().trim()),
                        }
                        button {
                            class: "mr-btn mr-btn--ghost mr-btn--sm",
                            r#type: "submit",
                            "Find recipes online ↗"
                        }
                    }
                }
            }
            if !picks.is_empty() {
                section { class: "mr-card mr-recipe-extra",
                    Heading { level: 3, "Try something different" }
                    for row in picks {
                        Link {
                            class: "mr-recipe-pick",
                            to: Route::RecipePage {
                                id: row.recipe.id,
                            },
                            strong { "{row.recipe.title}" }
                            if let Some(date) = row.last_cooked {
                                span { "Last cooked {date_label(date)}" }
                            } else {
                                span { "Never cooked" }
                            }
                        }
                    }
                    if visible.read().len() > 3 {
                        Button {
                            variant: ButtonVariant::Outline,
                            size: Size::Sm,
                            onclick: move |_| suggestions.set(Some(suggestions().unwrap_or_default() + 3)),
                            "Show 3 more"
                        }
                    }
                }
            }
            if !editing.read().is_empty() {
                BulkRecipeDialog {
                    recipes: editing(),
                    on_close: move |_| editing.set(Vec::new()),
                    on_saved: move |changed: u64| {
                        editing.set(Vec::new());
                        selection.set(HashSet::new());
                        recipes.restart();
                        let message = match changed {
                            1 => "1 recipe was updated.".to_string(),
                            n => format!("{n} recipes were updated."),
                        };
                        toast.show(Some("Saved".to_string()), message, Tone::Green);
                    },
                }
            }

            if !chosen.read().is_empty() && editing.read().is_empty() {
                div { class: "mr-bulkbar",
                    Text { small: true, "{chosen.read().len()} selected" }
                    Button {
                        variant: ButtonVariant::Solid,
                        size: Size::Sm,
                        onclick: move |_| editing.set(chosen()),
                        "Edit selected"
                    }
                    Button {
                        variant: ButtonVariant::Danger,
                        size: Size::Sm,
                        onclick: move |_| {
                            deleting.set(chosen().into_iter().map(|o| o.recipe).collect());
                        },
                        "Delete selected"
                    }
                }
            }

            if !deleting().is_empty() {
                ConfirmDialog {
                    title: match deleting().as_slice() {
                        [only] => format!("Delete “{}”?", only.title),
                        many => format!("Delete {} recipes?", many.len()),
                    },
                    confirm_label: "Delete".to_string(),
                    danger: true,
                    loading: delete_busy(),
                    on_confirm: move |_| delete_confirmed(),
                    on_cancel: move |_| {
                        if !delete_busy() {
                            deleting.set(Vec::new());
                        }
                    },
                    Text {
                        "This removes it for good, along with its ingredient lines and tags. A recipe that is on a meal plan or in the cooking log can't be deleted."
                    }
                }
            }

            // ── The table, driven by the resource's three states.
            match &*recipes.read() {
                None => rsx! {
                    div { class: "mr-tablepanel mr-tablestate", Spinner {} }
                },
                Some(Err(e)) => rsx! {
                    Alert { tone: Tone::Red, title: "Couldn't load recipes", "{error_message(e)}" }
                },
                Some(Ok(_)) if no_matches => rsx! {
                    div { class: "mr-empty", role: "status", aria_live: "polite",
                        div { class: "mr-empty__icon", aria_hidden: "true",
                            Icon { name: IconName::ChefHat }
                        }
                        Heading { level: 3, "No recipes match {filter_summary}" }
                        Text { muted: true, "Try a different search, or clear the filters to see everything." }
                        Button {
                            variant: ButtonVariant::Outline,
                            onclick: move |_| {
                                query.set(String::new());
                                chips.set(Vec::new());
                                quick.set(false);
                                overdue.set(false);
                                search_reset += 1;
                            },
                            "Clear filters"
                        }
                    }
                },
                Some(Ok(_)) if view.get() == RecipeView::Cards && !visible.read().is_empty() => {
                    rsx! {
                        div { class: "mr-recipegrid", aria_live: "polite",
                            for overview in visible() {
                                RecipeCard {
                                    key: "{overview.recipe.id}",
                                    selecting: selecting(),
                                    selected: selection.read().contains(&overview.recipe.id),
                                    on_toggle: {
                                        let id = overview.recipe.id;
                                        move |_| toggle(id)
                                    },
                                    overview,
                                }
                            }
                        }
                    }
                }
                Some(Ok(_)) => rsx! {
                    div { class: "mr-tablepanel", aria_live: "polite",
                        DataTable::<RecipeOverview> {
                            columns: columns.clone(),
                            rows: visible(),
                            empty: empty.to_string(),
                            selectable: true,
                            selected: rows_of(&visible.read(), &selection.read()),
                            on_select: move |rows: Vec<usize>| selection.set(ids_at(&visible.read(), &rows)),
                            on_row_click: open_row,
                        }
                    }
                },
            }
        }
    }
}
