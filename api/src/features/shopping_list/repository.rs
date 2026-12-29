use crate::features::{meal_plan, shopping_list_item};
use domain::shopping_list::{
    NewShoppingList, ShoppingList, ShoppingListDetail, ShoppingListForPlan, UpdateShoppingList,
};
use sqlx::PgPool;
use uuid::Uuid;

pub async fn list(pool: &PgPool) -> Result<Vec<ShoppingList>, sqlx::Error> {
    let lists = sqlx::query_as!(
        ShoppingList,
        r#"
        SELECT id, household_id, meal_plan_id, name, created_at, updated_at
        FROM shopping_list
        ORDER BY created_at DESC
        "#,
    )
    .fetch_all(pool)
    .await?;
    Ok(lists)
}

pub async fn get(pool: &PgPool, id: Uuid) -> Result<ShoppingList, sqlx::Error> {
    let list = sqlx::query_as!(
        ShoppingList,
        r#"
        SELECT id, household_id, meal_plan_id, name, created_at, updated_at
        FROM shopping_list
        WHERE id = $1
        "#,
        id,
    )
    .fetch_one(pool)
    .await?;
    Ok(list)
}

/// The list generated from a plan, if one has been made.
pub async fn find_for_plan(
    pool: &PgPool,
    meal_plan_id: Uuid,
) -> Result<Option<ShoppingList>, sqlx::Error> {
    sqlx::query_as!(
        ShoppingList,
        r#"
        SELECT id, household_id, meal_plan_id, name, created_at, updated_at
        FROM shopping_list
        WHERE meal_plan_id = $1
        "#,
        meal_plan_id,
    )
    .fetch_optional(pool)
    .await
}

