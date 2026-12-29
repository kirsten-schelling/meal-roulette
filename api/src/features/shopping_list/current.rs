use crate::features::{household, shopping_list_item};
use domain::shopping_list::{BuyAgain, ShopChoice, ShoppingList, ShoppingListDetail};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

async fn active(pool: &PgPool) -> Result<ShoppingList, sqlx::Error> {
    let house = household::repository::default_household(pool).await?;
    for_household(&mut *pool.acquire().await?, house.id).await
}
async fn for_household(conn: &mut PgConnection, house: Uuid) -> Result<ShoppingList, sqlx::Error> {
    sqlx::query_as!(
        ShoppingList,
        "INSERT INTO shopping_list(household_id,is_current,name) VALUES($1,true,'Shopping')
    ON CONFLICT (household_id) WHERE is_current DO UPDATE SET is_current=true
    RETURNING id,household_id,meal_plan_id,name,created_at,updated_at",
        house
    )
    .fetch_one(conn)
    .await
}

pub async fn load(pool: &PgPool) -> Result<ShoppingListDetail, sqlx::Error> {
    let list = active(pool).await?;
    let items = shopping_list_item::repository::lines(pool, list.id).await?;
    Ok(ShoppingListDetail {
        list,
        items,
        is_stale: false,
    })
}

