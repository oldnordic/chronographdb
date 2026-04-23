// Module declarations - modules implemented in Tasks 8-11
pub mod mission;
pub mod phases;
pub mod completion;
pub mod decomposition;

// Re-exports will be added in Tasks 8-11 when modules are implemented
pub use mission::{Mission, MissionSpec, MissionState, MissionGoal, MissionConstraints, MissionProgress, MissionEvent, MissionEventType, SpatialZone, SurveyResolution};
pub use phases::{Phase, PhaseType, PhaseStatus, PhaseTransition, TaskId};
pub use completion::{CompletionTracker, CompletionCriterion};
pub use decomposition::{MissionDecomposer, TaskGranularity, DecomposedTask, DecomposedTaskType, TaskPriority};

// Type aliases
pub type MissionId = String;
pub type PhaseId = String;
