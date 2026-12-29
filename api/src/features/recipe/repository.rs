use crate::features::{
    cuisine, household, ingredient, ingredient_alias, protein, recipe_ingredient, recipe_tag, tag,
};
use domain::{
    cuisine::{CuisineEntry, NewCuisine},
    field_change::FieldChange,
    protein::{NewProtein, ProteinEntry},
    recipe::{
        BulkRecipeUpdate, InsertRecipe, NewRecipe, Recipe, RecipeDetail, RecipeDraft,
        RecipeOverview, RecipeWithIngredients, UpdateRecipe,
    },
    recipe_ingredient::{NewRecipeIngredient, RecipeIngredient},
    tag::{TagEntry, TagRef},
};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

struct OverviewRow {
    id: Uuid,
    household_id: Option<Uuid>,
    title: String,
    difficulty: i16,
    time_mins: i16,
    servings: i16,
    healthiness: Option<i16>,
    min_gap_weeks: Option<i16>,
    max_gap_weeks: Option<i16>,
    main_protein_id: Option<Uuid>,
    cuisine_id: Option<Uuid>,
    created_at: time::OffsetDateTime,
    updated_at: time::OffsetDateTime,
    cuisine: Option<String>,
    protein: Option<String>,
    source_url: Option<String>,
    ingredient_names: Vec<String>,
    last_cooked: Option<time::Date>,
    tag_ids: Vec<Uuid>,
    tag_names: Vec<String>,
}

impl From<OverviewRow> for RecipeOverview {
    fn from(row: OverviewRow) -> Self {
        RecipeOverview {
            recipe: Recipe {
                id: row.id,
                household_id: row.household_id,
                title: row.title,
                difficulty: row.difficulty,
                time_mins: row.time_mins,
                servings: row.servings,
                healthiness: row.healthiness,
                min_gap_weeks: row.min_gap_weeks,
                max_gap_weeks: row.max_gap_weeks,
                main_protein_id: row.main_protein_id,
                cuisine_id: row.cuisine_id,
                created_at: row.created_at,
                updated_at: row.updated_at,
            },
            source_url: row.source_url,
            ingredient_names: row.ingredient_names,
            last_cooked: row.last_cooked,
            cuisine: row.cuisine,
            protein: row.protein,
            tags: row
                .tag_ids
                .into_iter()
                .zip(row.tag_names)
                .map(|(id, name)| TagRef { id, name })
                .collect(),
        }
    }
}

/// Every recipe, or just `only`, with its cuisine, protein and tags named.
async fn overviews(pool: &PgPool, only: Option<Uuid>) -> Result<Vec<RecipeOverview>, sqlx::Error> {
    let rows = sqlx::query_as!(
        OverviewRow,
        r#"
        SELECT recipe.source_url, recipe.id, recipe.household_id, recipe.title, recipe.difficulty,
               recipe.time_mins, recipe.servings, recipe.healthiness,
               recipe.min_gap_weeks, recipe.max_gap_weeks,
               recipe.main_protein_id, recipe.cuisine_id, recipe.created_at, recipe.updated_at,
               cuisine.name AS "cuisine?", protein.name AS "protein?",
               ARRAY(
                   SELECT DISTINCT names.name
                   FROM recipe_ingredient ri
                   JOIN ingredient i ON i.id = ri.ingredient_id
                   LEFT JOIN ingredient_alias a ON a.ingredient_id = i.id
                   CROSS JOIN LATERAL (VALUES (i.name), (a.phrase)) names(name)
                   WHERE ri.recipe_id = recipe.id AND names.name IS NOT NULL
               ) AS "ingredient_names!",
               (SELECT MAX(cooked_on) FROM cook_log WHERE recipe_id = recipe.id) AS "last_cooked?",
               COALESCE(array_agg(tag.id ORDER BY tag.name, tag.id)
                        FILTER (WHERE tag.id IS NOT NULL), '{}') AS "tag_ids!",
               COALESCE(array_agg(tag.name ORDER BY tag.name, tag.id)
                        FILTER (WHERE tag.id IS NOT NULL), '{}') AS "tag_names!"
        FROM recipe
        LEFT JOIN cuisine ON cuisine.id = recipe.cuisine_id
        LEFT JOIN protein ON protein.id = recipe.main_protein_id
        LEFT JOIN recipe_tag ON recipe_tag.recipe_id = recipe.id
        LEFT JOIN tag ON tag.id = recipe_tag.tag_id
        WHERE $1::uuid IS NULL OR recipe.id = $1
        GROUP BY recipe.id, cuisine.name, protein.name
        ORDER BY recipe.created_at DESC
        "#,
        only,
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(Into::into).collect())
}

