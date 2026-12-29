use crate::components::ui::*;
use crate::features::roll::hooks::use_roll_preset::{
    add_roll_preset, delete_roll_preset, set_default_roll_preset, update_roll_preset,
    use_get_roll_presets,
};
use crate::features::roll::settings::{RollSettings, MAX_ROLL_DAYS};
use crate::hooks::use_toast::use_toast;
use crate::models::error_message;
use dioxus::prelude::*;
use domain::roll_preset::{NewRollPreset, RollPreset, UpdateRollPreset};
use uuid::Uuid;

/// Default presets that could not be read in full, so a visit to the Roll page
/// does not toast about the same preset again.
static UNREADABLE_DEFAULTS: GlobalSignal<Vec<Uuid>> = Signal::global(Vec::new);

/// A preset's settings as the page holds them: an older preset's difficulty mix
/// turned into rules, and a day count that is a number in range. Also the names
/// of the fields that could not be read and were left at their defaults.
fn read_settings(preset: &RollPreset) -> Result<(RollSettings, Vec<String>), String> {
    let (settings, dropped) = RollSettings::from_saved(&preset.settings)?;
    let mut settings = settings.normalized();
    settings.num_days = settings.days().clamp(1, MAX_ROLL_DAYS).to_string();
    Ok((settings, dropped))
}

/// What the confirm dialog is asking about.
#[derive(Clone, PartialEq)]
enum Ask {
    Discard(Box<RollPreset>),
    Reset,
    Delete(Uuid, String),
}

