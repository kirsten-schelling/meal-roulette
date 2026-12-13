use dioxus::prelude::*;
use domain::feedback::Feedback;
use uuid::Uuid;

#[server]
pub async fn get_feedback() -> Result<Vec<Feedback>, ServerFnError> {
    use crate::server::{app_state, server_fn_error};
    use api::features::feedback::repository;

    let state = app_state()?;
    repository::list(&state.db).await.map_err(server_fn_error)
}

#[server]
pub async fn add_feedback(note: String) -> Result<Feedback, ServerFnError> {
    use crate::server::{app_state, server_fn_error};
    use api::features::feedback::repository;

    let state = app_state()?;
    repository::create(&state.db, &note)
        .await
        .map_err(server_fn_error)
}

#[server]
pub async fn delete_feedback(id: Uuid) -> Result<Feedback, ServerFnError> {
    use crate::server::{app_state, server_fn_error};
    use api::features::feedback::repository;

    let state = app_state()?;
    repository::delete(&state.db, id)
        .await
        .map_err(server_fn_error)
}
