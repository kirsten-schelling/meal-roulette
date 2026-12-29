use domain::shopping_item::ShoppingItem;
use sqlx::PgPool;
use uuid::Uuid;

/// Every item, by name.
pub async fn list(pool: &PgPool) -> Result<Vec<ShoppingItem>, sqlx::Error> {
    sqlx::query_as!(
        ShoppingItem,
        r#"
        SELECT id, name, shopping_category_id, ingredient_id
        FROM shopping_item
        ORDER BY lower(name)
        "#,
    )
    .fetch_all(pool)
    .await
}

pub async fn create(
    pool: &PgPool,
    name: &str,
    shopping_category_id: Option<Uuid>,
) -> Result<ShoppingItem, sqlx::Error> {
    sqlx::query_as!(
        ShoppingItem,
        r#"
        INSERT INTO shopping_item (name, shopping_category_id)
        VALUES (btrim($1), $2)
        RETURNING id, name, shopping_category_id, ingredient_id
        "#,
        name,
        shopping_category_id,
    )
    .fetch_one(pool)
    .await
}

pub async fn update(
    pool: &PgPool,
    id: Uuid,
    name: &str,
    shopping_category_id: Option<Uuid>,
) -> Result<ShoppingItem, sqlx::Error> {
    sqlx::query_as!(
        ShoppingItem,
        r#"
        UPDATE shopping_item
        SET name = btrim($2), shopping_category_id = $3
        WHERE id = $1
        RETURNING id, name, shopping_category_id, ingredient_id
        "#,
        id,
        name,
        shopping_category_id,
    )
    .fetch_one(pool)
    .await
}

/// Delete an item. Any shopping list lines for it go with it.
pub async fn delete(pool: &PgPool, id: Uuid) -> Result<ShoppingItem, sqlx::Error> {
    sqlx::query_as!(
        ShoppingItem,
        r#"
        DELETE FROM shopping_item
        WHERE id = $1
        RETURNING id, name, shopping_category_id, ingredient_id
        "#,
        id,
    )
    .fetch_one(pool)
    .await
}
pub async fn promote(
    pool: &PgPool,
    id: Uuid,
    existing: Option<Uuid>,
) -> Result<domain::ingredient::Ingredient, sqlx::Error> {
    use crate::features::ingredient::repository;
    let mut tx = pool.begin().await?;
    let item=sqlx::query_as!(ShoppingItem,"SELECT id,name,shopping_category_id,ingredient_id FROM shopping_item WHERE id=$1 FOR UPDATE",id).fetch_one(&mut *tx).await?;
    let ingredient_id = match item.ingredient_id.or(existing) {
        Some(i) => i,
        None => {
            repository::create(
                &mut *tx,
                domain::ingredient::InsertIngredient {
                    household_id: None,
                    name: item.name,
                    unit_id: None,
                    purchase_size: None,
                    shopping_category_id: item.shopping_category_id,
                },
            )
            .await?
            .id
        }
    };
    sqlx::query_scalar!(
        "UPDATE shopping_item SET ingredient_id=$2 WHERE id=$1 RETURNING id",
        id,
        ingredient_id
    )
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query_scalar!("UPDATE shopping_list_item line SET ingredient_id=$2,shopping_item_id=NULL,unit_id=i.unit_id
    FROM shopping_list l, ingredient i WHERE l.id=line.shopping_list_id AND l.is_current AND i.id=$2 AND line.shopping_item_id=$1
    AND line.id=(SELECT id FROM shopping_list_item WHERE shopping_list_id=l.id AND shopping_item_id=$1 AND NOT is_cleared ORDER BY is_purchased,created_at LIMIT 1)
    AND NOT EXISTS(SELECT 1 FROM shopping_list_item WHERE shopping_list_id=l.id AND ingredient_id=$2) RETURNING line.id",id,ingredient_id).fetch_all(&mut *tx).await?;
    tx.commit().await?;
    repository::get(pool, ingredient_id).await
}
