// Placeholder for phases module - implemented in Task 9
// Stub types to allow mission module to compile

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Phase {
    pub id: String,
    pub phase_type: PhaseType,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum PhaseType {
    Survey,
    Recharge,
    Transit,
    Completed,
}
