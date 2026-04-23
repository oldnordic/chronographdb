use geographdb_resource_coordination::{
    ResourceCoordinator, DroneResources,
    RechargeCoordinator, ChargingStation, ChargingSurface, StationAvailability,
    RechargeUrgency,
};
use geographdb_task_distribution::{Task, TaskType, Granularity, Priority, SpatialZone, TaskRequirements};
use glam::Vec3;

fn create_test_task(task_id: &str) -> Task {
    Task {
        id: task_id.to_string(),
        task_type: TaskType::Survey { resolution: 10.0 },
        zone: SpatialZone::Sphere {
            center: Vec3::new(100.0, 0.0, 100.0),
            radius: 50.0,
        },
        priority: Priority::Medium,
        deadline: None,
        phase: "phase_1".to_string(),
        granularity: Granularity::Coarse,
        requirements: TaskRequirements {
            min_battery: 0.4,
            min_confidence: 0.7,
            required_sensors: vec![],
        },
    }
}

#[tokio::test]
async fn test_battery_triggered_recharge() {
    let mut coordinator = ResourceCoordinator::new();

    // Add drone with critical battery
    let resources = DroneResources {
        drone_id: "drone_1".to_string(),
        battery_level: 0.15,
        position: Vec3::new(0.0, 0.0, 0.0),
        available_bandwidth: 10.0,
        current_task: Some("task_1".to_string()),
    };

    coordinator.update_resources("drone_1".to_string(), resources).await;

    // Check battery state through resource coordinator
    let drone_resources = coordinator.get_resources(&"drone_1".to_string()).unwrap();
    assert_eq!(drone_resources.battery_level, 0.15);

    // Allocate recharge task
    let mut recharge_coordinator = RechargeCoordinator::new();

    let station = ChargingStation {
        id: "station_1".to_string(),
        position: Vec3::new(100.0, 0.0, 0.0),
        charging_surfaces: vec![ChargingSurface {
            id: "surface_1".to_string(),
            position: Vec3::new(100.0, 0.0, 0.0),
            normal: Vec3::new(0.0, 1.0, 0.0),
            dimensions: (2.0, 2.0),
            solar_efficiency: 0.8,
            is_occupied: false,
        }],
        capacity: 4,
        current_usage: 0,
        availability: StationAvailability::Available,
    };

    recharge_coordinator.add_station(station);

    let recharge_task = recharge_coordinator
        .allocate_recharge_task(
            &"drone_1".to_string(),
            Vec3::new(0.0, 0.0, 0.0),
            RechargeUrgency::Critical,
        )
        .await
        .unwrap();

    assert!(matches!(recharge_task.task_type, TaskType::Recharge { .. }));
    assert_eq!(recharge_task.priority, Priority::High);
}

#[tokio::test]
async fn test_resource_aware_task_allocation() {
    let mut coordinator = ResourceCoordinator::new();

    // Add multiple drones with different resource levels
    let drones = vec![
        DroneResources {
            drone_id: "drone_low".to_string(),
            battery_level: 0.3,
            position: Vec3::new(50.0, 0.0, 50.0),
            available_bandwidth: 10.0,
            current_task: None,
        },
        DroneResources {
            drone_id: "drone_high".to_string(),
            battery_level: 0.9,
            position: Vec3::new(100.0, 0.0, 100.0),
            available_bandwidth: 10.0,
            current_task: None,
        },
    ];

    for drone in &drones {
        coordinator.update_resources(drone.drone_id.clone(), drone.clone()).await;
    }

    let task = create_test_task("task_1");

    // Low battery drone should not be able to accept task
    assert!(!coordinator.can_accept_task(&"drone_low".to_string(), &task));

    // High battery drone should be able to accept task
    assert!(coordinator.can_accept_task(&"drone_high".to_string(), &task));
}

#[tokio::test]
async fn test_battery_monitoring_integration() {
    let mut coordinator = ResourceCoordinator::new();

    // Add drone with varying battery levels
    let levels = vec![0.1, 0.25, 0.5, 0.8];

    for (i, level) in levels.iter().enumerate() {
        let resources = DroneResources {
            drone_id: format!("drone_{}", i),
            battery_level: *level,
            position: Vec3::new(0.0, 0.0, 0.0),
            available_bandwidth: 10.0,
            current_task: None,
        };

        coordinator.update_resources(format!("drone_{}", i), resources).await;
    }

    // Check that all drones are tracked
    assert_eq!(coordinator.all_drone_ids().len(), 4);
}

#[tokio::test]
async fn test_bandwidth_management() {
    let mut coordinator = ResourceCoordinator::new();

    // Add drone with bandwidth constraints
    let resources = DroneResources {
        drone_id: "drone_1".to_string(),
        battery_level: 0.8,
        position: Vec3::new(0.0, 0.0, 0.0),
        available_bandwidth: 5.0,  // 5 Mbps available
        current_task: None,
    };

    coordinator.update_resources("drone_1".to_string(), resources).await;

    let drone = coordinator.get_resources(&"drone_1".to_string()).unwrap();
    assert_eq!(drone.available_bandwidth, 5.0);
}

