use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A note on the app, waiting to be dealt with.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct Feedback {
    pub id: Uuid,
    pub note: String,
    pub created_at: time::OffsetDateTime,
}