/// Build a plan's list, or rebuild the one it already has. Each line is one
/// ingredient summed across the plan's recipes, in the ingredient's current unit.
/// Rebuilding leaves lines already ticked as they are, drops lines the plan no longer
/// needs, leaves lines added by hand alone, and bumps the list's `updated_at`, which is
/// what the stale check compares against.
///
/// Lines added by hand and not yet bought move here from the household's list for the
/// plan before, so what was added during the week survives rolling the next.
pub async fn generate_for_plan(
    pool: &PgPool,
    meal_plan_id: Uuid,
) -> Result<ShoppingList, sqlx::Error> {
    let mut tx = pool.begin().await?;

    let list = sqlx::query_as!(
        ShoppingList,
        r#"
        INSERT INTO shopping_list (household_id, meal_plan_id)
        SELECT household_id, id
        FROM meal_plan
        WHERE id = $1
        ON CONFLICT ON CONSTRAINT uq_shopping_list_meal_plan
        DO UPDATE SET household_id = EXCLUDED.household_id
        RETURNING id, household_id, meal_plan_id, name, created_at, updated_at
        "#,
        meal_plan_id,
    )
    .fetch_one(&mut *tx)
    .await?;

    let _carried = sqlx::query_scalar!(
        r#"
        UPDATE shopping_list_item
        SET shopping_list_id = $1, qty = NULL, note = NULL, is_covered = false
        WHERE shopping_list_id = (
                SELECT earlier_list.id
                FROM shopping_list AS earlier_list
                JOIN meal_plan AS earlier_plan ON earlier_plan.id = earlier_list.meal_plan_id
                JOIN meal_plan AS this_plan ON this_plan.id = $2
                WHERE earlier_list.household_id = $3
                  AND earlier_plan.created_at < this_plan.created_at
                ORDER BY earlier_plan.created_at DESC
                LIMIT 1
            )
          AND added_by_hand
          AND NOT is_purchased
          AND NOT is_cleared
          AND (
              ingredient_id IS NULL
              OR ingredient_id NOT IN (
                  SELECT ingredient_id
                  FROM shopping_list_item
                  WHERE shopping_list_id = $1 AND ingredient_id IS NOT NULL
              )
          )
        RETURNING id
        "#,
        list.id,
        meal_plan_id,
        list.household_id,
    )
    .fetch_all(&mut *tx)
    .await?;

    let _upserted = sqlx::query_scalar!(
        r#"
        INSERT INTO shopping_list_item (shopping_list_id, ingredient_id, unit_id, qty, note)
        SELECT $1::uuid, needed.ingredient_id, ingredient.unit_id, needed.qty,
               CASE WHEN needed.all_optional THEN 'optional' END
        FROM (
            SELECT recipe_ingredient.ingredient_id,
                   SUM(recipe_ingredient.qty) AS qty,
                   BOOL_AND(recipe_ingredient.is_optional) AS all_optional
            FROM planned_meal
            JOIN recipe_ingredient ON recipe_ingredient.recipe_id = planned_meal.recipe_id
            WHERE planned_meal.meal_plan_id = $2
            GROUP BY recipe_ingredient.ingredient_id
        ) AS needed
        JOIN ingredient ON ingredient.id = needed.ingredient_id
        ON CONFLICT ON CONSTRAINT uq_shopping_list_item
        DO UPDATE SET unit_id = EXCLUDED.unit_id,
                      qty = EXCLUDED.qty,
                      note = EXCLUDED.note,
                      is_covered = false
        WHERE NOT shopping_list_item.is_purchased
        RETURNING id
        "#,
        list.id,
        meal_plan_id,
    )
    .fetch_all(&mut *tx)
    .await?;

    let _removed = sqlx::query_scalar!(
        r#"
        DELETE FROM shopping_list_item
        WHERE shopping_list_id = $1
          AND NOT added_by_hand
          AND ingredient_id NOT IN (
              SELECT recipe_ingredient.ingredient_id
              FROM planned_meal
              JOIN recipe_ingredient ON recipe_ingredient.recipe_id = planned_meal.recipe_id
              WHERE planned_meal.meal_plan_id = $2
          )
        RETURNING id
        "#,
        list.id,
        meal_plan_id,
    )
    .fetch_all(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(list)
}

/// The plan's list, generating it first if the plan has none yet.
pub async fn ensure_for_plan(
    pool: &PgPool,
    meal_plan_id: Uuid,
) -> Result<ShoppingList, sqlx::Error> {
    match find_for_plan(pool, meal_plan_id).await? {
        Some(list) => Ok(list),
        None => generate_for_plan(pool, meal_plan_id).await,
    }
}

/// Whether any day of the list's plan changed after the list was generated.
async fn is_stale(pool: &PgPool, list_id: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        SELECT COALESCE(MAX(planned_meal.updated_at) > shopping_list.updated_at, false) AS "is_stale!"
        FROM shopping_list
        LEFT JOIN planned_meal ON planned_meal.meal_plan_id = shopping_list.meal_plan_id
        WHERE shopping_list.id = $1
        GROUP BY shopping_list.id
        "#,
        list_id,
    )
    .fetch_one(pool)
    .await
}

/// A plan and its list with every line, ready for the shopping-list page.
pub async fn for_plan(
    pool: &PgPool,
    meal_plan_id: Uuid,
) -> Result<ShoppingListForPlan, sqlx::Error> {
    let plan = meal_plan::repository::get_summary(pool, meal_plan_id).await?;
    let list = match find_for_plan(pool, plan.id).await? {
        Some(list) => {
            let items = shopping_list_item::repository::lines(pool, list.id).await?;
            let is_stale = is_stale(pool, list.id).await?;
            Some(ShoppingListDetail {
                list,
                items,
                is_stale,
            })
        }
        None => None,
    };
    Ok(ShoppingListForPlan { plan, list })
}

/// [`for_plan`] for the latest active plan. `None` when there is no such plan.
pub async fn for_latest_plan(pool: &PgPool) -> Result<Option<ShoppingListForPlan>, sqlx::Error> {
    let Some(plan) = meal_plan::repository::latest(pool).await? else {
        return Ok(None);
    };
    for_plan(pool, plan.id).await.map(Some)
}

