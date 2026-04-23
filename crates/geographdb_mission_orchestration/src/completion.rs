use crate::{MissionId, PhaseId};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum CompletionCriterion {
    CoverageThreshold {
        target_percentage: f32,
        current_percentage: f32,
    },
    TimeBudget {
        max_duration: Duration,
        elapsed: Duration,
    },
    DiscoveryRate {
        min_landmarks_per_hour: f32,
        current_rate: f32,
    },
    PhaseCompletion {
        required_phases: Vec<PhaseId>,
        completed_phases: Vec<PhaseId>,
    },
    AllPhasesComplete,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompletionTracker {
    pub mission_id: MissionId,
    pub criteria: Vec<CompletionCriterion>,
    pub start_time: Option<u64>,
    pub end_time: Option<u64>,
    pub completed: bool,
}

impl CompletionTracker {
    pub fn new(mission_id: MissionId) -> Self {
        CompletionTracker {
            mission_id,
            criteria: Vec::new(),
            start_time: None,
            end_time: None,
            completed: false,
        }
    }

    pub fn add_criterion(&mut self, criterion: CompletionCriterion) {
        self.criteria.push(criterion);
    }

    pub fn start_tracking(&mut self) -> Result<()> {
        if self.start_time.is_some() {
            anyhow::bail!("Already tracking");
        }

        self.start_time = Some(std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs());

        Ok(())
    }

    pub fn check_completion(&self) -> bool {
        if self.criteria.is_empty() {
            return false;
        }

        self.criteria.iter().all(|c| self.is_criterion_met(c))
    }

    pub fn is_criterion_met(&self, criterion: &CompletionCriterion) -> bool {
        match criterion {
            CompletionCriterion::CoverageThreshold { target_percentage, current_percentage } => {
                current_percentage >= target_percentage
            },
            CompletionCriterion::TimeBudget { max_duration, elapsed } => {
                elapsed >= max_duration
            },
            CompletionCriterion::DiscoveryRate { min_landmarks_per_hour, current_rate } => {
                current_rate >= min_landmarks_per_hour
            },
            CompletionCriterion::PhaseCompletion { required_phases, completed_phases } => {
                required_phases.iter().all(|p| completed_phases.contains(p))
            },
            CompletionCriterion::AllPhasesComplete => {
                // This is evaluated externally based on actual phase status
                false
            },
        }
    }

    pub fn get_completion_percentage(&self) -> f32 {
        if self.criteria.is_empty() {
            return 0.0;
        }

        let met_count = self.criteria.iter()
            .filter(|c| self.is_criterion_met(c))
            .count();

        (met_count as f32 / self.criteria.len() as f32) * 100.0
    }

    pub fn mark_complete(&mut self) -> Result<()> {
        if self.completed {
            anyhow::bail!("Already completed");
        }

        if !self.check_completion() {
            anyhow::bail!("Completion criteria not met");
        }

        self.completed = true;
        self.end_time = Some(std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs());

        Ok(())
    }

    pub fn get_duration(&self) -> Option<Duration> {
        match (self.start_time, self.end_time) {
            (Some(start), Some(end)) => {
                Some(Duration::from_secs(end - start))
            },
            (Some(start), None) => {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_secs();
                Some(Duration::from_secs(now - start))
            },
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tracker_creation() {
        let tracker = CompletionTracker::new("mission_1".to_string());

        assert_eq!(tracker.mission_id, "mission_1");
        assert!(tracker.criteria.is_empty());
        assert!(tracker.start_time.is_none());
        assert!(!tracker.completed);
    }

    #[test]
    fn test_criterion_management() {
        let mut tracker = CompletionTracker::new("mission_1".to_string());

        tracker.add_criterion(CompletionCriterion::CoverageThreshold {
            target_percentage: 95.0,
            current_percentage: 80.0,
        });

        assert_eq!(tracker.criteria.len(), 1);
    }

    #[test]
    fn test_coverage_threshold() {
        let mut tracker = CompletionTracker::new("mission_1".to_string());

        tracker.add_criterion(CompletionCriterion::CoverageThreshold {
            target_percentage: 95.0,
            current_percentage: 80.0,
        });

        assert!(!tracker.check_completion());

        tracker.criteria[0] = CompletionCriterion::CoverageThreshold {
            target_percentage: 95.0,
            current_percentage: 97.0,
        };

        assert!(tracker.check_completion());
    }

    #[test]
    fn test_phase_completion() {
        let mut tracker = CompletionTracker::new("mission_1".to_string());

        tracker.add_criterion(CompletionCriterion::PhaseCompletion {
            required_phases: vec!["phase_1".to_string(), "phase_2".to_string()],
            completed_phases: vec!["phase_1".to_string()],
        });

        assert!(!tracker.check_completion());

        tracker.criteria[0] = CompletionCriterion::PhaseCompletion {
            required_phases: vec!["phase_1".to_string(), "phase_2".to_string()],
            completed_phases: vec!["phase_1".to_string(), "phase_2".to_string()],
        };

        assert!(tracker.check_completion());
    }

    #[test]
    fn test_completion_percentage() {
        let mut tracker = CompletionTracker::new("mission_1".to_string());

        tracker.add_criterion(CompletionCriterion::CoverageThreshold {
            target_percentage: 95.0,
            current_percentage: 97.0,
        });

        tracker.add_criterion(CompletionCriterion::TimeBudget {
            max_duration: Duration::from_secs(3600),
            elapsed: Duration::from_secs(1800),
        });

        let percentage = tracker.get_completion_percentage();
        assert_eq!(percentage, 50.0); // 1 of 2 criteria met
    }

    #[test]
    fn test_mark_complete() {
        let mut tracker = CompletionTracker::new("mission_1".to_string());

        tracker.add_criterion(CompletionCriterion::CoverageThreshold {
            target_percentage: 95.0,
            current_percentage: 97.0,
        });

        tracker.start_tracking().unwrap();
        tracker.mark_complete().unwrap();

        assert!(tracker.completed);
        assert!(tracker.end_time.is_some());
    }
}
