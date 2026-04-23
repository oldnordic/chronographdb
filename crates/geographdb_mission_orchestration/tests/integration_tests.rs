use geographdb_mission_orchestration::{
    Mission, MissionSpec, MissionGoal, MissionConstraints, MissionDecomposer,
    CompletionTracker, CompletionCriterion, Phase, PhaseType, MissionEventType,
    SpatialZone, SurveyResolution, TaskGranularity,
};
use geographdb_mission_orchestration::mission::TaskPriority;
use std::time::Duration;

fn create_test_spec(mission_id: &str) -> MissionSpec {
    MissionSpec {
        id: mission_id.to_string(),
        goal: MissionGoal::Survey {
            resolution: SurveyResolution::Coarse,
            coverage_threshold: 0.9,
        },
        area: SpatialZone::Region {
            min_x: 0.0, min_y: 0.0, min_z: 0.0,
            max_x: 1000.0, max_y: 100.0, max_z: 1000.0,
        },
        priorities: vec![TaskPriority::Medium],
        constraints: MissionConstraints {
            max_duration: Some(Duration::from_secs(7200)),
            battery_threshold: 0.4,
            weather_window: None,
        },
    }
}

#[tokio::test]
async fn test_end_to_end_mission_execution() {
    let spec = create_test_spec("mission_1");

    // Create mission
    let mut mission = Mission::new(spec);

    // Initially in planned state
    assert_eq!(mission.state, geographdb_mission_orchestration::MissionState::Planned);

    // Start mission
    mission.start().unwrap();
    assert_eq!(mission.state, geographdb_mission_orchestration::MissionState::InProgress);

    // Add a phase
    let phase = Phase::new("phase_1".to_string(), "mission_1".to_string(), PhaseType::Survey);
    mission.add_phase(phase).unwrap();

    // Advance to phase
    mission.advance_to_phase(&"phase_1".to_string()).unwrap();
    assert_eq!(mission.get_current_phase().unwrap().id, "phase_1");

    // Check progress
    let progress = mission.get_progress();
    assert_eq!(progress.total_phases, 1);
    assert_eq!(progress.completed_phases, 0);

    // Pause and resume
    mission.pause().unwrap();
    assert_eq!(mission.state, geographdb_mission_orchestration::MissionState::Paused);

    mission.resume().unwrap();
    assert_eq!(mission.state, geographdb_mission_orchestration::MissionState::InProgress);

    // Log events
    mission.log_event(MissionEventType::PhaseStarted, "Phase 1 started".to_string());
    assert!(!mission.events.is_empty());

    // Complete mission (manually set state for testing)
    mission.state = geographdb_mission_orchestration::MissionState::Completed;
    assert!(mission.is_complete());
}

#[test]
fn test_completion_tracking() {
    let spec = create_test_spec("mission_2");
    let _mission = Mission::new(spec);

    // Create completion tracker
    let mut tracker = CompletionTracker::new("mission_2".to_string());

    // Add coverage criterion
    tracker.add_criterion(CompletionCriterion::CoverageThreshold {
        target_percentage: 0.5,
        current_percentage: 0.0,
    });

    // Start tracking
    tracker.start_tracking().unwrap();

    // Initially not complete
    assert!(!tracker.check_completion());

    // Update coverage
    tracker.criteria[0] = CompletionCriterion::CoverageThreshold {
        target_percentage: 0.5,
        current_percentage: 0.6,
    };

    // Now should be complete
    assert!(tracker.check_completion());

    // Mark as complete
    tracker.mark_complete().unwrap();
    assert!(tracker.completed);
}

#[test]
fn test_task_decomposition() {
    let spec = create_test_spec("mission_3");
    let mission = Mission::new(spec);

    // Create decomposer with coarse granularity
    let decomposer = MissionDecomposer::new(
        "mission_3".to_string(),
        TaskGranularity::Coarse { spacing: 500.0 }
    );

    // Decompose mission
    let tasks = decomposer.decompose(&mission).unwrap();

    // Should have multiple tasks for the large region
    assert!(!tasks.is_empty());
    assert!(tasks.len() >= 4);

    // Check first task
    let first_task = &tasks[0];
    assert!(!first_task.id.is_empty());
    assert!(first_task.phase.contains("mission_3"));
}