#[tokio::test]
async fn test_recharge_station_selection() {
    let mut recharge_coordinator = RechargeCoordinator::new();

    // Add multiple stations
    let stations = vec![
        ChargingStation {
            id: "station_1".to_string(),
            position: Vec3::new(100.0, 0.0, 0.0),
            charging_surfaces: vec![ChargingSurface {
                id: "surface_1".to_string(),
                position: Vec3::new(100.0, 0.0, 0.0),
                normal: Vec3::new(0.0, 1.0, 0.0),
                dimensions: (2.0, 2.0),
                solar_efficiency: 0.8,
                is_occupied: false,
            }],
            capacity: 4,
            current_usage: 3,  // Almost full
            availability: StationAvailability::Available,
        },
        ChargingStation {
            id: "station_2".to_string(),
            position: Vec3::new(200.0, 0.0, 0.0),
            charging_surfaces: vec![ChargingSurface {
                id: "surface_2".to_string(),
                position: Vec3::new(200.0, 0.0, 0.0),
                normal: Vec3::new(0.0, 1.0, 0.0),
                dimensions: (2.0, 2.0),
                solar_efficiency: 0.9,  // Higher efficiency
                is_occupied: false,
            }],
            capacity: 4,
            current_usage: 0,  // Empty
            availability: StationAvailability::Available,
        },
    ];

    for station in stations {
        recharge_coordinator.add_station(station);
    }

    // Drone at origin should prefer closer station even with higher efficiency
    let task = recharge_coordinator
        .allocate_recharge_task(
            &"drone_1".to_string(),
            Vec3::new(0.0, 0.0, 0.0),
            RechargeUrgency::Critical,
        )
        .await
        .unwrap();

    // Should select station_1 (closer) despite being almost full
    assert!(task.zone == SpatialZone::Point { center: Vec3::new(100.0, 0.0, 0.0) });
}

#[tokio::test]
async fn test_concurrent_resource_tracking() {
    let mut coordinator = ResourceCoordinator::new();

    // Simulate multiple drones updating resources concurrently
    let drone_ids = vec!["drone_1", "drone_2", "drone_3", "drone_4", "drone_5"];

    for (i, drone_id) in drone_ids.iter().enumerate() {
        let resources = DroneResources {
            drone_id: drone_id.to_string(),
            battery_level: 0.5 + (i as f32 * 0.1),
            position: Vec3::new(i as f32 * 10.0, 0.0, i as f32 * 10.0),
            available_bandwidth: 10.0,
            current_task: None,
        };

        coordinator.update_resources(drone_id.to_string(), resources).await;
    }

    // All drones should be tracked
    assert_eq!(coordinator.all_drone_ids().len(), 5);

    // Verify each drone's resources
    for drone_id in &drone_ids {
        assert!(coordinator.get_resources(&drone_id.to_string()).is_some());
    }
}

#[tokio::test]
async fn test_task_rejection_due_to_low_battery() {
    let mut coordinator = ResourceCoordinator::new();

    // Add drone with critically low battery
    let resources = DroneResources {
        drone_id: "drone_1".to_string(),
        battery_level: 0.2,
        position: Vec3::new(0.0, 0.0, 0.0),
        available_bandwidth: 10.0,
        current_task: None,
    };

    coordinator.update_resources("drone_1".to_string(), resources).await;

    // Create task with high battery requirement
    let task = Task {
        id: "task_1".to_string(),
        task_type: TaskType::Survey { resolution: 10.0 },
        zone: SpatialZone::Sphere {
            center: Vec3::new(100.0, 0.0, 0.0),
            radius: 50.0,
        },
        priority: Priority::High,
        deadline: None,
        phase: "phase_1".to_string(),
        granularity: Granularity::Coarse,
        requirements: TaskRequirements {
            min_battery: 0.5,  // Requires 50% battery
            min_confidence: 0.7,
            required_sensors: vec![],
        },
    };

    // Drone should not be able to accept task
    assert!(!coordinator.can_accept_task(&"drone_1".to_string(), &task));
}

#[tokio::test]
async fn test_task_rejection_due_to_existing_task() {
    let mut coordinator = ResourceCoordinator::new();

    // Add drone with existing task
    let resources = DroneResources {
        drone_id: "drone_1".to_string(),
        battery_level: 0.9,
        position: Vec3::new(0.0, 0.0, 0.0),
        available_bandwidth: 10.0,
        current_task: Some("existing_task".to_string()),
    };

    coordinator.update_resources("drone_1".to_string(), resources).await;

    let task = create_test_task("new_task");

    // Drone should not be able to accept new task
    assert!(!coordinator.can_accept_task(&"drone_1".to_string(), &task));
}

#[tokio::test]
async fn test_recharge_urgency_levels() {
    let mut recharge_coordinator = RechargeCoordinator::new();

    let station = ChargingStation {
        id: "station_1".to_string(),
        position: Vec3::new(100.0, 0.0, 0.0),
        charging_surfaces: vec![ChargingSurface {
            id: "surface_1".to_string(),
            position: Vec3::new(100.0, 0.0, 0.0),
            normal: Vec3::new(0.0, 1.0, 0.0),
            dimensions: (2.0, 2.0),
            solar_efficiency: 0.8,
            is_occupied: false,
        }],
        capacity: 4,
        current_usage: 0,
        availability: StationAvailability::Available,
    };

    recharge_coordinator.add_station(station);

    // Test different urgency levels
    let urgencies = vec![
        RechargeUrgency::Critical,
        RechargeUrgency::Low,
        RechargeUrgency::Normal,
    ];

    for urgency in urgencies {
        let task = recharge_coordinator
            .allocate_recharge_task(
                &"drone_1".to_string(),
                Vec3::new(0.0, 0.0, 0.0),
                urgency.clone(),
            )
            .await;

        assert!(task.is_ok());

        let task = task.unwrap();
        assert!(matches!(task.task_type, TaskType::Recharge { .. }));

        // Critical urgency should result in high priority
        if matches!(urgency, RechargeUrgency::Critical) {
            assert_eq!(task.priority, Priority::High);
        }
    }
}