pub async fn list_overview(pool: &PgPool) -> Result<Vec<RecipeOverview>, sqlx::Error> {
    overviews(pool, None).await
}

pub async fn get_detail(pool: &PgPool, id: Uuid) -> Result<RecipeDetail, sqlx::Error> {
    let overview = overviews(pool, Some(id))
        .await?
        .pop()
        .ok_or(sqlx::Error::RowNotFound)?;
    let ingredients = recipe_ingredient::repository::list_for_recipe(pool, id).await?;
    Ok(RecipeDetail {
        overview,
        ingredients,
    })
}

/// Inline-created cuisine/protein win; otherwise the id the client picked from the catalog.
/// A recipe may have no cuisine.
async fn resolve_lookups(
    conn: &mut PgConnection,
    cuisine: Option<CuisineEntry>,
    protein: ProteinEntry,
) -> Result<(Option<Uuid>, Uuid), sqlx::Error> {
    let cuisine_id = match cuisine {
        None => None,
        Some(CuisineEntry::Existing(id)) => Some(id),
        Some(CuisineEntry::New(name)) => Some(
            cuisine::repository::create(
                &mut *conn,
                NewCuisine {
                    household_id: None,
                    name: name.trim().to_string(),
                },
            )
            .await?
            .id,
        ),
    };
    let protein_id = match protein {
        ProteinEntry::Existing(id) => id,
        ProteinEntry::New(name) => {
            protein::repository::create(
                &mut *conn,
                NewProtein {
                    household_id: None,
                    name: name.trim().to_string(),
                },
            )
            .await?
            .id
        }
    };
    Ok((cuisine_id, protein_id))
}

/// The ids of `entries`, creating tags typed as new, each id once.
async fn resolve_tags(
    conn: &mut PgConnection,
    entries: Vec<TagEntry>,
) -> Result<Vec<Uuid>, sqlx::Error> {
    let mut tag_ids = Vec::with_capacity(entries.len());
    for entry in entries {
        let id = tag::repository::resolve(&mut *conn, entry).await?;
        if !tag_ids.contains(&id) {
            tag_ids.push(id);
        }
    }
    Ok(tag_ids)
}

async fn set_tags(
    conn: &mut PgConnection,
    recipe_id: Uuid,
    entries: Vec<TagEntry>,
) -> Result<(), sqlx::Error> {
    let tag_ids = resolve_tags(&mut *conn, entries).await?;
    recipe_tag::repository::replace_for_recipe(conn, recipe_id, &tag_ids).await?;
    Ok(())
}

pub async fn list(pool: &PgPool) -> Result<Vec<Recipe>, sqlx::Error> {
    let recipes = sqlx::query_as!(
        Recipe,
        r#"
        SELECT id, household_id, title, difficulty, time_mins, servings,
               healthiness, min_gap_weeks, max_gap_weeks, main_protein_id, cuisine_id,
               created_at, updated_at
        FROM recipe
        ORDER BY created_at DESC
        "#,
    )
    .fetch_all(pool)
    .await?;
    Ok(recipes)
}

pub async fn create<'e, E>(executor: E, insert: InsertRecipe) -> Result<Recipe, sqlx::Error>
where
    E: sqlx::PgExecutor<'e>,
{
    let recipe = sqlx::query_as!(
        Recipe,
        r#"
        INSERT INTO recipe
            (household_id, title, difficulty, time_mins, servings,
             healthiness, min_gap_weeks, max_gap_weeks, main_protein_id, cuisine_id, source_url)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
        RETURNING id, household_id, title, difficulty, time_mins, servings,
                  healthiness, min_gap_weeks, max_gap_weeks, main_protein_id, cuisine_id,
                  created_at, updated_at
        "#,
        insert.household_id,
        insert.title,
        insert.difficulty,
        insert.time_mins,
        insert.servings,
        insert.healthiness,
        insert.min_gap_weeks,
        insert.max_gap_weeks,
        insert.main_protein_id,
        insert.cuisine_id,
        insert.source_url,
    )
    .fetch_one(executor)
    .await?;
    Ok(recipe)
}

