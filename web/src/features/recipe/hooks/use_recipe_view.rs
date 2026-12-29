//! Whether the recipes page shows a list or the table. Phones always get the list; on
//! wider screens the choice lives in `localStorage`. Both are read once the app runs in the
//! browser so the server render and the first client render agree.

use dioxus::prelude::*;

const STORAGE_KEY: &str = "mr-recipe-view";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RecipeView {
    Table,
    List,
}

impl RecipeView {
    fn stored(self) -> &'static str {
        match self {
            RecipeView::Table => "table",
            // Stored before the cards became rows, so a saved choice still counts.
            RecipeView::List => "cards",
        }
    }

    fn from_stored(value: &str) -> RecipeView {
        match value {
            "cards" => RecipeView::List,
            _ => RecipeView::Table,
        }
    }
}

#[derive(Clone, Copy)]
pub struct RecipeViewChoice {
    saved: Signal<RecipeView>,
    phone: Signal<bool>,
}

impl RecipeViewChoice {
    pub fn get(&self) -> RecipeView {
        if (self.phone)() {
            RecipeView::List
        } else {
            (self.saved)()
        }
    }

    /// Whether this screen is wide enough to offer the table.
    pub fn has_table(&self) -> bool {
        !(self.phone)()
    }

    pub fn set(&mut self, view: RecipeView) {
        self.saved.set(view);
        let _ = document::eval(&format!(
            "try{{localStorage.setItem('{STORAGE_KEY}','{}')}}catch(e){{}}",
            view.stored()
        ));
    }
}

pub fn use_recipe_view() -> RecipeViewChoice {
    let mut saved = use_signal(|| RecipeView::Table);
    let mut phone = use_signal(|| false);

    use_effect(move || {
        spawn(async move {
            let script = format!(
                "try{{return localStorage.getItem('{STORAGE_KEY}')}}catch(e){{return null}}"
            );
            if let Ok(value) = document::eval(&script).await {
                saved.set(RecipeView::from_stored(value.as_str().unwrap_or("")));
            }
        });
        spawn(async move {
            let mut width = document::eval(
                "const q = matchMedia('(max-width: 720px)'); dioxus.send(q.matches); \
                 q.addEventListener('change', () => dioxus.send(q.matches)); \
                 await new Promise(() => {});",
            );
            while let Ok(matches) = width.recv::<bool>().await {
                phone.set(matches);
            }
        });
    });

    RecipeViewChoice { saved, phone }
}
