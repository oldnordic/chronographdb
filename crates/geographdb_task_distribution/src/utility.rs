use crate::{TaskBid, Task};
use glam::Vec3;
use std::time::Duration;

/// Compute utility score for a bid (higher is better)
pub fn compute_utility(bid: &TaskBid, _task: &Task) -> f32 {
    // Weight factors (tunable per mission)
    let battery_weight = 0.3;
    let time_weight = 0.3;
    let confidence_weight = 0.25;
    let opportunity_weight = 0.15;

    // Normalize and invert costs (lower is better)
    let battery_score = 1.0 / (bid.battery_cost + 0.1);
    let time_score = 1.0 / (bid.time_estimate.as_secs_f32() + 1.0);

    // Confidence is already 0-1 (higher is better)
    let confidence_score = bid.confidence;

    // Opportunity cost (lower is better)
    let opportunity_score = 1.0 / (bid.opportunity_cost + 0.1);

    // Weighted sum
    battery_weight * battery_score
        + time_weight * time_score
        + confidence_weight * confidence_score
        + opportunity_weight * opportunity_score
}

/// Compute vote weight based on proximity to task location
pub fn compute_vote_weight(
    voter_position: Vec3,
    task_location: Vec3,
    base_distance: f32,
) -> f32 {
    let distance = (voter_position - task_location).length();

    // Exponential decay: closer drones have exponentially more weight
    if distance < base_distance {
        2.0  // Minimum weight for proximity
    } else {
        let decay = (distance - base_distance) / base_distance;
        let weight = 2.0 * (-decay).exp();
        if weight < 0.5 {
            0.5
        } else {
            weight
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Granularity, Priority, SpatialZone, TaskRequirements, TaskType};

    fn create_test_task() -> Task {
        Task {
            id: "task_1".to_string(),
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

    #[test]
    fn test_utility_computation() {
        let task = create_test_task();

        let high_utility_bid = TaskBid {
            task_id: "task_1".to_string(),
            drone_id: "drone_1".to_string(),
            battery_cost: 0.1,  // Low cost
            time_estimate: Duration::from_secs(300),  // Fast
            confidence: 0.9,  // High confidence
            opportunity_cost: 0.1,  // Low opportunity cost
            justification: crate::BidJustification::Proximity { distance: 50.0 },
            current_position: Vec3::new(0.0, 0.0, 0.0),
            current_battery: 0.9,
        };

        let low_utility_bid = TaskBid {
            task_id: "task_1".to_string(),
            drone_id: "drone_2".to_string(),
            battery_cost: 0.8,  // High cost
            time_estimate: Duration::from_secs(3600),  // Slow
            confidence: 0.3,  // Low confidence
            opportunity_cost: 0.9,  // High opportunity cost
            justification: crate::BidJustification::Proximity { distance: 1000.0 },
            current_position: Vec3::new(1000.0, 1000.0, 1000.0),
            current_battery: 0.3,
        };

        let high_score = compute_utility(&high_utility_bid, &task);
        let low_score = compute_utility(&low_utility_bid, &task);

        assert!(high_score > low_score);
    }

    #[test]
    fn test_vote_weight_computation() {
        let task_location = Vec3::new(0.0, 0.0, 0.0);
        let base_distance = 100.0;

        // Very close drone should have high weight
        let close_weight = compute_vote_weight(
            Vec3::new(10.0, 10.0, 10.0),
            task_location,
            base_distance,
        );
        assert_eq!(close_weight, 2.0);

        // Farther drone should have lower weight
        let far_weight = compute_vote_weight(
            Vec3::new(500.0, 500.0, 500.0),
            task_location,
            base_distance,
        );
        assert!(far_weight < close_weight);
        assert!(far_weight >= 0.5);  // Never below 0.5
    }

    #[test]
    fn test_utility_edge_cases() {
        let task = create_test_task();

        // Edge case: zero costs (should not divide by zero)
        let bid = TaskBid {
            task_id: "task_1".to_string(),
            drone_id: "drone_1".to_string(),
            battery_cost: 0.0,
            time_estimate: Duration::from_secs(0),
            confidence: 0.0,
            opportunity_cost: 0.0,
            justification: crate::BidJustification::Proximity { distance: 0.0 },
            current_position: Vec3::new(0.0, 0.0, 0.0),
            current_battery: 1.0,
        };

        let utility = compute_utility(&bid, &task);
        assert!(utility.is_finite());
        assert!(utility > 0.0);
    }
}