/// Saves, changes or (with `None`) removes the link to the original recipe page.
pub async fn set_source_url(
    pool: &PgPool,
    id: Uuid,
    source_url: Option<String>,
) -> Result<(), sqlx::Error> {
    sqlx::query_scalar!(
        "UPDATE recipe SET source_url = $2 WHERE id = $1 RETURNING id",
        id,
        source_url
    )
    .fetch_one(pool)
    .await?;
    Ok(())
}

pub async fn drafts(pool: &PgPool) -> Result<Vec<RecipeDraft>, sqlx::Error> {
    let home = household::repository::default_household(pool).await?;
    sqlx::query_as!(
        RecipeDraft,
        "SELECT id, revision, content FROM recipe_draft WHERE household_id = $1 ORDER BY updated_at DESC",
        home.id
    ).fetch_all(pool).await
}

/// Returns the id and revision to pass as `previous` on the next save.
pub async fn save_draft(
    pool: &PgPool,
    previous: Option<(Uuid, i32)>,
    content: serde_json::Value,
) -> Result<(Uuid, i32), sqlx::Error> {
    let home = household::repository::default_household(pool).await?;
    if let Some((id, revision)) = previous {
        sqlx::query_scalar!(
            "UPDATE recipe_draft SET content = $1, revision = revision + 1
             WHERE id = $2 AND household_id = $3 AND revision = $4 RETURNING id",
            content,
            id,
            home.id,
            revision
        )
        .fetch_one(pool)
        .await?;
        Ok((id, revision + 1))
    } else {
        let id = sqlx::query_scalar!(
            "INSERT INTO recipe_draft (household_id, content) VALUES ($1, $2) RETURNING id",
            home.id,
            content
        )
        .fetch_one(pool)
        .await?;
        Ok((id, 1))
    }
}

pub async fn remove_draft<'e, E: sqlx::PgExecutor<'e>>(
    conn: E,
    id: Uuid,
    revision: i32,
) -> Result<(), sqlx::Error> {
    sqlx::query_scalar!(
        "DELETE FROM recipe_draft WHERE id = $1 AND revision = $2
         AND household_id = (SELECT id FROM household ORDER BY created_at LIMIT 1)
         RETURNING id",
        id,
        revision
    )
    .fetch_one(conn)
    .await?;
    Ok(())
}

pub async fn create_with_ingredients(
    pool: &PgPool,
    mut new_recipe: NewRecipe,
) -> Result<RecipeWithIngredients, sqlx::Error> {
    let mut tx = pool.begin().await?;
    if let Some((id, revision)) = new_recipe.from_draft {
        remove_draft(&mut *tx, id, revision).await?;
    }
    let recipe_ingredients = std::mem::take(&mut new_recipe.ingredients);
    let tags = std::mem::take(&mut new_recipe.tags);
    let (cuisine_id, main_protein_id) =
        resolve_lookups(&mut tx, new_recipe.cuisine, new_recipe.protein).await?;

    let recipe = create(
        &mut *tx,
        InsertRecipe {
            source_url: new_recipe.source_url,
            household_id: None,
            title: new_recipe.title.trim().to_string(),
            difficulty: new_recipe.difficulty,
            time_mins: new_recipe.time_mins,
            servings: new_recipe.servings,
            healthiness: new_recipe.healthiness,
            min_gap_weeks: new_recipe.min_gap_weeks,
            max_gap_weeks: new_recipe.max_gap_weeks,
            main_protein_id: Some(main_protein_id),
            cuisine_id,
        },
    )
    .await?;

    set_tags(&mut tx, recipe.id, tags).await?;

    let mut ingredients: Vec<RecipeIngredient> = Vec::new();
    for entry in recipe_ingredients {
        let ingredient_id = ingredient::repository::resolve(&mut tx, entry.ingredient).await?;
        if let Some(phrase) = entry.import_phrase.as_deref() {
            ingredient_alias::repository::remember(&mut tx, phrase, ingredient_id).await?;
        }
        let ingredient = recipe_ingredient::repository::create(
            &mut *tx,
            recipe.id,
            NewRecipeIngredient {
                ingredient_id,
                qty: entry.qty,
                note: entry.note,
                is_optional: entry.is_optional,
            },
        )
        .await?;
        ingredients.push(ingredient);
    }

    tx.commit().await?;
    Ok(RecipeWithIngredients {
        ingredients: Some(ingredients),
        recipe,
    })
}

