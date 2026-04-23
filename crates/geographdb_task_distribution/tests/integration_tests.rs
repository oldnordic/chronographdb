use geographdb_task_distribution::{
    Auctioneer, AuctioneerRole, Task, TaskType, Granularity, Priority,
    SpatialZone, TaskRequirements, TaskBid, BidJustification,
};
use glam::Vec3;
use std::time::Duration;

fn create_test_task(task_id: &str) -> Task {
    Task {
        id: task_id.to_string(),
        task_type: TaskType::Survey { resolution: 5.0 },
        zone: SpatialZone::Sphere {
            center: Vec3::new(0.0, 0.0, 0.0),
            radius: 500.0,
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
async fn test_end_to_end_auction_workflow() {
    let auctioneer = Auctioneer::new("auctioneer_1".to_string(), AuctioneerRole::Primary);

    // Announce task
    let task = create_test_task("task_1");
    auctioneer
        .announce_task(task)
        .await
        .unwrap();

    // Start bidding phase
    auctioneer.start_bidding(&"task_1".to_string()).await.unwrap();

    // Simulate multiple drones bidding
    let bids = vec![
        TaskBid {
            task_id: "task_1".to_string(),
            drone_id: "drone_1".to_string(),
            battery_cost: 0.2,
            time_estimate: Duration::from_secs(300),
            confidence: 0.9,
            opportunity_cost: 0.1,
            justification: BidJustification::Proximity { distance: 50.0 },
            current_position: Vec3::new(50.0, 50.0, 50.0),
            current_battery: 0.8,
        },
        TaskBid {
            task_id: "task_1".to_string(),
            drone_id: "drone_2".to_string(),
            battery_cost: 0.4,
            time_estimate: Duration::from_secs(450),
            confidence: 0.7,
            opportunity_cost: 0.3,
            justification: BidJustification::Proximity { distance: 150.0 },
            current_position: Vec3::new(150.0, 150.0, 150.0),
            current_battery: 0.6,
        },
        TaskBid {
            task_id: "task_1".to_string(),
            drone_id: "drone_3".to_string(),
            battery_cost: 0.1,
            time_estimate: Duration::from_secs(250),
            confidence: 0.95,
            opportunity_cost: 0.2,
            justification: BidJustification::Proximity { distance: 25.0 },
            current_position: Vec3::new(25.0, 25.0, 25.0),
            current_battery: 0.9,
        },
    ];

    // Submit bids
    for bid in &bids {
        auctioneer.submit_bid(&"task_1".to_string(), bid.clone()).await.unwrap();
    }

    // Evaluate bids
    let result = auctioneer.evaluate_bids(&"task_1".to_string()).await.unwrap();

    // Drone_3 should win (lowest battery cost + highest confidence + closest)
    assert_eq!(result.winner, "drone_3");
    assert_eq!(result.winning_bid.drone_id, "drone_3");
}

#[tokio::test]
async fn test_consensus_with_multiple_auctioneers() {
    // Create primary and redundant auctioneers
    let primary = Auctioneer::new("primary".to_string(), AuctioneerRole::Primary);
    let redundant = Auctioneer::new("redundant".to_string(), AuctioneerRole::Redundant);

    let task = create_test_task("task_2");

    // Announce from both
    primary.announce_task(task.clone()).await.unwrap();
    redundant.announce_task(task).await.unwrap();

    primary.start_bidding(&"task_2".to_string()).await.unwrap();

    // Submit bid to primary
    let bid = TaskBid {
        task_id: "task_2".to_string(),
        drone_id: "drone_1".to_string(),
        battery_cost: 0.2,
        time_estimate: Duration::from_secs(300),
        confidence: 0.9,
        opportunity_cost: 0.1,
        justification: BidJustification::Proximity { distance: 50.0 },
        current_position: Vec3::new(50.0, 50.0, 50.0),
        current_battery: 0.8,
    };

    primary.submit_bid(&"task_2".to_string(), bid).await.unwrap();

    // Evaluate on primary
    let result = primary.evaluate_bids(&"task_2".to_string()).await.unwrap();
    assert_eq!(result.winner, "drone_1");
}

#[tokio::test]
async fn test_auction_no_bids() {
    let auctioneer = Auctioneer::new("auctioneer_2".to_string(), AuctioneerRole::Primary);

    let task = create_test_task("task_3");
    auctioneer
        .announce_task(task)
        .await
        .unwrap();

    auctioneer.start_bidding(&"task_3".to_string()).await.unwrap();

    // Don't submit any bids, evaluate should return error
    let result = auctioneer.evaluate_bids(&"task_3".to_string()).await;

    assert!(result.is_err());
    assert!(result.unwrap_err().to_string().contains("No bids received"));
}

#[tokio::test]
async fn test_bid_validation() {
    let auctioneer = Auctioneer::new("auctioneer_3".to_string(), AuctioneerRole::Primary);

    let task = create_test_task("task_4");
    auctioneer
        .announce_task(task)
        .await
        .unwrap();

    // Submit bid for non-existent task
    let invalid_bid = TaskBid {
        task_id: "task_999".to_string(),
        drone_id: "drone_1".to_string(),
        battery_cost: 0.2,
        time_estimate: Duration::from_secs(300),
        confidence: 0.9,
        opportunity_cost: 0.1,
        justification: BidJustification::Proximity { distance: 50.0 },
        current_position: Vec3::new(50.0, 50.0, 50.0),
        current_battery: 0.8,
    };

    let result = auctioneer.submit_bid(&"task_999".to_string(), invalid_bid).await;
    assert!(result.is_err());
}

#[tokio::test]
async fn test_utility_based_allocation() {
    let auctioneer = Auctioneer::new("auctioneer_4".to_string(), AuctioneerRole::Primary);

    let task = create_test_task("task_5");
    auctioneer
        .announce_task(task)
        .await
        .unwrap();

    auctioneer.start_bidding(&"task_5".to_string()).await.unwrap();

    // Submit bids with different utility characteristics
    let bids = vec![
        TaskBid {
            task_id: "task_5".to_string(),
            drone_id: "drone_cheap".to_string(),
            battery_cost: 0.15,  // Low battery cost
            time_estimate: Duration::from_secs(600),  // But slow
            confidence: 0.6,  // Low confidence
            opportunity_cost: 0.8,
            justification: BidJustification::Proximity { distance: 200.0 },
            current_position: Vec3::new(200.0, 200.0, 200.0),
            current_battery: 0.5,
        },
        TaskBid {
            task_id: "task_5".to_string(),
            drone_id: "drone_expensive".to_string(),
            battery_cost: 0.35,  // Higher battery cost
            time_estimate: Duration::from_secs(300),  // Faster
            confidence: 0.85,  // High confidence
            opportunity_cost: 0.3,
            justification: BidJustification::Proximity { distance: 100.0 },
            current_position: Vec3::new(100.0, 100.0, 100.0),
            current_battery: 0.8,
        },
    ];

    for bid in &bids {
        auctioneer.submit_bid(&"task_5".to_string(), bid.clone()).await.unwrap();
    }

    let result = auctioneer.evaluate_bids(&"task_5".to_string()).await.unwrap();

    // The cheap drone wins due to significantly lower battery cost dominating utility
    assert_eq!(result.winner, "drone_cheap");
}
