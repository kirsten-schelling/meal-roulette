use dioxus::prelude::*;
use domain::recipe::{
    BulkRecipeUpdate, NewRecipe, Recipe, RecipeDetail, RecipeDraft, RecipeOverview, UpdateRecipe,
};
use domain::recipe_import::{ImportedIngredient, RecipeImport};
use domain::recipe_ingredient::{RecipeIngredient, RecipeIngredientEntry, UpdateRecipeIngredient};
use uuid::Uuid;

#[server]
pub async fn get_recipes() -> Result<Vec<Recipe>, ServerFnError> {
    use crate::server::{app_state, server_fn_error};
    use api::features::recipe::repository;

    let state = app_state()?;
    repository::list(&state.db).await.map_err(server_fn_error)
}

#[server]
pub async fn get_recipe_overviews() -> Result<Vec<RecipeOverview>, ServerFnError> {
    use crate::server::{app_state, server_fn_error};
    use api::features::recipe::repository;

    let state = app_state()?;
    repository::list_overview(&state.db)
        .await
        .map_err(server_fn_error)
}

#[server]
pub async fn get_recipe_detail(id: Uuid) -> Result<RecipeDetail, ServerFnError> {
    use crate::server::{app_state, server_fn_error};
    use api::features::recipe::repository;

    let state = app_state()?;
    repository::get_detail(&state.db, id)
        .await
        .map_err(server_fn_error)
}

#[server]
pub async fn add_recipe(recipe: NewRecipe) -> Result<Recipe, ServerFnError> {
    use crate::server::{app_state, server_fn_error};
    use api::features::recipe::repository;

    let state = app_state()?;
    let created = repository::create_with_ingredients(&state.db, recipe)
        .await
        .map_err(server_fn_error)?;
    Ok(created.recipe)
}

#[server]
pub async fn update_recipe(id: Uuid, recipe: UpdateRecipe) -> Result<Recipe, ServerFnError> {
    use crate::server::{app_state, server_fn_error};
    use api::features::recipe::repository;

    let state = app_state()?;
    repository::update(&state.db, id, recipe)
        .await
        .map_err(server_fn_error)
}

/// Applies the same changes to every recipe in `ids`; returns how many were changed.
#[server]
pub async fn update_recipes(
    ids: Vec<Uuid>,
    changes: BulkRecipeUpdate,
) -> Result<u64, ServerFnError> {
    use crate::server::{app_state, server_fn_error};
    use api::features::recipe::repository;

    let state = app_state()?;
    repository::update_many(&state.db, &ids, changes)
        .await
        .map_err(server_fn_error)
}

#[server]
pub async fn copy_recipe(id: Uuid, title: String) -> Result<Recipe, ServerFnError> {
    use crate::server::{app_state, server_fn_error};
    use api::features::recipe::repository;

    let state = app_state()?;
    repository::copy(&state.db, id, &title)
        .await
        .map_err(server_fn_error)
}

#[server]
pub async fn delete_recipe(id: Uuid) -> Result<Recipe, ServerFnError> {
    use crate::server::{app_state, server_fn_error};
    use api::features::recipe::repository;

    let state = app_state()?;
    repository::delete(&state.db, id)
        .await
        .map_err(server_fn_error)
}

#[server]
pub async fn add_recipe_ingredient(
    recipe_id: Uuid,
    line: RecipeIngredientEntry,
) -> Result<RecipeIngredient, ServerFnError> {
    use crate::server::{app_state, server_fn_error};
    use api::features::recipe_ingredient::repository;

    let state = app_state()?;
    repository::add(&state.db, recipe_id, line)
        .await
        .map_err(server_fn_error)
}

#[server]
pub async fn update_recipe_ingredient(
    recipe_id: Uuid,
    ingredient_id: Uuid,
    line: UpdateRecipeIngredient,
) -> Result<RecipeIngredient, ServerFnError> {
    use crate::server::{app_state, server_fn_error};
    use api::features::recipe_ingredient::repository;

    let state = app_state()?;
    repository::update(&state.db, recipe_id, ingredient_id, line)
        .await
        .map_err(server_fn_error)
}

#[server]
pub async fn remove_recipe_ingredient(
    recipe_id: Uuid,
    ingredient_id: Uuid,
) -> Result<RecipeIngredient, ServerFnError> {
    use crate::server::{app_state, server_fn_error};
    use api::features::recipe_ingredient::repository;

    let state = app_state()?;
    repository::delete(&state.db, recipe_id, ingredient_id)
        .await
        .map_err(server_fn_error)
}

#[server]
pub async fn import_recipe_from_url(url: String) -> Result<RecipeImport, ServerFnError> {
    use crate::server::{app_state, server_fn_error};
    use api::features::recipe_import::service;

    let state = app_state()?;
    service::import_from_url(&state.db, &url)
        .await
        .map_err(server_fn_error)
}

#[server]
pub async fn get_recipe_drafts() -> Result<Vec<RecipeDraft>, ServerFnError> {
    use crate::server::{app_state, server_fn_error};
    use api::features::recipe::repository;

    repository::drafts(&app_state()?.db)
        .await
        .map_err(server_fn_error)
}

#[server]
pub async fn save_recipe_draft(
    previous: Option<(Uuid, i32)>,
    content: serde_json::Value,
) -> Result<(Uuid, i32), ServerFnError> {
    use crate::server::{app_state, server_fn_error};
    use api::features::recipe::repository;

    repository::save_draft(&app_state()?.db, previous, content)
        .await
        .map_err(server_fn_error)
}

#[server]
pub async fn delete_recipe_draft(id: Uuid, revision: i32) -> Result<(), ServerFnError> {
    use crate::server::{app_state, server_fn_error};
    use api::features::recipe::repository;

    repository::remove_draft(&app_state()?.db, id, revision)
        .await
        .map_err(server_fn_error)
}

#[server]
pub async fn import_ingredient_lines(
    text: String,
) -> Result<Vec<ImportedIngredient>, ServerFnError> {
    use crate::server::{app_state, server_fn_error};
    use api::features::recipe_import::service;

    service::import_lines(&app_state()?.db, text)
        .await
        .map_err(server_fn_error)
}

#[server]
pub async fn set_recipe_source(id: Uuid, source_url: Option<String>) -> Result<(), ServerFnError> {
    use crate::server::{app_state, server_fn_error};
    use api::features::recipe::repository;

    repository::set_source_url(&app_state()?.db, id, source_url)
        .await
        .map_err(server_fn_error)
}