#[component]
pub fn PresetBar(settings: Signal<RollSettings>) -> Element {
    let presets = use_get_roll_presets();
    let toast = use_toast();
    let mut selected = use_signal(|| None as Option<Uuid>);
    // What the chosen preset holds, to tell whether the rules have been edited.
    let mut baseline = use_signal(|| None as Option<RollSettings>);
    let mut applied_default = use_signal(|| false);
    let mut ask = use_signal(|| None as Option<Ask>);
    let mut naming = use_signal(|| None as Option<String>);
    let mut undo = use_signal(|| None::<RollPreset>);
    let mut busy = use_signal(|| false);

    // Returns whether it showed a warning, so the default preset is not retried.
    let mut apply = move |preset: &RollPreset| match read_settings(preset) {
        Ok((read, dropped)) => {
            undo.set(None);
            baseline.set(Some(read.clone()));
            settings.set(read);
            selected.set(Some(preset.id));
            if dropped.is_empty() {
                return false;
            }
            toast.show(
                Some("Partly loaded".to_string()),
                format!(
                    "{} couldn't be read and was reset: {}.",
                    preset.name,
                    dropped.join(", ")
                ),
                Tone::Amber,
            );
            true
        }
        Err(error) => {
            toast.show(
                Some("Couldn't load".to_string()),
                format!("{}: {error}", preset.name),
                Tone::Red,
            );
            true
        }
    };

    use_effect(move || {
        if applied_default() {
            return;
        }
        if let Some(Ok(list)) = presets() {
            if let Some(preset) = list.iter().find(|p| p.is_default) {
                if *settings.peek() == RollSettings::initial()
                    && !UNREADABLE_DEFAULTS.peek().contains(&preset.id)
                    && apply(preset)
                {
                    UNREADABLE_DEFAULTS.write().push(preset.id);
                }
            }
            applied_default.set(true);
        }
    });

    let list = match presets() {
        Some(Ok(list)) => list,
        Some(Err(e)) => {
            return rsx! {
                Text { small: true, muted: true, "Presets unavailable: {error_message(&e)}" }
            };
        }
        None => return rsx! {},
    };
    let chosen = selected().and_then(|id| list.iter().find(|p| p.id == id).cloned());
    let reset_to = baseline().unwrap_or_else(RollSettings::initial);
    let edited = settings() != reset_to;
    let mut options = vec![SelectOption::new("", "No preset")];
    options.extend(list.iter().map(|p| {
        let label = if p.is_default {
            format!("{} · default", p.name)
        } else {
            p.name.clone()
        };
        SelectOption::new(p.id.to_string(), label)
    }));
    let value = chosen
        .as_ref()
        .map(|p| p.id.to_string())
        .unwrap_or_default();
    let chosen_name = chosen.as_ref().map(|p| p.name.clone()).unwrap_or_default();
    let can_make_default = chosen.as_ref().is_some_and(|p| !p.is_default);
    let on_pick = {
        let value = value.clone();
        move |picked: String| {
            if busy() || picked == value {
                return;
            }
            match list.iter().find(|p| p.id.to_string() == picked) {
                Some(preset) if edited => ask.set(Some(Ask::Discard(Box::new(preset.clone())))),
                Some(preset) => {
                    apply(preset);
                }
                None => {
                    undo.set(None);
                    selected.set(None);
                    baseline.set(None);
                }
            };
        }
    };

    let mut update = move |preset: RollPreset, restore: bool| {
        if busy() {
            return;
        }
        let (current, payload) = if restore {
            let Ok((previous, _)) = read_settings(&preset) else {
                return;
            };
            (previous, preset.settings.clone())
        } else {
            let current = settings();
            let Ok(payload) = serde_json::to_value(&current) else {
                return;
            };
            (current, payload)
        };
        let mut presets = presets;
        busy.set(true);
        spawn(async move {
            match update_roll_preset(
                preset.id,
                UpdateRollPreset {
                    name: None,
                    settings: Some(payload),
                },
            )
            .await
            {
                Ok(_) => {
                    undo.set((!restore).then_some(preset));
                    baseline.set(Some(current));
                    presets.restart();
                    toast.show(
                        Some("Updated".to_string()),
                        if restore {
                            "Preset restored."
                        } else {
                            "Preset updated."
                        }
                        .to_string(),
                        Tone::Green,
                    );
                }
                Err(e) => toast.show(
                    Some("Update failed".to_string()),
                    error_message(&e),
                    Tone::Red,
                ),
            }
            busy.set(false);
            ask.set(None);
        });
    };

    let mut delete = move |id: Uuid| {
        let mut presets = presets;
        busy.set(true);
        spawn(async move {
            match delete_roll_preset(id).await {
                Ok(_) => {
                    selected.set(None);
                    baseline.set(None);
                    presets.restart();
                    toast.show(
                        Some("Deleted".to_string()),
                        "Preset removed.".to_string(),
                        Tone::Green,
                    );
                }
                Err(e) => toast.show(
                    Some("Delete failed".to_string()),
                    error_message(&e),
                    Tone::Red,
                ),
            }
            busy.set(false);
            ask.set(None);
        });
    };

    let make_default = move |id: Uuid| {
        let mut presets = presets;
        spawn(async move {
            match set_default_roll_preset(id).await {
                Ok(_) => {
                    presets.restart();
                    toast.show(
                        Some("Default set".to_string()),
                        "This preset now loads when you open Roll.".to_string(),
                        Tone::Green,
                    );
                }
                Err(e) => toast.show(
                    Some("Couldn't set default".to_string()),
                    error_message(&e),
                    Tone::Red,
                ),
            }
        });
    };

    let mut save_new = move |name: String| {
        let current = settings();
        let Ok(payload) = serde_json::to_value(&current) else {
            return;
        };
        let mut presets = presets;
        busy.set(true);
        spawn(async move {
            match add_roll_preset(NewRollPreset {
                household_id: None,
                name,
                settings: payload,
            })
            .await
            {
                Ok(saved) => {
                    undo.set(None);
                    selected.set(Some(saved.id));
                    baseline.set(Some(current));
                    presets.restart();
                    naming.set(None);
                    toast.show(
                        Some("Saved".to_string()),
                        "Preset saved.".to_string(),
                        Tone::Green,
                    );
                }
                Err(e) => toast.show(
                    Some("Save failed".to_string()),
                    error_message(&e),
                    Tone::Red,
                ),
            }
            busy.set(false);
        });
    };

    let chosen_id = chosen.as_ref().map(|p| p.id);

    rsx! {
        div { class: "mr-presetbar",
            if let Some(Ask::Discard(preset)) = ask() {
                ConfirmDialog {
                    title: format!("Load “{}” and discard your edits?", preset.name),
                    confirm_label: "Discard edits".to_string(),
                    on_confirm: move |_| {
                        apply(&preset);
                        ask.set(None);
                    },
                    on_cancel: move |_| ask.set(None),
                    Text { "This replaces the current rules and dinner count." }
                }
            }
            if let Some(Ask::Reset) = ask() {
                ConfirmDialog {
                    title: "Reset this roll?".to_string(),
                    confirm_label: "Reset".to_string(),
                    on_confirm: move |_| {
                        settings.set(reset_to.clone());
                        ask.set(None);
                    },
                    on_cancel: move |_| ask.set(None),
                    Text { "Discard edits to the rules and dinner count. Saved presets stay the same." }
                }
            }
            if let Some(Ask::Delete(id, name)) = ask() {
                ConfirmDialog {
                    title: format!("Delete the preset “{name}”?"),
                    confirm_label: "Delete".to_string(),
                    danger: true,
                    loading: busy(),
                    on_confirm: move |_| delete(id),
                    on_cancel: move |_| ask.set(None),
                    Text { "Your saved rolls are not affected." }
                }
            }
            if let Some(name) = naming() {
                Modal { title: "Save as new preset".to_string(), on_close: move |_| naming.set(None),
                    Input {
                        label: "Name".to_string(),
                        value: name.clone(),
                        placeholder: "Weeknights".to_string(),
                        autofocus: true,
                        oninput: move |e: FormEvent| naming.set(Some(e.value())),
                    }
                    div { class: "mr-dialog-foot",
                        Button {
                            variant: ButtonVariant::Ghost,
                            onclick: move |_| naming.set(None),
                            "Cancel"
                        }
                        Button {
                            loading: busy(),
                            disabled: name.trim().is_empty(),
                            onclick: {
                                let name = name.trim().to_string();
                                move |_| save_new(name.clone())
                            },
                            "Save"
                        }
                    }
                }
            }
            span { class: "mr-presetbar__label", "Preset" }
            Select {
                compact: true,
                aria_label: "Preset".to_string(),
                value,
                options,
                onchange: on_pick,
            }
            if edited && chosen.is_some() {
                span { class: "mr-presetbar__edited", "Edited" }
            }
            ActionMenu { label: "More preset actions".to_string(),
                ActionMenuItem {
                    onclick: move |_| naming.set(Some(String::new())),
                    if chosen.is_some() { "Save as a copy…" } else { "Save as new preset…" }
                }
                ActionMenuItem {
                    disabled: !can_make_default,
                    onclick: move |_| {
                        if let Some(id) = chosen_id {
                            make_default(id);
                        }
                    },
                    "Make default"
                }
                ActionMenuItem {
                    danger: true,
                    disabled: chosen_id.is_none(),
                    onclick: {
                        let name = chosen_name.clone();
                        move |_| {
                            if let Some(id) = chosen_id {
                                ask.set(Some(Ask::Delete(id, name.clone())));
                            }
                        }
                    },
                    "Delete preset"
                }
            }
            if edited {
                Button {
                    variant: ButtonVariant::Ghost,
                    disabled: busy(),
                    onclick: move |_| ask.set(Some(Ask::Reset)),
                    "Reset"
                }
                if let Some(preset) = chosen {
                    Button {
                        variant: ButtonVariant::Outline,
                        loading: busy(),
                        onclick: move |_| update(preset.clone(), false),
                        "Update {chosen_name}"
                    }
                }
            }
            if let Some(previous) = undo().filter(|preset| Some(preset.id) == chosen_id) {
                Button {
                    variant: ButtonVariant::Ghost,
                    disabled: busy(),
                    onclick: move |_| update(previous.clone(), true),
                    "Undo preset update"
                }
            }
        }
    }
}
