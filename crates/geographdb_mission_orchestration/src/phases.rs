use crate::{PhaseId, MissionId};
use anyhow::Result;
use serde::{Deserialize, Serialize};

// Type alias for task IDs - references task_distribution crate
pub type TaskId = String;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Phase {
    pub id: PhaseId,
    pub mission_id: MissionId,
    pub phase_type: PhaseType,
    pub status: PhaseStatus,
    pub tasks: Vec<TaskId>,
    pub start_time: Option<u64>,
    pub end_time: Option<u64>,
    pub failure_reason: Option<String>,
    pub skip_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum PhaseType {
    Survey,
    Recharge,
    Transit,
    DataAnalysis,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum PhaseStatus {
    Pending,
    InProgress,
    Completed,
    Failed,
    Skipped,
}

// PhaseTransition struct for future use in transition history tracking
// Currently not populated in phase lifecycle methods but available for audit trails
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhaseTransition {
    pub from: PhaseStatus,
    pub to: PhaseStatus,
    pub timestamp: u64,
    pub reason: String,
}

impl Phase {
    pub fn new(id: PhaseId, mission_id: MissionId, phase_type: PhaseType) -> Self {
        Phase {
            id,
            mission_id,
            phase_type,
            status: PhaseStatus::Pending,
            tasks: Vec::new(),
            start_time: None,
            end_time: None,
            failure_reason: None,
            skip_reason: None,
        }
    }

    pub fn start(&mut self) -> Result<()> {
        if self.status != PhaseStatus::Pending {
            anyhow::bail!("Phase not in pending state: {:?}", self.status);
        }

        self.status = PhaseStatus::InProgress;
        self.start_time = Some(std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs());

        Ok(())
    }

    pub fn complete(&mut self) -> Result<()> {
        if self.status != PhaseStatus::InProgress {
            anyhow::bail!("Phase not in progress: {:?}", self.status);
        }

        self.status = PhaseStatus::Completed;
        self.end_time = Some(std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs());

        Ok(())
    }

    pub fn fail(&mut self, reason: String) -> Result<()> {
        if self.status != PhaseStatus::InProgress {
            anyhow::bail!("Phase not in progress: {:?}", self.status);
        }

        self.status = PhaseStatus::Failed;
        self.failure_reason = Some(reason);
        self.end_time = Some(std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs());

        Ok(())
    }

    pub fn skip(&mut self, reason: String) -> Result<()> {
        if self.status != PhaseStatus::Pending {
            anyhow::bail!("Phase not pending: {:?}", self.status);
        }

        self.status = PhaseStatus::Skipped;
        self.skip_reason = Some(reason);
        self.end_time = Some(std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs());

        Ok(())
    }

    pub fn add_task(&mut self, task_id: TaskId) {
        self.tasks.push(task_id);
    }

    pub fn get_duration(&self) -> Option<std::time::Duration> {
        match (self.start_time, self.end_time) {
            (Some(start), Some(end)) => {
                Some(std::time::Duration::from_secs(end - start))
            },
            (Some(start), None) => {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_secs();
                Some(std::time::Duration::from_secs(now - start))
            },
            _ => None,
        }
    }

    pub fn is_complete(&self) -> bool {
        self.status == PhaseStatus::Completed
    }

    pub fn is_failed(&self) -> bool {
        self.status == PhaseStatus::Failed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_phase_creation() {
        let phase = Phase::new(
            "phase_1".to_string(),
            "mission_1".to_string(),
            PhaseType::Survey,
        );

        assert_eq!(phase.id, "phase_1");
        assert_eq!(phase.mission_id, "mission_1");
        assert_eq!(phase.phase_type, PhaseType::Survey);
        assert_eq!(phase.status, PhaseStatus::Pending);
        assert!(phase.tasks.is_empty());
        assert!(phase.start_time.is_none());
        assert!(phase.end_time.is_none());
    }

    #[test]
    fn test_phase_lifecycle() {
        let mut phase = Phase::new(
            "phase_1".to_string(),
            "mission_1".to_string(),
            PhaseType::Recharge,
        );

        // Start phase
        phase.start().unwrap();
        assert_eq!(phase.status, PhaseStatus::InProgress);
        assert!(phase.start_time.is_some());

        // Complete phase
        phase.complete().unwrap();
        assert_eq!(phase.status, PhaseStatus::Completed);
        assert!(phase.end_time.is_some());
    }

    #[test]
    fn test_phase_failure() {
        let mut phase = Phase::new(
            "phase_1".to_string(),
            "mission_1".to_string(),
            PhaseType::Transit,
        );

        phase.start().unwrap();
        phase.fail("Battery low".to_string()).unwrap();

        assert_eq!(phase.status, PhaseStatus::Failed);
        assert_eq!(phase.failure_reason, Some("Battery low".to_string()));
        assert!(phase.end_time.is_some());
    }

    #[test]
    fn test_phase_skip() {
        let mut phase = Phase::new(
            "phase_1".to_string(),
            "mission_1".to_string(),
            PhaseType::DataAnalysis,
        );

        phase.skip("Not needed".to_string()).unwrap();
        assert_eq!(phase.status, PhaseStatus::Skipped);
        assert_eq!(phase.skip_reason, Some("Not needed".to_string()));
        assert!(phase.end_time.is_some());
    }

    #[test]
    fn test_task_management() {
        let mut phase = Phase::new(
            "phase_1".to_string(),
            "mission_1".to_string(),
            PhaseType::Survey,
        );

        phase.add_task("task_1".to_string());
        phase.add_task("task_2".to_string());

        assert_eq!(phase.tasks.len(), 2);
        assert!(phase.tasks.contains(&"task_1".to_string()));
    }

    #[test]
    fn test_duration_calculation() {
        let mut phase = Phase::new(
            "phase_1".to_string(),
            "mission_1".to_string(),
            PhaseType::Survey,
        );

        // No duration before start
        assert!(phase.get_duration().is_none());

        // Duration while in progress
        phase.start().unwrap();
        let duration = phase.get_duration();
        assert!(duration.is_some());
        assert!(duration.unwrap().as_secs() >= 0);

        // Duration after completion
        phase.complete().unwrap();
        let duration = phase.get_duration();
        assert!(duration.is_some());
    }

    #[test]
    fn test_convenience_methods() {
        let mut phase = Phase::new(
            "phase_1".to_string(),
            "mission_1".to_string(),
            PhaseType::Survey,
        );

        // Initially not complete or failed
        assert!(!phase.is_complete());
        assert!(!phase.is_failed());

        // After completion
        phase.start().unwrap();
        phase.complete().unwrap();
        assert!(phase.is_complete());
        assert!(!phase.is_failed());
    }
}
