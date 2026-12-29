use crate::{
    cuisine::CuisineEntry,
    field_change::FieldChange,
    protein::ProteinEntry,
    recipe_ingredient::RecipeIngredientEntry,
    tag::{TagEntry, TagRef},
};

use super::recipe_ingredient::RecipeIngredient;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A row from `recipe` — also the JSON response shape.
#[derive(Debug, Serialize, Clone, PartialEq, Deserialize)]
pub struct Recipe {
    pub id: Uuid,
    /// Owning household. `None` = a global/preset recipe shared by everyone.
    pub household_id: Option<Uuid>,
    pub title: String,
    /// Zero denotes an unrated recipe.
    pub difficulty: i16,
    /// Zero denotes an unspecified duration.
    pub time_mins: i16,
    pub servings: i16,
    pub healthiness: Option<i16>,
    /// Weeks to wait after a cook before the roller picks it again. `None` = no wait.
    pub min_gap_weeks: Option<i16>,
    /// Weeks after its last cook (or, never cooked, after it was added) by which
    /// the roller pulls it in. `None` = never pulled.
    pub max_gap_weeks: Option<i16>,
    pub main_protein_id: Option<Uuid>,
    pub cuisine_id: Option<Uuid>,
    pub created_at: time::OffsetDateTime,
    pub updated_at: time::OffsetDateTime,
}

#[derive(Debug, Serialize, Clone, PartialEq, Deserialize)]
pub struct RecipeWithIngredients {
    #[serde(flatten)]
    pub recipe: Recipe,
    pub ingredients: Option<Vec<RecipeIngredient>>,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct RecipeDraft {
    pub id: Uuid,
    pub revision: i32,
    pub content: serde_json::Value,
}

/// Incoming body for `POST /recipes`.
#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct NewRecipe {
    pub source_url: Option<String>,
    pub from_draft: Option<(Uuid, i32)>,
    /// Optional for now — omit for a global recipe. Becomes session-derived under auth.
    pub household_id: Option<Uuid>,
    pub title: String,
    #[serde(default)]
    pub difficulty: i16,
    #[serde(default)]
    pub time_mins: i16,
    pub servings: i16,
    pub healthiness: Option<i16>,
    pub min_gap_weeks: Option<i16>,
    pub max_gap_weeks: Option<i16>,
    pub protein: ProteinEntry,
    pub cuisine: Option<CuisineEntry>,
    pub ingredients: Vec<RecipeIngredientEntry>,
    #[serde(default)]
    pub tags: Vec<TagEntry>,
}

/// The resolved columns actually written to `recipe` — built server-side after
/// any inline cuisine/protein have been created and their ids filled in. Not a
/// wire type; it only carries the row.
#[derive(Debug)]
pub struct InsertRecipe {
    pub source_url: Option<String>,
    pub household_id: Option<Uuid>,
    pub title: String,
    pub difficulty: i16,
    pub time_mins: i16,
    pub servings: i16,
    pub healthiness: Option<i16>,
    pub min_gap_weeks: Option<i16>,
    pub max_gap_weeks: Option<i16>,
    pub main_protein_id: Option<Uuid>,
    pub cuisine_id: Option<Uuid>,
}

/// Body for `PUT /recipes/{id}`: the recipe's details as a whole, so a field can also be
/// cleared (`healthiness: None`). Ingredient lines are edited one at a time instead.
#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct UpdateRecipe {
    pub title: String,
    #[serde(default)]
    pub difficulty: i16,
    #[serde(default)]
    pub time_mins: i16,
    pub servings: i16,
    pub healthiness: Option<i16>,
    pub min_gap_weeks: Option<i16>,
    pub max_gap_weeks: Option<i16>,
    pub protein: ProteinEntry,
    pub cuisine: Option<CuisineEntry>,
    pub tags: Vec<TagEntry>,
}

/// What a bulk edit changes on every chosen recipe. Tags are added and removed, never
/// replaced, so each recipe keeps the rest of its own.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct BulkRecipeUpdate {
    pub main_protein_id: FieldChange<Uuid>,
    pub cuisine_id: FieldChange<Option<Uuid>>,
    pub difficulty: FieldChange<i16>,
    pub time_mins: FieldChange<i16>,
    pub servings: FieldChange<i16>,
    pub healthiness: FieldChange<Option<i16>>,
    pub add_tags: Vec<TagEntry>,
    pub remove_tags: Vec<Uuid>,
}

/// A recipe with its lookup values resolved to names, for lists and filters.
#[derive(Debug, Serialize, Clone, PartialEq, Deserialize)]
pub struct RecipeOverview {
    pub source_url: Option<String>,
    pub ingredient_names: Vec<String>,
    pub last_cooked: Option<time::Date>,
    pub recipe: Recipe,
    pub cuisine: Option<String>,
    pub protein: Option<String>,
    pub tags: Vec<TagRef>,
}

/// Everything the single-recipe page shows.
#[derive(Debug, Serialize, Clone, PartialEq, Deserialize)]
pub struct RecipeDetail {
    pub overview: RecipeOverview,
    pub ingredients: Vec<RecipeIngredient>,
}

#[derive(Debug, Serialize, Clone, PartialEq, Deserialize)]
pub struct RecipeCount {
    pub cuisine_id: Uuid,
    pub count: i64,
}