pub async fn get(pool: &PgPool, id: Uuid) -> Result<Recipe, sqlx::Error> {
    let recipe = sqlx::query_as!(
        Recipe,
        r#"
        SELECT id, household_id, title, difficulty, time_mins, servings,
               healthiness, min_gap_weeks, max_gap_weeks, main_protein_id, cuisine_id,
               created_at, updated_at
        FROM recipe
        WHERE id = $1
        "#,
        id,
    )
    .fetch_one(pool)
    .await?;
    Ok(recipe)
}

pub async fn update(
    pool: &PgPool,
    id: Uuid,
    update_recipe: UpdateRecipe,
) -> Result<Recipe, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let (cuisine_id, protein_id) =
        resolve_lookups(&mut tx, update_recipe.cuisine, update_recipe.protein).await?;
    let recipe = sqlx::query_as!(
        Recipe,
        r#"
        UPDATE recipe
        SET title = $1,
            difficulty = $2,
            time_mins = $3,
            servings = $4,
            healthiness = $5,
            min_gap_weeks = $6,
            max_gap_weeks = $7,
            main_protein_id = $8,
            cuisine_id = $9
        WHERE id = $10
        RETURNING id, household_id, title, difficulty, time_mins, servings,
                  healthiness, min_gap_weeks, max_gap_weeks, main_protein_id, cuisine_id,
                  created_at, updated_at
        "#,
        update_recipe.title.trim(),
        update_recipe.difficulty,
        update_recipe.time_mins,
        update_recipe.servings,
        update_recipe.healthiness,
        update_recipe.min_gap_weeks,
        update_recipe.max_gap_weeks,
        protein_id,
        cuisine_id,
        id,
    )
    .fetch_one(&mut *tx)
    .await?;
    set_tags(&mut tx, id, update_recipe.tags).await?;
    tx.commit().await?;
    Ok(recipe)
}

/// Applies the same changes to every recipe in `ids` in one transaction, so either all
/// of them change or none do. Returns how many recipes were found. Tags are removed
/// before they are added, so a tag in both `remove_tags` and `add_tags` ends up added.
pub async fn update_many(
    pool: &PgPool,
    ids: &[Uuid],
    changes: BulkRecipeUpdate,
) -> Result<u64, sqlx::Error> {
    let mut tx = pool.begin().await?;
    recipe_tag::repository::remove_from_recipes(&mut *tx, ids, &changes.remove_tags).await?;
    let added = resolve_tags(&mut tx, changes.add_tags).await?;
    recipe_tag::repository::add_to_recipes(&mut *tx, ids, &added).await?;

    let cuisine = set_value(changes.cuisine_id);
    let healthiness = set_value(changes.healthiness);
    let changed = sqlx::query_scalar!(
        r#"
        UPDATE recipe
        SET main_protein_id = COALESCE($2::uuid, main_protein_id),
            difficulty = COALESCE($3::smallint, difficulty),
            time_mins = COALESCE($4::smallint, time_mins),
            servings = COALESCE($5::smallint, servings),
            cuisine_id = CASE WHEN $6::bool THEN $7::uuid ELSE cuisine_id END,
            healthiness = CASE WHEN $8::bool THEN $9::smallint ELSE healthiness END
        WHERE id = ANY($1)
        RETURNING id
        "#,
        ids,
        set_value(changes.main_protein_id),
        set_value(changes.difficulty),
        set_value(changes.time_mins),
        set_value(changes.servings),
        cuisine.is_some(),
        cuisine.flatten(),
        healthiness.is_some(),
        healthiness.flatten(),
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(changed.len() as u64)
}

/// `Some` when the change sets a value, so a column that can't be cleared keeps its own
/// value through `COALESCE`.
fn set_value<T>(change: FieldChange<T>) -> Option<T> {
    match change {
        FieldChange::Keep => None,
        FieldChange::Set(value) => Some(value),
    }
}

/// A new recipe under `title` with the same details, tags and ingredient lines as `id`.
pub async fn copy(pool: &PgPool, id: Uuid, title: &str) -> Result<Recipe, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let recipe = sqlx::query_as!(
        Recipe,
        r#"
        INSERT INTO recipe
            (household_id, title, difficulty, time_mins, servings,
             healthiness, min_gap_weeks, max_gap_weeks, main_protein_id, cuisine_id, source_url)
        SELECT household_id, $2, difficulty, time_mins, servings,
               healthiness, min_gap_weeks, max_gap_weeks, main_protein_id, cuisine_id, source_url
        FROM recipe
        WHERE id = $1
        RETURNING id, household_id, title, difficulty, time_mins, servings,
                  healthiness, min_gap_weeks, max_gap_weeks, main_protein_id, cuisine_id,
                  created_at, updated_at
        "#,
        id,
        title.trim(),
    )
    .fetch_one(&mut *tx)
    .await?;
    recipe_tag::repository::copy_tags(&mut *tx, id, recipe.id).await?;
    recipe_ingredient::repository::copy_lines(&mut *tx, id, recipe.id).await?;
    tx.commit().await?;
    Ok(recipe)
}