pub async fn create(pool: &PgPool, new_list: NewShoppingList) -> Result<ShoppingList, sqlx::Error> {
    let list = sqlx::query_as!(
        ShoppingList,
        r#"
        INSERT INTO shopping_list (household_id, meal_plan_id, name)
        VALUES ($1, $2, $3)
        RETURNING id, household_id, meal_plan_id, name, created_at, updated_at
        "#,
        new_list.household_id,
        new_list.meal_plan_id,
        new_list.name,
    )
    .fetch_one(pool)
    .await?;
    Ok(list)
}

pub async fn update(
    pool: &PgPool,
    id: Uuid,
    list: UpdateShoppingList,
) -> Result<ShoppingList, sqlx::Error> {
    let list = sqlx::query_as!(
        ShoppingList,
        r#"
        UPDATE shopping_list
        SET meal_plan_id = COALESCE($1, meal_plan_id),
            name = COALESCE($2, name)
        WHERE id = $3
        RETURNING id, household_id, meal_plan_id, name, created_at, updated_at
        "#,
        list.meal_plan_id,
        list.name,
        id,
    )
    .fetch_one(pool)
    .await?;
    Ok(list)
}

pub async fn delete(pool: &PgPool, id: Uuid) -> Result<ShoppingList, sqlx::Error> {
    let list = sqlx::query_as!(
        ShoppingList,
        r#"
        DELETE FROM shopping_list
        WHERE id = $1
        RETURNING id, household_id, meal_plan_id, name, created_at, updated_at
        "#,
        id,
    )
    .fetch_one(pool)
    .await?;
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::shopping_list::current;
    use crate::features::shopping_list_item::repository::{
        add, add_custom, clear_bought, lines, remove_custom, set_category, set_purchased,
    };
    use domain::shopping_list_item::NewListLine;

    struct Fixture {
        plan_id: Uuid,
        rice_recipe: Uuid,
    }

    async fn fixture(pool: &PgPool) -> Fixture {
        let household =
            sqlx::query_scalar!("INSERT INTO household (name) VALUES ('Home') RETURNING id")
                .fetch_one(pool)
                .await
                .unwrap();
        let unit = sqlx::query_scalar!("INSERT INTO unit (name) VALUES ('g') RETURNING id")
            .fetch_one(pool)
            .await
            .unwrap();
        let mut recipes = Vec::new();
        for (title, name) in [("Pasta", "Spaghetti"), ("Rice bowl", "Rice")] {
            let ingredient = sqlx::query_scalar!(
                "INSERT INTO ingredient (unit_id, name) VALUES ($1, $2) RETURNING id",
                unit,
                name,
            )
            .fetch_one(pool)
            .await
            .unwrap();
            let recipe = sqlx::query_scalar!(
                "INSERT INTO recipe (title, difficulty, time_mins, servings) VALUES ($1, 1, 20, 2) RETURNING id",
                title,
            )
            .fetch_one(pool)
            .await
            .unwrap();
            sqlx::query_scalar!(
                "INSERT INTO recipe_ingredient (recipe_id, ingredient_id, qty) VALUES ($1, $2, 100) RETURNING id",
                recipe,
                ingredient,
            )
            .fetch_one(pool)
            .await
            .unwrap();
            recipes.push(recipe);
        }
        let plan_id = sqlx::query_scalar!(
            "INSERT INTO meal_plan (household_id, start_date) VALUES ($1, '2026-11-02') RETURNING id",
            household,
        )
        .fetch_one(pool)
        .await
        .unwrap();
        sqlx::query_scalar!(
            "INSERT INTO planned_meal (meal_plan_id, recipe_id, day_index, scheduled_date)
             VALUES ($1, $2, 1, '2026-11-02'), ($1, $3, 2, '2026-11-03')
             RETURNING id",
            plan_id,
            recipes[0],
            recipes[1],
        )
        .fetch_all(pool)
        .await
        .unwrap();
        Fixture {
            plan_id,
            rice_recipe: recipes[1],
        }
    }

    fn names(lines: &[domain::shopping_list_item::ShoppingListLine]) -> Vec<&str> {
        lines.iter().map(|l| l.ingredient.as_str()).collect()
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn current_shop_keeps_manual_items_and_only_adds_awake_required_ingredients_on_keep(
        pool: PgPool,
    ) {
        let f = fixture(&pool).await;
        let shop = current::load(&pool).await.unwrap();
        let bags = add(&pool, shop.list.id, NewListLine::Item("Bin bags".into()))
            .await
            .unwrap();
        sqlx::query_scalar!(
            "WITH extras AS (
                INSERT INTO ingredient (name, unit_id)
                SELECT extra.name, unit.id FROM (VALUES ('Salt'), ('Chilli')) AS extra(name)
                CROSS JOIN unit WHERE unit.name='g' RETURNING id, name
             ), sleep AS (
                INSERT INTO slept_ingredient (household_id, ingredient_id, sleep_until)
                SELECT $1, id, current_date + 7 FROM extras WHERE name='Salt'
             )
             INSERT INTO recipe_ingredient (recipe_id, ingredient_id, qty, is_optional)
             SELECT $2, id, 1, name='Chilli' FROM extras RETURNING id",
            shop.list.household_id,
            f.rice_recipe
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        crate::features::roll::service::keep_roll(
            &pool,
            domain::roll::KeepRollRequest {
                household_id: Some(shop.list.household_id),
                seed: None,
                constraints: Default::default(),
                recipe_ids: vec![f.rice_recipe],
            },
        )
        .await
        .unwrap();
        let after = current::load(&pool).await.unwrap();
        assert_eq!(after.list.id, shop.list.id);
        assert_eq!(names(&after.items), ["Rice", "Bin bags"]);
        assert_eq!(after.items[0].used_in, ["Rice bowl"]);
        assert_eq!(after.items[1].id, bags.id);
    }

    async fn keep(pool: &PgPool, recipe: Uuid) -> Uuid {
        crate::features::roll::service::keep_roll(
            pool,
            domain::roll::KeepRollRequest {
                household_id: None,
                seed: None,
                constraints: Default::default(),
                recipe_ids: vec![recipe],
            },
        )
        .await
        .unwrap()
        .plan
        .id
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn keeping_a_week_lists_ingredients_still_ticked_from_the_last_shop(pool: PgPool) {
        let f = fixture(&pool).await;
        keep(&pool, f.rice_recipe).await;
        let line = current::load(&pool).await.unwrap().items[0].id;
        set_purchased(&pool, line, true).await.unwrap();

        keep(&pool, f.rice_recipe).await;

        let after = current::load(&pool).await.unwrap();
        assert_eq!(names(&after.items), ["Rice"]);
        assert!(!after.items[0].is_purchased);
        assert_eq!(after.items[0].used_in, ["Rice bowl"]);
        assert_eq!(after.items[0].qty, Some(100.into()));
        let purchases = sqlx::query_scalar!(
            r#"SELECT count(*) AS "count!" FROM purchase WHERE line_id = $1"#,
            line
        );
        assert_eq!(purchases.fetch_one(&pool).await.unwrap(), 1);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn changing_a_kept_dinner_updates_only_what_that_dinner_needed(pool: PgPool) {
        use crate::features::planned_meal::repository::{list_detail, set_recipe};
        let f = fixture(&pool).await;
        let pasta = sqlx::query_scalar!("SELECT id FROM recipe WHERE title = 'Pasta'")
            .fetch_one(&pool)
            .await
            .unwrap();
        let plan = keep(&pool, f.rice_recipe).await;
        let shop = current::load(&pool).await.unwrap();
        add(&pool, shop.list.id, NewListLine::Item("Bin bags".into()))
            .await
            .unwrap();
        let dinner = list_detail(&pool, plan).await.unwrap()[0].id;

        set_recipe(&pool, dinner, pasta).await.unwrap();
        let after = current::load(&pool).await.unwrap();
        assert_eq!(names(&after.items), ["Spaghetti", "Bin bags"]);

        let spaghetti = after.items[0].id;
        set_purchased(&pool, spaghetti, true).await.unwrap();
        set_recipe(&pool, dinner, f.rice_recipe).await.unwrap();
        let after = current::load(&pool).await.unwrap();
        let mut listed = names(&after.items);
        listed.sort_unstable();
        assert_eq!(listed, ["Bin bags", "Rice", "Spaghetti"]);
        assert!(after
            .items
            .iter()
            .all(|l| l.is_purchased == (l.id == spaghetti)));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn current_shop_previews_sleep_and_includes_selected_ingredients_once(pool: PgPool) {
        let f = fixture(&pool).await;
        let shop = current::load(&pool).await.unwrap();
        assert!(shop.items.is_empty());
        let recipe = Some(f.rice_recipe);
        let plan = Some(f.plan_id);
        let choices = current::preview(&pool, None, recipe).await.unwrap();
        assert_eq!(choices.len(), 1);
        let rice = choices[0].id;
        sqlx::query_scalar!(
            "INSERT INTO slept_ingredient(household_id, ingredient_id, sleep_until)
                      VALUES ($1, $2, current_date + 7) RETURNING id",
            shop.list.household_id,
            rice
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        let choices = current::preview(&pool, plan, None).await.unwrap();
        assert_eq!(choices.len(), 2);
        assert!(choices
            .iter()
            .any(|c| c.id == rice && c.asleep && !c.listed));
        assert!(current::load(&pool).await.unwrap().items.is_empty());
        for _ in 0..2 {
            current::include(&pool, plan, None, vec![rice])
                .await
                .unwrap();
        }
        let after = current::load(&pool).await.unwrap();
        assert_eq!(after.list.id, shop.list.id);
        assert_eq!(names(&after.items), ["Rice"]);
        assert_eq!(after.items[0].used_in, ["Rice bowl"]);
        assert_eq!(after.items[0].qty, Some(100.into()));
        assert!(after.items[0].sleep_until.is_none());
        let choices = current::preview(&pool, None, recipe).await.unwrap();
        assert!(choices[0].listed && choices[0].asleep);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn current_shop_retains_purchase_but_drops_meal_labels_on_manual_readd(pool: PgPool) {
        let f = fixture(&pool).await;
        let plan = Some(f.plan_id);
        let rice = current::preview(&pool, None, Some(f.rice_recipe))
            .await
            .unwrap()[0]
            .id;
        current::include(&pool, plan, None, vec![rice])
            .await
            .unwrap();
        let shop = current::load(&pool).await.unwrap();
        let line = shop.items[0].id;
        set_purchased(&pool, line, true).await.unwrap();
        set_purchased(&pool, line, false).await.unwrap();
        assert_eq!(
            sqlx::query_scalar!(
                r#"SELECT count(*) AS "count!" FROM purchase WHERE line_id=$1"#,
                line
            )
            .fetch_one(&pool)
            .await
            .unwrap(),
            0
        );
        set_purchased(&pool, line, true).await.unwrap();
        set_purchased(&pool, line, true).await.unwrap();
        assert_eq!(clear_bought(&pool, shop.list.id).await.unwrap(), 1);
        assert!(current::load(&pool).await.unwrap().items.is_empty());
        assert!(!current::preview(&pool, plan, None)
            .await
            .unwrap()
            .iter()
            .any(|c| c.id == rice));
        current::include(&pool, plan, None, vec![rice])
            .await
            .unwrap();
        assert!(current::load(&pool).await.unwrap().items.is_empty());
        add(&pool, shop.list.id, NewListLine::Ingredient(rice))
            .await
            .unwrap();
        let after = current::load(&pool).await.unwrap();
        assert_eq!(names(&after.items), ["Rice"]);
        assert!(!after.items[0].is_purchased);
        assert!(after.items[0].used_in.is_empty());
        assert!(after.items[0].qty.is_none());
        assert_eq!(
            sqlx::query_scalar!(
                r#"SELECT count(*) AS "count!" FROM purchase WHERE line_id=$1"#,
                line
            )
            .fetch_one(&pool)
            .await
            .unwrap(),
            1
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn current_shop_reuses_case_insensitive_custom_items_after_purchase(pool: PgPool) {
        let list = current::load(&pool).await.unwrap().list;
        let first = add(&pool, list.id, NewListLine::Item("Bin bags".into()))
            .await
            .unwrap();
        set_purchased(&pool, first.id, true).await.unwrap();
        let again = add(&pool, list.id, NewListLine::Item("  BIN BAGS ".into()))
            .await
            .unwrap();
        assert_eq!(again.id, first.id);
        assert!(!again.is_purchased);
        assert_eq!(
            names(&current::load(&pool).await.unwrap().items),
            ["Bin bags"]
        );
        assert_eq!(
            sqlx::query_scalar!(
                r#"SELECT count(*) AS "count!" FROM purchase WHERE line_id=$1"#,
                first.id
            )
            .fetch_one(&pool)
            .await
            .unwrap(),
            1
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn rebuild_keeps_custom_items_and_their_tick(pool: PgPool) {
        let f = fixture(&pool).await;
        let list = generate_for_plan(&pool, f.plan_id).await.unwrap();
        let bags = add_custom(&pool, list.id, "  Bin bags ").await.unwrap();
        sqlx::query_scalar!(
            "UPDATE shopping_list_item SET is_purchased = true WHERE id = $1 RETURNING id",
            bags.id,
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        sqlx::query_scalar!(
            "DELETE FROM planned_meal WHERE recipe_id = $1 RETURNING id",
            f.rice_recipe,
        )
        .fetch_all(&pool)
        .await
        .unwrap();

        generate_for_plan(&pool, f.plan_id).await.unwrap();

        let after = lines(&pool, list.id).await.unwrap();
        assert_eq!(names(&after), ["Spaghetti", "Bin bags"]);
        let kept = &after[1];
        assert_eq!(kept.id, bags.id);
        assert!(kept.is_purchased);
        assert!(kept.ingredient_id.is_none());
        assert!(kept.qty.is_none());
        assert!(kept.used_in.is_empty());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn rebuild_with_an_emptied_plan_still_keeps_custom_items(pool: PgPool) {
        let f = fixture(&pool).await;
        let list = generate_for_plan(&pool, f.plan_id).await.unwrap();
        add_custom(&pool, list.id, "Bin bags").await.unwrap();
        sqlx::query_scalar!(
            "DELETE FROM planned_meal WHERE meal_plan_id = $1 RETURNING id",
            f.plan_id,
        )
        .fetch_all(&pool)
        .await
        .unwrap();

        generate_for_plan(&pool, f.plan_id).await.unwrap();

        let after = lines(&pool, list.id).await.unwrap();
        assert_eq!(names(&after), ["Bin bags"]);
    }

    async fn next_week(pool: &PgPool, previous_plan: Uuid) -> Uuid {
        sqlx::query_scalar!(
            "UPDATE meal_plan SET created_at = now() - interval '7 days' WHERE id = $1 RETURNING id",
            previous_plan,
        )
        .fetch_one(pool)
        .await
        .unwrap();
        sqlx::query_scalar!(
            "INSERT INTO meal_plan (household_id, start_date)
             SELECT household_id, '2026-11-09' FROM meal_plan WHERE id = $1
             RETURNING id",
            previous_plan,
        )
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_new_week_takes_over_the_unbought_items_added_to_the_last(pool: PgPool) {
        let f = fixture(&pool).await;
        let last_week = generate_for_plan(&pool, f.plan_id).await.unwrap();
        add_custom(&pool, last_week.id, "Bin bags").await.unwrap();
        let candles = add_custom(&pool, last_week.id, "Candles").await.unwrap();
        set_purchased(&pool, candles.id, true).await.unwrap();
        let this_plan = next_week(&pool, f.plan_id).await;

        let this_week = generate_for_plan(&pool, this_plan).await.unwrap();

        assert_eq!(
            names(&lines(&pool, this_week.id).await.unwrap()),
            ["Bin bags"]
        );
        let left = lines(&pool, last_week.id).await.unwrap();
        assert_eq!(names(&left), ["Rice", "Spaghetti", "Candles"]);

        generate_for_plan(&pool, f.plan_id).await.unwrap();
        assert_eq!(
            names(&lines(&pool, this_week.id).await.unwrap()),
            ["Bin bags"]
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn an_ingredient_added_by_hand_survives_a_rebuild_and_moves_to_next_week(pool: PgPool) {
        let f = fixture(&pool).await;
        let flour =
            sqlx::query_scalar!("INSERT INTO ingredient (name) VALUES ('Flour') RETURNING id")
                .fetch_one(&pool)
                .await
                .unwrap();
        let last_week = generate_for_plan(&pool, f.plan_id).await.unwrap();
        add(&pool, last_week.id, NewListLine::Ingredient(flour))
            .await
            .unwrap();

        generate_for_plan(&pool, f.plan_id).await.unwrap();
        let rebuilt = lines(&pool, last_week.id).await.unwrap();
        assert_eq!(names(&rebuilt), ["Flour", "Rice", "Spaghetti"]);
        assert!(rebuilt[0].added_by_hand && rebuilt[0].qty.is_none());

        let this_plan = next_week(&pool, f.plan_id).await;
        let this_week = generate_for_plan(&pool, this_plan).await.unwrap();
        let carried = lines(&pool, this_week.id).await.unwrap();
        assert_eq!(names(&carried), ["Flour"]);

        remove_custom(&pool, this_week.id, carried[0].id)
            .await
            .unwrap();
        assert!(lines(&pool, this_week.id).await.unwrap().is_empty());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_category_follows_the_ingredient_or_item_onto_later_lists(pool: PgPool) {
        let f = fixture(&pool).await;
        let category = crate::features::shopping_category::repository::create(&pool, "Household")
            .await
            .unwrap();
        let list = generate_for_plan(&pool, f.plan_id).await.unwrap();
        let bags = add_custom(&pool, list.id, "Bin bags").await.unwrap();
        let rice = line_named(&pool, list.id, "Rice").await;

        set_category(&pool, bags.id, Some(category.id))
            .await
            .unwrap();
        set_category(&pool, rice, Some(category.id)).await.unwrap();
        remove_custom(&pool, list.id, bags.id).await.unwrap();
        let again = add_custom(&pool, list.id, "bin BAGS").await.unwrap();

        let after = lines(&pool, list.id).await.unwrap();
        let category_of = |id: Uuid| after.iter().find(|l| l.id == id).unwrap().category_id;
        assert_eq!(category_of(again.id), Some(category.id));
        assert_eq!(category_of(rice), Some(category.id));
        assert_eq!(
            after.iter().find(|l| l.id == again.id).unwrap().ingredient,
            "Bin bags"
        );
        let spaghetti = line_named(&pool, list.id, "Spaghetti").await;
        assert_eq!(category_of(spaghetti), None);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn custom_items_can_repeat_and_be_removed_but_blank_ones_are_refused(pool: PgPool) {
        let f = fixture(&pool).await;
        let list = generate_for_plan(&pool, f.plan_id).await.unwrap();

        let first = add_custom(&pool, list.id, "Bin bags").await.unwrap();
        add_custom(&pool, list.id, "Bin bags").await.unwrap();
        assert!(add_custom(&pool, list.id, "   ").await.is_err());
        assert_eq!(lines(&pool, list.id).await.unwrap().len(), 4);

        remove_custom(&pool, list.id, first.id).await.unwrap();
        let after = lines(&pool, list.id).await.unwrap();
        assert_eq!(names(&after), ["Rice", "Spaghetti", "Bin bags"]);

        let ingredient_line = after[0].id;
        assert!(remove_custom(&pool, list.id, ingredient_line)
            .await
            .is_err());
        assert_eq!(lines(&pool, list.id).await.unwrap().len(), 3);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn clearing_bought_removes_only_ticked_custom_items(pool: PgPool) {
        let f = fixture(&pool).await;
        let list = generate_for_plan(&pool, f.plan_id).await.unwrap();
        let bags = add_custom(&pool, list.id, "Bin bags").await.unwrap();
        add_custom(&pool, list.id, "Candles").await.unwrap();
        let before = lines(&pool, list.id).await.unwrap();
        set_purchased(&pool, before[0].id, true).await.unwrap();
        set_purchased(&pool, bags.id, true).await.unwrap();

        assert_eq!(clear_bought(&pool, list.id).await.unwrap(), 2);

        let after = lines(&pool, list.id).await.unwrap();
        assert_eq!(names(&after), ["Spaghetti", "Candles"]);

        generate_for_plan(&pool, f.plan_id).await.unwrap();
        let rebuilt = lines(&pool, list.id).await.unwrap();
        assert_eq!(names(&rebuilt), ["Spaghetti", "Candles"]);
    }

    async fn line_named(pool: &PgPool, list_id: Uuid, name: &str) -> Uuid {
        lines(pool, list_id)
            .await
            .unwrap()
            .into_iter()
            .find(|line| line.ingredient == name)
            .unwrap()
            .id
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_unitless_ingredient_gets_a_line_with_no_unit(pool: PgPool) {
        let household =
            sqlx::query_scalar!("INSERT INTO household (name) VALUES ('Home') RETURNING id")
                .fetch_one(&pool)
                .await
                .unwrap();
        let eggs =
            sqlx::query_scalar!("INSERT INTO ingredient (name) VALUES ('Eggs') RETURNING id")
                .fetch_one(&pool)
                .await
                .unwrap();
        let recipe = sqlx::query_scalar!(
            "INSERT INTO recipe (title, difficulty, time_mins, servings) VALUES ('Omelette', 1, 10, 2) RETURNING id",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        sqlx::query_scalar!(
            "INSERT INTO recipe_ingredient (recipe_id, ingredient_id, qty) VALUES ($1, $2, 3) RETURNING id",
            recipe,
            eggs,
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        let plan = sqlx::query_scalar!(
            "INSERT INTO meal_plan (household_id, start_date) VALUES ($1, '2026-11-02') RETURNING id",
            household,
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        sqlx::query_scalar!(
            "INSERT INTO planned_meal (meal_plan_id, recipe_id, day_index, scheduled_date)
             VALUES ($1, $2, 1, '2026-11-02')
             RETURNING id",
            plan,
            recipe,
        )
        .fetch_one(&pool)
        .await
        .unwrap();

        let list = generate_for_plan(&pool, plan).await.unwrap();

        let items = sqlx::query_scalar!(
            "SELECT unit_id FROM shopping_list_item WHERE shopping_list_id = $1",
            list.id,
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(items, vec![None]);
        let lines = lines(&pool, list.id).await.unwrap();
        assert_eq!(names(&lines), vec!["Eggs"]);
        assert_eq!(lines[0].unit, "");
    }
}