#[test]
fn test_phase_management() {
    let spec = create_test_spec("mission_4");
    let mut mission = Mission::new(spec);

    // Add multiple phases
    let phases = vec![
        Phase::new("phase_1".to_string(), "mission_4".to_string(), PhaseType::Survey),
        Phase::new("phase_2".to_string(), "mission_4".to_string(), PhaseType::Recharge),
        Phase::new("phase_3".to_string(), "mission_4".to_string(), PhaseType::Survey),
    ];

    for phase in phases {
        mission.add_phase(phase).unwrap();
    }

    // Start first phase
    mission.advance_to_phase(&"phase_1".to_string()).unwrap();
    let current = mission.get_current_phase().unwrap();
    assert_eq!(current.id, "phase_1");
    assert_eq!(current.phase_type, PhaseType::Survey);

    // Get progress
    let progress = mission.get_progress();
    assert_eq!(progress.total_phases, 3);
    assert!(progress.current_phase_index.is_some());

    // Advance through phases
    let mut phase1 = mission.phases.get(&"phase_1".to_string()).unwrap().clone();
    phase1.start().unwrap();
    phase1.complete().unwrap();
    mission.phases.insert("phase_1".to_string(), phase1);

    mission.advance_to_phase(&"phase_2".to_string()).unwrap();
    let current = mission.get_current_phase().unwrap();
    assert_eq!(current.id, "phase_2");
    assert_eq!(current.phase_type, PhaseType::Recharge);
}

#[test]
fn test_mission_abort() {
    let spec = create_test_spec("mission_5");
    let mut mission = Mission::new(spec);

    // Start mission
    mission.start().unwrap();
    assert_eq!(mission.state, geographdb_mission_orchestration::MissionState::InProgress);

    // Add phase
    let phase = Phase::new("phase_1".to_string(), "mission_5".to_string(), PhaseType::Survey);
    mission.add_phase(phase).unwrap();

    // Abort mission
    mission.abort().unwrap();
    assert_eq!(mission.state, geographdb_mission_orchestration::MissionState::Aborted);
    assert!(!mission.is_complete());

    // Check event was logged
    assert!(mission.events.iter().any(|e| e.event_type == MissionEventType::Aborted));
}

#[test]
fn test_decomposition_granularity() {
    let spec = create_test_spec("mission_6");

    // Test coarse granularity
    let coarse_decomposer = MissionDecomposer::new(
        "mission_6".to_string(),
        TaskGranularity::Coarse { spacing: 500.0 }
    );
    let mission = Mission::new(spec.clone());
    let coarse_tasks = coarse_decomposer.decompose(&mission).unwrap();

    // Test medium granularity
    let medium_decomposer = MissionDecomposer::new(
        "mission_6".to_string(),
        TaskGranularity::Medium { chunk_size: 64.0 }
    );
    let medium_tasks = medium_decomposer.decompose(&mission).unwrap();

    // Both should produce tasks, potentially different counts depending on algorithm
    assert!(!coarse_tasks.is_empty());
    assert!(!medium_tasks.is_empty());
}

#[test]
fn test_completion_criteria() {
    let spec = create_test_spec("mission_7");
    let _mission = Mission::new(spec);

    let mut tracker = CompletionTracker::new("mission_7".to_string());

    // Add multiple criteria
    tracker.add_criterion(CompletionCriterion::CoverageThreshold {
        target_percentage: 0.8,
        current_percentage: 0.0,
    });

    tracker.add_criterion(CompletionCriterion::TimeBudget {
        max_duration: Duration::from_secs(3600),
        elapsed: Duration::from_secs(0),
    });

    tracker.start_tracking().unwrap();

    // Initially not met
    assert!(!tracker.check_completion());

    // Update coverage to meet threshold
    tracker.criteria[0] = CompletionCriterion::CoverageThreshold {
        target_percentage: 0.8,
        current_percentage: 0.9,
    };

    // Time budget still not met, so overall not complete
    assert!(!tracker.check_completion());

    // Update time to be at or over budget (mission considered complete when time is used up)
    tracker.criteria[1] = CompletionCriterion::TimeBudget {
        max_duration: Duration::from_secs(3600),
        elapsed: Duration::from_secs(3600),
    };

    // Now both criteria met
    assert!(tracker.check_completion());
}

#[tokio::test]
async fn test_mission_events() {
    let spec = create_test_spec("mission_8");
    let mut mission = Mission::new(spec);

    // Start mission
    mission.start().unwrap();

    // Log multiple events
    mission.log_event(MissionEventType::PhaseStarted, "Survey started".to_string());
    mission.log_event(MissionEventType::PhaseCompleted, "Survey completed".to_string());
    mission.log_event(
        MissionEventType::Error("Sensor failure".to_string()),
        "Recovering from sensor failure".to_string()
    );

    // Check events were logged
    assert_eq!(mission.events.len(), 5); // Created + Started + 3 custom

    // Verify event types
    let event_types: Vec<_> = mission.events.iter().map(|e| &e.event_type).collect();
    assert!(event_types.contains(&&MissionEventType::Created));
    assert!(event_types.contains(&&MissionEventType::Started));
    assert!(event_types.contains(&&MissionEventType::PhaseStarted));
    assert!(event_types.iter().any(|e| matches!(e, MissionEventType::Error(_))));
}