/// Ingredient lines and tags go with the recipe; meal plans and the cooking log keep it, so
/// the database refuses the delete while either still points at it.
pub async fn delete(pool: &PgPool, id: Uuid) -> Result<Recipe, sqlx::Error> {
    sqlx::query_as!(
        Recipe,
        r#"
        DELETE FROM recipe
        WHERE id = $1
        RETURNING id, household_id, title, difficulty, time_mins, servings,
                  healthiness, min_gap_weeks, max_gap_weeks, main_protein_id, cuisine_id,
                  created_at, updated_at
        "#,
        id,
    )
    .fetch_one(pool)
    .await
}

pub async fn list_by_cuisine(pool: &PgPool, cuisine_id: Uuid) -> Result<Vec<Recipe>, sqlx::Error> {
    let recipes = sqlx::query_as!(
        Recipe,
        r#"
        SELECT id, household_id, title, difficulty, time_mins, servings,
               healthiness, min_gap_weeks, max_gap_weeks, main_protein_id, cuisine_id,
               created_at, updated_at
        FROM recipe
        WHERE cuisine_id = $1
        "#,
        cuisine_id,
    )
    .fetch_all(pool)
    .await?;
    Ok(recipes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::AppError;

    fn new_recipe(min_gap_weeks: Option<i16>, max_gap_weeks: Option<i16>) -> NewRecipe {
        NewRecipe {
            source_url: None,
            from_draft: None,
            household_id: None,
            title: "Pasta".to_string(),
            difficulty: 2,
            time_mins: 20,
            servings: 2,
            healthiness: None,
            min_gap_weeks,
            max_gap_weeks,
            protein: ProteinEntry::New("Beef".to_string()),
            cuisine: None,
            ingredients: Vec::new(),
            tags: Vec::new(),
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn drafts_are_separate_until_the_recipe_is_saved(pool: PgPool) {
        let first = save_draft(&pool, None, serde_json::json!({"title": "Pasta"}))
            .await
            .unwrap();
        assert!(list(&pool).await.unwrap().is_empty());
        let draft = drafts(&pool).await.unwrap().pop().unwrap();
        let key = Some((draft.id, draft.revision));
        assert_eq!(key, Some(first));
        let second = save_draft(&pool, key, serde_json::json!({"title": "Pasta with peas"}))
            .await
            .unwrap();
        assert!(save_draft(&pool, key, serde_json::json!({})).await.is_err());
        let draft = drafts(&pool).await.unwrap().pop().unwrap();
        assert_eq!((draft.id, draft.revision), second);
        let mut recipe = new_recipe(None, None);
        recipe.from_draft = Some((draft.id, draft.revision));
        recipe.servings = 0;
        assert!(create_with_ingredients(&pool, recipe.clone())
            .await
            .is_err());
        assert_eq!(drafts(&pool).await.unwrap(), [draft]);
        recipe.servings = 2;
        recipe.time_mins = 0;
        recipe.difficulty = 0;
        recipe.source_url = Some("https://example.com/peas".into());
        let saved = create_with_ingredients(&pool, recipe).await.unwrap();
        let copied = copy(&pool, saved.recipe.id, "More pasta").await.unwrap();
        assert_eq!((copied.time_mins, copied.difficulty), (0, 0));
        for id in [saved.recipe.id, copied.id] {
            assert_eq!(
                get_detail(&pool, id)
                    .await
                    .unwrap()
                    .overview
                    .source_url
                    .as_deref(),
                Some("https://example.com/peas")
            );
        }
        assert!(drafts(&pool).await.unwrap().is_empty());

        let refused = set_source_url(&pool, copied.id, Some("not a link".into())).await;
        assert_eq!(
            AppError::from(refused.unwrap_err()).to_string(),
            "Enter a full web link, starting with https://."
        );
        set_source_url(&pool, copied.id, None).await.unwrap();
        let detail = get_detail(&pool, copied.id).await.unwrap();
        assert!(detail.overview.source_url.is_none());
    }

    fn update_to(
        recipe: &Recipe,
        min_gap_weeks: Option<i16>,
        max_gap_weeks: Option<i16>,
    ) -> UpdateRecipe {
        UpdateRecipe {
            title: "Pasta".to_string(),
            difficulty: 2,
            time_mins: 20,
            servings: 2,
            healthiness: None,
            min_gap_weeks,
            max_gap_weeks,
            protein: ProteinEntry::Existing(recipe.main_protein_id.unwrap()),
            cuisine: None,
            tags: Vec::new(),
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn gaps_survive_create_update_and_copy(pool: PgPool) {
        let created = create_with_ingredients(&pool, new_recipe(Some(2), Some(6)))
            .await
            .unwrap()
            .recipe;
        assert_eq!(
            (created.min_gap_weeks, created.max_gap_weeks),
            (Some(2), Some(6))
        );

        let updated = update(&pool, created.id, update_to(&created, None, Some(12)))
            .await
            .unwrap();
        assert_eq!(
            (updated.min_gap_weeks, updated.max_gap_weeks),
            (None, Some(12))
        );

        let copied = copy(&pool, created.id, "Pasta again").await.unwrap();
        assert_eq!(
            (copied.min_gap_weeks, copied.max_gap_weeks),
            (None, Some(12))
        );
        let read = get(&pool, copied.id).await.unwrap();
        assert_eq!((read.min_gap_weeks, read.max_gap_weeks), (None, Some(12)));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_shortest_gap_longer_than_the_longest_is_refused_until_it_is_fixed(pool: PgPool) {
        let created = create_with_ingredients(&pool, new_recipe(None, None))
            .await
            .unwrap()
            .recipe;

        let refused = update(&pool, created.id, update_to(&created, Some(8), Some(2)))
            .await
            .unwrap_err();
        assert_eq!(
            AppError::from(refused).to_string(),
            "The shortest gap can't be longer than the longest."
        );

        let fixed = update(&pool, created.id, update_to(&created, Some(2), Some(8)))
            .await
            .unwrap();
        assert_eq!(
            (fixed.min_gap_weeks, fixed.max_gap_weeks),
            (Some(2), Some(8))
        );
    }

    fn recipe_called(title: &str, protein_id: Uuid, tags: &[&str]) -> NewRecipe {
        NewRecipe {
            title: title.to_string(),
            protein: ProteinEntry::Existing(protein_id),
            tags: tags.iter().map(|t| TagEntry::New(t.to_string())).collect(),
            ..new_recipe(None, None)
        }
    }

    fn no_changes() -> BulkRecipeUpdate {
        BulkRecipeUpdate {
            main_protein_id: FieldChange::Keep,
            cuisine_id: FieldChange::Keep,
            difficulty: FieldChange::Keep,
            time_mins: FieldChange::Keep,
            servings: FieldChange::Keep,
            healthiness: FieldChange::Keep,
            add_tags: Vec::new(),
            remove_tags: Vec::new(),
        }
    }

    async fn tag_names(pool: &PgPool, id: Uuid) -> Vec<String> {
        get_detail(pool, id)
            .await
            .unwrap()
            .overview
            .tags
            .into_iter()
            .map(|t| t.name)
            .collect()
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_bulk_edit_changes_only_the_fields_it_sets(pool: PgPool) {
        let beef = protein::repository::create(
            &pool,
            NewProtein {
                household_id: None,
                name: "Beef".to_string(),
            },
        )
        .await
        .unwrap();
        let chicken = protein::repository::create(
            &pool,
            NewProtein {
                household_id: None,
                name: "Chicken".to_string(),
            },
        )
        .await
        .unwrap();
        let pasta = NewRecipe {
            difficulty: 1,
            time_mins: 15,
            healthiness: Some(4),
            ..recipe_called("Pasta", beef.id, &[])
        };
        let stew = NewRecipe {
            difficulty: 4,
            time_mins: 90,
            healthiness: Some(4),
            ..recipe_called("Stew", beef.id, &[])
        };
        let pasta = create_with_ingredients(&pool, pasta).await.unwrap().recipe;
        let stew = create_with_ingredients(&pool, stew).await.unwrap().recipe;

        let changes = BulkRecipeUpdate {
            main_protein_id: FieldChange::Set(chicken.id),
            servings: FieldChange::Set(6),
            healthiness: FieldChange::Set(None),
            ..no_changes()
        };
        let changed = update_many(&pool, &[pasta.id, stew.id], changes)
            .await
            .unwrap();

        assert_eq!(changed, 2);
        let pasta = get(&pool, pasta.id).await.unwrap();
        let stew = get(&pool, stew.id).await.unwrap();
        assert_eq!(
            (pasta.main_protein_id, pasta.servings, pasta.healthiness),
            (Some(chicken.id), 6, None)
        );
        assert_eq!((pasta.difficulty, pasta.time_mins), (1, 15));
        assert_eq!(
            (stew.main_protein_id, stew.servings, stew.healthiness),
            (Some(chicken.id), 6, None)
        );
        assert_eq!((stew.difficulty, stew.time_mins), (4, 90));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_bulk_edit_adds_and_removes_tags_and_keeps_the_others(pool: PgPool) {
        let beef = protein::repository::create(
            &pool,
            NewProtein {
                household_id: None,
                name: "Beef".to_string(),
            },
        )
        .await
        .unwrap();
        let pasta =
            create_with_ingredients(&pool, recipe_called("Pasta", beef.id, &["Quick", "Spicy"]))
                .await
                .unwrap()
                .recipe;
        let stew =
            create_with_ingredients(&pool, recipe_called("Stew", beef.id, &["Quick", "Veggie"]))
                .await
                .unwrap()
                .recipe;
        let quick = get_detail(&pool, pasta.id)
            .await
            .unwrap()
            .overview
            .tags
            .into_iter()
            .find(|t| t.name == "Quick")
            .unwrap()
            .id;

        let changes = BulkRecipeUpdate {
            remove_tags: vec![quick],
            add_tags: vec![
                TagEntry::New("Family".to_string()),
                TagEntry::New("spicy".to_string()),
            ],
            ..no_changes()
        };
        update_many(&pool, &[pasta.id, stew.id], changes)
            .await
            .unwrap();

        assert_eq!(tag_names(&pool, pasta.id).await, ["Family", "Spicy"]);
        assert_eq!(
            tag_names(&pool, stew.id).await,
            ["Family", "Spicy", "Veggie"]
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_refused_bulk_edit_changes_nothing_until_it_is_fixed(pool: PgPool) {
        let beef = protein::repository::create(
            &pool,
            NewProtein {
                household_id: None,
                name: "Beef".to_string(),
            },
        )
        .await
        .unwrap();
        let pasta = create_with_ingredients(&pool, recipe_called("Pasta", beef.id, &["Quick"]))
            .await
            .unwrap()
            .recipe;
        let quick = get_detail(&pool, pasta.id).await.unwrap().overview.tags[0].id;
        let bulk = |time_mins| BulkRecipeUpdate {
            remove_tags: vec![quick],
            add_tags: vec![TagEntry::New("Family".to_string())],
            time_mins: FieldChange::Set(time_mins),
            ..no_changes()
        };

        let refused = update_many(&pool, &[pasta.id], bulk(-1)).await.unwrap_err();
        assert_eq!(
            AppError::from(refused).to_string(),
            "Time cannot be negative."
        );
        assert_eq!(tag_names(&pool, pasta.id).await, ["Quick"]);
        assert_eq!(get(&pool, pasta.id).await.unwrap().time_mins, 20);

        let changed = update_many(&pool, &[pasta.id], bulk(30)).await.unwrap();
        assert_eq!(changed, 1);
        assert_eq!(tag_names(&pool, pasta.id).await, ["Family"]);
        assert_eq!(get(&pool, pasta.id).await.unwrap().time_mins, 30);
    }
}
