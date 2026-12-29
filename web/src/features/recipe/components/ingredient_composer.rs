use crate::components::ui::field::use_control_id;
use crate::components::ui::input::focus_at_end;
use crate::components::ui::{
    Button, ButtonVariant, Checkbox, ComboOption, Combobox, Input, Picker, Size, Text,
};
use crate::features::recipe::components::ingredient_line::RecipeLine;
use crate::features::shopping_list::hooks::use_shopping_items::{
    promote_shopping_item, use_shopping_items,
};
use crate::models::{error_message, qty_label};
use dioxus::prelude::*;
use domain::ingredient::IngredientEntry;
use domain::unit::UnitEntry;
use rust_decimal::Decimal;

/// A quantity as typed: `Ok(None)` when left blank, `Ok(Some)` once it is a number
/// above zero.
pub fn parse_qty(value: &str) -> Result<Option<Decimal>, String> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(None);
    }
    match value.parse::<Decimal>() {
        Ok(qty) if qty > Decimal::ZERO => Ok(Some(qty)),
        Ok(_) => Err("Qty must be more than 0".to_string()),
        Err(_) => Err("Qty must be a number".to_string()),
    }
}

/// The tinted "add ingredient" well: search-or-create an ingredient, give a
/// brand-new one its unit, set qty/note, then emit the finished
/// line via `on_add`. The emitted line carries a placeholder `id` — the list
/// owner assigns the real one. `taken` holds the lowercased names already in
/// the recipe, so the same ingredient can't be added twice.
#[component]
pub fn IngredientComposer(
    ingredient_options: Vec<ComboOption>,
    unit_options: Vec<ComboOption>,
    on_add: EventHandler<RecipeLine>,
    on_promoted: EventHandler<()>,
    on_manage_units: Option<EventHandler<()>>,
    #[props(default)] taken: Vec<String>,
    #[props(default)] busy: bool,
) -> Element {
    let root_id = use_control_id();
    let qty_id = format!("{root_id}-qty");
    let unit_id = format!("{root_id}-unit");
    let mut ingredient = use_signal(Picker::default);
    let mut unit = use_signal(Picker::default);
    let mut qty = use_signal(String::new);
    let mut note = use_signal(String::new);
    let mut optional = use_signal(|| false);
    // Errors show once a field has been typed in, not while it's still untouched.
    let mut qty_touched = use_signal(|| false);

    let mut shopping = use_shopping_items();
    let mut promoting = use_signal(|| false);
    let mut promotion_error = use_signal(|| None::<String>);
    let mut choices = ingredient_options.clone();
    if let Some(Ok(items)) = &*shopping.read() {
        choices.extend(
            items
                .iter()
                .filter(|item| {
                    item.ingredient_id.is_none()
                        && !ingredient_options
                            .iter()
                            .any(|i| i.label.eq_ignore_ascii_case(&item.name))
                })
                .map(|item| {
                    ComboOption::new(item.id, item.name.clone()).with_hint("Shopping item")
                }),
        );
    }
    let ing = ingredient();
    let shopping_id = ing
        .picked
        .as_ref()
        .filter(|opt| !ingredient_options.iter().any(|i| i.id == opt.id))
        .map(|opt| opt.id);
    let creating = ing.is_new();
    let composing = ing.is_resolved() && shopping_id.is_none();

    let duplicate = ing.is_resolved() && taken.contains(&ing.query.trim().to_lowercase());

    let current_unit = if creating {
        let u = unit();
        u.new_name.clone().or(u.picked.map(|o| o.label))
    } else {
        ing.picked.as_ref().map(|o| o.hint.clone())
    }
    .filter(|u| !u.is_empty());
    let qty_label = qty_label(current_unit.as_deref().unwrap_or_default());

    let qty_check = parse_qty(&qty());
    let unit_ok = unit().is_resolved() || unit().query.trim().is_empty();
    let can_add = !busy
        && !duplicate
        && qty_check.is_ok()
        && if creating {
            unit_ok
        } else {
            ing.picked.is_some()
        };
    let qty_error = qty_touched().then(|| qty_check.clone().err()).flatten();

    // Picking a saved ingredient moves on to its quantity, and creating a new one to its
    // unit, so the list goes in by keyboard.
    use_effect({
        let qty_id = qty_id.clone();
        let unit_id = unit_id.clone();
        move || {
            let ing = ingredient();
            if ing.picked.is_some() && shopping_id.is_none() {
                focus_at_end(&qty_id);
            } else if ing.is_new() {
                focus_at_end(&unit_id);
            }
        }
    });

    let mut reset = move || {
        ingredient.set(Picker::default());
        unit.set(Picker::default());
        qty.set(String::new());
        note.set(String::new());
        optional.set(false);
        qty_touched.set(false);
    };

    let root_for_submit = root_id.clone();
    let submit = use_callback(move |()| {
        let ing = ingredient();
        let (name, unit_label, entry) = match (&ing.picked, &ing.new_name) {
            (Some(opt), _) => (
                opt.label.clone(),
                opt.hint.clone(),
                IngredientEntry::Existing(opt.id),
            ),
            (None, Some(name)) => {
                let u = unit();
                let (unit_label, unit_entry) = match (&u.new_name, &u.picked) {
                    (Some(new_unit), _) => {
                        (new_unit.clone(), Some(UnitEntry::New(new_unit.clone())))
                    }
                    (None, Some(picked)) => {
                        (picked.label.clone(), Some(UnitEntry::Existing(picked.id)))
                    }
                    (None, None) if u.query.trim().is_empty() => (String::new(), None),
                    (None, None) => return,
                };
                (
                    name.clone(),
                    unit_label,
                    IngredientEntry::New {
                        name: name.clone(),
                        purchase_size: None,
                        unit: unit_entry,
                    },
                )
            }
            (None, None) => return,
        };
        on_add.call(RecipeLine {
            id: 0,
            name,
            unit: unit_label,
            qty: qty().trim().to_string(),
            note: note().trim().to_string(),
            optional: optional(),
            ingredient: entry,
            import: None,
        });
        reset();
        focus_at_end(&root_for_submit);
    });

    let root_for_next = root_id.clone();
    let qty_id_for_unit = qty_id.clone();
    rsx! {
        div { class: "mr-subpanel", id: "{root_id}",
            Combobox {
                label: "Add ingredient".to_string(),
                placeholder: "Search, or type a new one and press Enter…".to_string(),
                options: choices,
                picker: ingredient,
                on_create: move |_| {
                    unit.set(Picker::default());
                },
            }

            if let Some(item_id) = shopping_id {
                Button {
                    variant: ButtonVariant::Outline,
                    loading: promoting(),
                    disabled: promoting() || duplicate,
                    onclick: move |_| {
                        if promoting() {
                            return;
                        }
                        promoting.set(true);
                        promotion_error.set(None);
                        spawn(async move {
                            match promote_shopping_item(item_id, None).await {
                                Ok(item) => {
                                    if ingredient.peek().picked.as_ref().is_some_and(|p| p.id == item_id)
                                    {
                                        ingredient
                                            .write()
                                            .pick(
                                                ComboOption::new(item.id, item.name).with_hint(item.unit),
                                            );
                                    }
                                    shopping.restart();
                                    on_promoted.call(());
                                }
                                Err(e) => promotion_error.set(Some(error_message(&e))),
                            }
                            promoting.set(false);
                        });
                    },
                    "Use in recipe"
                }
                if let Some(msg) = promotion_error() {
                    Text { "{msg}" }
                }
            }
            if duplicate {
                Text { small: true, "That ingredient is already in this recipe. Edit its line instead." }
            }

            if creating && !duplicate {
                div { class: "mr-form-grid",
                    div {
                        id: "{unit_id}",
                        onkeydown: move |e: KeyboardEvent| {
                            if e.key() == Key::Enter && unit().is_resolved() {
                                focus_at_end(&qty_id_for_unit);
                            }
                        },
                        Combobox {
                            label: "Unit (optional)".to_string(),
                            placeholder: "Search, or type + Enter…".to_string(),
                            options: unit_options.clone(),
                            picker: unit,
                            manage_label: "Manage units…".to_string(),
                            on_manage: on_manage_units,
                            enterkeyhint: "next".to_string(),
                        }
                    }
                }
            }

            if composing && !duplicate {
                div { class: "mr-inline-add",
                    div { class: "mr-qty", id: "{qty_id}",
                        Input {
                            label: qty_label.clone(),
                            inputmode: "decimal".to_string(),
                            enterkeyhint: "next".to_string(),
                            autocomplete: "off".to_string(),
                            onkeydown: move |e: KeyboardEvent| {
                                if e.key() == Key::Enter {
                                    focus_next_field(&root_for_next);
                                }
                            },
                            value: qty(),
                            placeholder: "Optional".to_string(),
                            oninput: move |e: FormEvent| {
                                qty.set(e.value());
                                qty_touched.set(true);
                            },
                            onblur: move |_| qty_touched.set(true),
                            error: qty_error,
                        }
                    }
                    Input {
                        label: "Note (optional)".to_string(),
                        enterkeyhint: "done".to_string(),
                        autocomplete: "off".to_string(),
                        onkeydown: move |e: KeyboardEvent| {
                            if e.key() == Key::Enter && can_add {
                                submit.call(());
                            }
                        },
                        value: note(),
                        oninput: move |e: FormEvent| note.set(e.value()),
                        placeholder: "e.g. finely chopped".to_string(),
                    }
                }
                div { class: "mr-inline-add mr-inline-add--split",
                    Checkbox {
                        checked: optional(),
                        onchange: move |v: bool| optional.set(v),
                        label: "Optional".to_string(),
                    }
                    Button {
                        variant: ButtonVariant::Solid,
                        size: Size::Sm,
                        disabled: !can_add,
                        loading: busy,
                        onclick: move |_| submit.call(()),
                        "Add to recipe"
                    }
                }
            } else if !composing && shopping_id.is_none() {
                Text { muted: true, small: true,
                    "Pick one from the list, or type a new name and press Enter to create it."
                }
            }
        }
    }
}

/// Moves focus to the input after the focused one inside `root_id`.
fn focus_next_field(root_id: &str) {
    let _ = document::eval(&FOCUS_NEXT.replace("__ID__", root_id));
}

const FOCUS_NEXT: &str = r#"
const root = document.getElementById("__ID__");
if (root) {
  const fields = [...root.querySelectorAll('input:not([disabled])')];
  const next = fields[fields.indexOf(document.activeElement) + 1];
  if (next) next.focus();
}
"#;
