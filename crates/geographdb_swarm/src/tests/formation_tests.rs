use super::super::formation_control::*;
use glam::Vec3;

#[test]
fn test_spring_force_attracts_to_rest_length() {
    let spring = SpringConstraint::new(
        "drone_a".to_string(),
        "drone_b".to_string(),
        10.0, // rest_length
        1.0,  // stiffness
        0.1,  // damping
    );

    let pos_a = Vec3::new(0.0, 0.0, 0.0);
    let pos_b = Vec3::new(20.0, 0.0, 0.0); // 2x rest length

    let force = spring.compute_force(pos_a, pos_b);

    // Should attract towards rest length (positive force on A)
    assert!(force.x > 0.0, "Spring should attract A towards B");
}

#[test]
fn test_repulsion_prevents_collision() {
    let repulsion = RepulsionField::new(5.0, 2.0); // radius 5m, min distance 2m

    let pos_a = Vec3::new(0.0, 0.0, 0.0);
    let pos_b = Vec3::new(1.0, 0.0, 0.0); // Only 1m apart

    let force = repulsion.compute_force(pos_a, pos_b);

    // Should repel (negative force on A to push away from B)
    assert!(force.x < 0.0, "Repulsion should push A away from B");
}
