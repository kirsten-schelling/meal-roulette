use crate::server::api::feedback::get_feedback;
use dioxus::prelude::*;
use domain::feedback::Feedback;

pub use crate::server::api::feedback::{add_feedback, delete_feedback};

pub fn use_get_feedback() -> Resource<Result<Vec<Feedback>, ServerFnError>> {
    use_resource(move || async move { get_feedback().await })
}
