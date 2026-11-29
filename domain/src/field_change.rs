use serde::{Deserialize, Serialize};

/// One field of a bulk edit: left as each row has it, or set on all of them.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub enum FieldChange<T> {
    Keep,
    Set(T),
}
