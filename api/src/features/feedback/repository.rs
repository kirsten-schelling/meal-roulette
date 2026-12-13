use crate::features::household;
use domain::feedback::Feedback;
use sqlx::PgPool;
use uuid::Uuid;

/// The household's notes, newest first.
pub async fn list(pool: &PgPool) -> Result<Vec<Feedback>, sqlx::Error> {
    let household_id = household::repository::default_household(pool).await?.id;
    sqlx::query_as!(
        Feedback,
        r#"
        SELECT id, note, created_at
        FROM feedback
        WHERE household_id = $1
        ORDER BY created_at DESC, id DESC
        "#,
        household_id,
    )
    .fetch_all(pool)
    .await
}

pub async fn create(pool: &PgPool, note: &str) -> Result<Feedback, sqlx::Error> {
    let household_id = household::repository::default_household(pool).await?.id;
    sqlx::query_as!(
        Feedback,
        r#"
        INSERT INTO feedback (household_id, note)
        VALUES ($1, $2)
        RETURNING id, note, created_at
        "#,
        household_id,
        note.trim(),
    )
    .fetch_one(pool)
    .await
}

pub async fn delete(pool: &PgPool, id: Uuid) -> Result<Feedback, sqlx::Error> {
    sqlx::query_as!(
        Feedback,
        r#"
        DELETE FROM feedback
        WHERE id = $1
        RETURNING id, note, created_at
        "#,
        id,
    )
    .fetch_one(pool)
    .await
}