pub async fn suggestions(pool: &PgPool) -> Result<Vec<BuyAgain>, sqlx::Error> {
    let house = household::repository::default_household(pool).await?;
    sqlx::query_as!(BuyAgain,r#"
    WITH history AS (
       SELECT coalesce(p.ingredient_id,s.ingredient_id,p.shopping_item_id) id,
          coalesce(p.ingredient_id,s.ingredient_id) IS NOT NULL ingredient, p.bought_at::date bought
       FROM purchase p LEFT JOIN shopping_item s ON s.id=p.shopping_item_id WHERE household_id=$1
    ), stats AS (
       SELECT id,ingredient,current_date-max(bought) AS days,
         CASE WHEN count(distinct bought)>=3 THEN round((max(bought)-min(bought))::numeric/(count(distinct bought)-1))::int END AS gap
       FROM history GROUP BY id,ingredient
    )
    SELECT st.id AS "id!", coalesce(i.name,s.name) AS "name!", ingredient AS "ingredient!", days AS "days!",gap AS "interval?"
    FROM stats st LEFT JOIN ingredient i ON i.id=st.id LEFT JOIN shopping_item s ON s.id=st.id
    WHERE coalesce(i.name,s.name) IS NOT NULL AND NOT EXISTS(SELECT 1 FROM slept_ingredient WHERE ingredient_id=st.id AND household_id=$1 AND sleep_until>=current_date)
    AND NOT EXISTS(SELECT 1 FROM shopping_list_item li JOIN shopping_list l ON l.id=li.shopping_list_id WHERE l.household_id=$1 AND l.is_current AND NOT li.is_cleared AND coalesce(li.ingredient_id,li.shopping_item_id)=st.id)
    ORDER BY (days>=gap) DESC NULLS LAST, days-gap DESC NULLS LAST,days LIMIT 6"#,house.id).fetch_all(pool).await
}

pub async fn preview(
    pool: &PgPool,
    plan: Option<Uuid>,
    recipe: Option<Uuid>,
) -> Result<Vec<ShopChoice>, sqlx::Error> {
    let list = active(pool).await?;
    sqlx::query_as!(ShopChoice,r#"
    SELECT i.id,i.name,bool_and(ri.is_optional) AS "optional!",
    (sl.id IS NOT NULL) AS "asleep!", (li.id IS NOT NULL AND NOT li.is_cleared) AS "listed!"
    FROM recipe_ingredient ri JOIN ingredient i ON i.id=ri.ingredient_id
    LEFT JOIN shopping_list_item li ON li.shopping_list_id=$1 AND li.ingredient_id=i.id
    LEFT JOIN slept_ingredient sl ON sl.household_id=$2 AND sl.ingredient_id=i.id AND sl.sleep_until>=current_date
    WHERE (ri.recipe_id=$3 OR EXISTS(SELECT 1 FROM planned_meal pm JOIN meal_plan p ON p.id=pm.meal_plan_id
       WHERE pm.meal_plan_id=$4 AND p.household_id=$2 AND pm.recipe_id=ri.recipe_id AND NOT EXISTS(SELECT 1 FROM cook_log c WHERE c.planned_meal_id=pm.id)))
    AND (li.id IS NULL OR li.is_cleared OR NOT li.is_purchased)
    AND NOT EXISTS(SELECT 1 FROM shopping_source src WHERE src.line_id=li.id AND src.plan_id=$4 AND src.recipe_id=ri.recipe_id AND src.fulfilled)
    GROUP BY i.id,sl.id,li.id ORDER BY lower(i.name)"#,list.id,list.household_id,recipe,plan).fetch_all(pool).await
}

pub async fn include(
    pool: &PgPool,
    plan: Option<Uuid>,
    recipe: Option<Uuid>,
    ids: Vec<Uuid>,
) -> Result<(), sqlx::Error> {
    let list = active(pool).await?;
    let choices = preview(pool, plan, recipe).await?;
    let mut tx = pool.begin().await?;
    let chosen: Vec<_> = choices
        .iter()
        .filter(|c| ids.contains(&c.id))
        .map(|c| c.id)
        .collect();
    append(&mut tx, list.id, plan, recipe, &chosen).await?;
    tx.commit().await
}

pub async fn add_week(conn: &mut PgConnection, house: Uuid, plan: Uuid) -> Result<(), sqlx::Error> {
    add_needed(conn, house, plan, None).await
}

/// Follows a dinner change on a plan whose ingredients are already on the list. Anything
/// bought or added by hand stays.
pub async fn replace_dinner(
    conn: &mut PgConnection,
    plan: Uuid,
    old: Uuid,
    new: Uuid,
) -> Result<(), sqlx::Error> {
    let house = sqlx::query_scalar!(
        r#"SELECT household_id FROM meal_plan
           WHERE id = $1 AND EXISTS (SELECT 1 FROM shopping_source WHERE plan_id = $1)"#,
        plan
    )
    .fetch_optional(&mut *conn)
    .await?;
    let Some(house) = house else {
        return Ok(());
    };
    let dropped = sqlx::query_scalar!(
        r#"DELETE FROM shopping_source source USING shopping_list_item line
           WHERE line.id = source.line_id AND NOT line.is_purchased AND NOT source.fulfilled
             AND source.plan_id = $1 AND source.recipe_id = $2
             AND NOT EXISTS (
                 SELECT 1 FROM planned_meal WHERE meal_plan_id = $1 AND recipe_id = $2
             )
           RETURNING source.line_id"#,
        plan,
        old
    )
    .fetch_all(&mut *conn)
    .await?;
    sqlx::query_scalar!(
        r#"UPDATE shopping_list_item line SET is_cleared = true
           WHERE id = ANY($1) AND NOT added_by_hand
             AND NOT EXISTS (
                 SELECT 1 FROM shopping_source WHERE line_id = line.id AND NOT fulfilled
             )
           RETURNING id"#,
        &dropped
    )
    .fetch_all(&mut *conn)
    .await?;
    add_needed(conn, house, plan, Some(new)).await
}

/// Lists what the plan's dinners (or just `recipe`) need, leaving out optional and sleeping
/// ingredients.
async fn add_needed(
    conn: &mut PgConnection,
    house: Uuid,
    plan: Uuid,
    recipe: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    let list = for_household(conn, house).await?;
    let ids = sqlx::query_scalar!(
        r#"SELECT DISTINCT ri.ingredient_id
           FROM planned_meal pm JOIN recipe_ingredient ri ON ri.recipe_id = pm.recipe_id
           WHERE pm.meal_plan_id = $1 AND NOT ri.is_optional
             AND ($3::uuid IS NULL OR pm.recipe_id = $3)
             AND NOT EXISTS (
                 SELECT 1 FROM slept_ingredient
                 WHERE household_id = $2 AND ingredient_id = ri.ingredient_id
                   AND sleep_until >= CURRENT_DATE
             )"#,
        plan,
        house,
        recipe
    )
    .fetch_all(&mut *conn)
    .await?;
    // A tick left over from an earlier shop doesn't cover this plan, so clear it first.
    let earlier = sqlx::query_scalar!(
        r#"UPDATE shopping_list_item line SET is_cleared = true
           WHERE shopping_list_id = $1 AND ingredient_id = ANY($2)
             AND is_purchased AND NOT is_cleared
             AND NOT EXISTS (
                 SELECT 1 FROM shopping_source WHERE line_id = line.id AND plan_id = $3
             )
           RETURNING id"#,
        list.id,
        &ids,
        plan
    )
    .fetch_all(&mut *conn)
    .await?;
    sqlx::query_scalar!(
        "UPDATE shopping_source SET fulfilled = true WHERE line_id = ANY($1) RETURNING line_id",
        &earlier
    )
    .fetch_all(&mut *conn)
    .await?;
    append(conn, list.id, Some(plan), None, &ids).await
}

async fn append(
    conn: &mut PgConnection,
    list_id: Uuid,
    plan: Option<Uuid>,
    recipe: Option<Uuid>,
    chosen: &[Uuid],
) -> Result<(), sqlx::Error> {
    sqlx::query_scalar!("INSERT INTO shopping_list_item(shopping_list_id,ingredient_id,unit_id,wake_once)
      SELECT $1,id,unit_id,true FROM ingredient WHERE id=ANY($2) ORDER BY id
      ON CONFLICT ON CONSTRAINT uq_shopping_list_item DO UPDATE SET request_id=uuidv7(),wake_once=true,is_purchased=false,is_cleared=false,
      added_by_hand=shopping_list_item.added_by_hand AND NOT shopping_list_item.is_purchased,
      qty=CASE WHEN shopping_list_item.is_purchased THEN NULL ELSE shopping_list_item.qty END
      WHERE NOT shopping_list_item.is_purchased OR shopping_list_item.is_cleared
      RETURNING id",list_id,chosen).fetch_all(&mut *conn).await?;
    sqlx::query_scalar!("INSERT INTO shopping_source(line_id,plan_id,recipe_id,title,qty,unit_id)
      SELECT li.id,$2,r.id,r.title,ri.qty,i.unit_id FROM shopping_list_item li
      JOIN ingredient i ON i.id=li.ingredient_id JOIN recipe_ingredient ri ON ri.ingredient_id=i.id JOIN recipe r ON r.id=ri.recipe_id
      WHERE li.shopping_list_id=$1 AND li.ingredient_id=ANY($4) AND NOT li.is_purchased
      AND (r.id=$3 OR EXISTS(SELECT 1 FROM planned_meal pm WHERE pm.meal_plan_id=$2 AND pm.recipe_id=r.id AND NOT EXISTS(SELECT 1 FROM cook_log WHERE planned_meal_id=pm.id)))
      ON CONFLICT(line_id,plan_id,recipe_id) DO UPDATE SET qty=excluded.qty,title=excluded.title,unit_id=excluded.unit_id,fulfilled=false
      WHERE NOT shopping_source.fulfilled OR excluded.plan_id IS NULL RETURNING line_id",list_id,plan,recipe,chosen).fetch_all(conn).await?;
    Ok(())
}
