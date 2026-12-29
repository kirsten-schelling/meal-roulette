use crate::components::ui::*;
use crate::features::roll::components::rule_row::RuleSentence;
use crate::features::roll::settings::{
    bound_phrase, importance_for, LookupRule, RollSettings, RuleTarget, NEW_RULE_IMPORTANCE,
};
use dioxus::prelude::*;
use domain::roll::{Bound, Importance, RuleFamily};
use uuid::Uuid;

#[component]
pub fn QuickTags(
    mut settings: Signal<RollSettings>,
    tags: Vec<(Uuid, String)>,
    /// The roll differs from its preset, so it can be reset.
    edited: bool,
    on_reset: EventHandler<()>,
) -> Element {
    const VISIBLE: usize = 4;
    let mut expanded = use_signal(|| false);
    let mut query = use_signal(String::new);
    let mut editing = use_signal(|| None::<Uuid>);
    let mut removed = use_signal(|| None::<(usize, LookupRule, RollSettings)>);
    let mut remove = move |i: usize| {
        let mut form = settings.write();
        let rule = form.tags.remove(i);
        removed.set(Some((i, rule, form.clone())));
        editing.set(None);
    };
    let current = settings();
    if tags.is_empty() && current.tags.is_empty() && !edited {
        return rsx! {};
    }
    let filter = query().trim().to_lowercase();
    let results = tags
        .iter()
        .filter(|(_, label)| label.to_lowercase().contains(&filter));
    let count = results.clone().count();
    let limit = if expanded() { count } else { VISIBLE };
    let editor = current
        .tags
        .iter()
        .enumerate()
        .find(|(_, t)| Some(t.id) == editing());

    rsx! {
        section { class: "mr-quicktags", aria_label: "Tag rules",
            if !tags.is_empty() {
                div { class: "mr-linesection",
                    h2 { "Tags" }
                    if tags.len() > VISIBLE {
                        button {
                            r#type: "button",
                            class: "mr-textlink",
                            aria_expanded: expanded(),
                            onclick: move |_| {
                                expanded.toggle();
                                query.set(String::new());
                            },
                            if expanded() {
                                "Done"
                            } else {
                                "All tags ›"
                            }
                        }
                    }
                }
            }
            if expanded() {
                div { class: "mr-quicktags__search",
                    Input {
                        label: "Find a tag".to_string(),
                        value: query(),
                        oninput: move |e: FormEvent| query.set(e.value()),
                    }
                    Button {
                        variant: ButtonVariant::Outline,
                        disabled: query().is_empty(),
                        onclick: move |_| query.set(String::new()),
                        "Clear"
                    }
                }
                span { role: "status",
                    if count == 0 {
                        "No tags match. Try another name or clear the search."
                    } else {
                        "{count} of {tags.len()} tags"
                    }
                }
            }
            div { class: "mr-quicktags__options",
                for (id, label) in results.take(limit) {
                    {
                        let id = *id;
                        let name = label.clone();
                        let existing = current
                            .tags
                            .iter()
                            .enumerate()
                            .find(|(_, r)| r.id == id)
                            .map(|(i, rule)| (i, rule.times, rule.bound, rule.importance));
                        rsx! {
                            Chip {
                                key: "{id}",
                                label: name.clone(),
                                active: existing.is_some(),
                                onclick: move |_| {
                                    if let Some((i, times, bound, importance)) = existing {
                                        if (times, bound, importance) == (1, Bound::AtLeast, NEW_RULE_IMPORTANCE) {
                                            remove(i);
                                        } else {
                                            editing.set(Some(id));
                                        }
                                    } else {
                                        let target = RuleTarget::Lookup {
                                            family: RuleFamily::Tag,
                                            id,
                                            name: name.clone(),
                                        };
                                        settings.write().add_rule(&target, 1, Bound::AtLeast, NEW_RULE_IMPORTANCE);
                                    }
                                },
                            }
                        }
                    }
                }
            }
            if current.tags.is_empty() && !tags.is_empty() {
                Text { "Pick a tag to prefer at least one dinner with it." }
            }
            if let Some((i, rule, _)) = removed().filter(|(_, _, after)| *after == current) {
                div { class: "mr-quicktags__rule", role: "status",
                    span { "Removed {rule.name}" }
                    Button {
                        variant: ButtonVariant::Ghost,
                        onclick: move |_| {
                            settings.write().tags.insert(i, rule.clone());
                            removed.set(None);
                        },
                        "Undo"
                    }
                }
            }
            if !current.tags.is_empty() || edited {
                div { class: "mr-linesection",
                    h2 { "This roll" }
                    if edited {
                        button {
                            r#type: "button",
                            class: "mr-textlink",
                            onclick: move |_| on_reset.call(()),
                            "Reset"
                        }
                    }
                }
            }
            for rule in &current.tags {
                {
                    let id = rule.id;
                    let importance = if rule.importance == Importance::Required {
                        "Must have"
                    } else {
                        "Prefer"
                    };
                    let noun = if rule.times == 1 { "dinner" } else { "dinners" };
                    rsx! {
                        div { class: "mr-quicktags__rule", key: "{id}",
                            div {
                                strong { "{rule.name}" }
                                span { "{importance} {bound_phrase(rule.bound)} {rule.times} {noun}" }
                            }
                            button {
                                r#type: "button",
                                class: "mr-textlink",
                                onclick: move |_| editing.set(Some(id)),
                                "Edit"
                                span { class: "mr-sr-only", " {rule.name} rule" }
                            }
                        }
                    }
                }
            }
            if let Some((i, rule)) = editor {
                Modal {
                    title: format!("Edit {} rule", rule.name),
                    on_close: move |_| editing.set(None),
                    RuleSentence {
                        family: RuleFamily::Tag,
                        name: rule.name.clone(),
                        times: rule.times,
                        bound: rule.bound,
                        must: rule.importance == Importance::Required,
                        on_change: move |(times, bound, must)| {
                            settings
                                .write()
                                .set_rule(RuleFamily::Tag, i, times, bound, importance_for(must));
                        },
                    }
                    Text { "Leave Must off to make this a preference, which the roller can skip." }
                    div { class: "mr-dialog-foot",
                        Button {
                            variant: ButtonVariant::Ghost,
                            onclick: move |_| remove(i),
                            "Remove rule"
                        }
                        Button { onclick: move |_| editing.set(None), "Done" }
                    }
                }
            }
        }
    }
}
