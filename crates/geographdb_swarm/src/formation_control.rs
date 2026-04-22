use crate::swarm_topology::DroneId;
use glam::Vec3;

pub struct FormationController {
    pub pattern: FormationPattern,
    pub springs: Vec<SpringConstraint>,
    pub repulsion: Vec<RepulsionField>,
    pub data_locality_aware: bool,
}

#[derive(Clone, Debug)]
pub enum FormationPattern {
    VFormation { spacing: f32, angle: f32 },
    Grid { spacing: f32, rows: usize, cols: usize },
    Sphere { radius: f32, drone_count: usize },
    Adaptive { min_spacing: f32, max_spacing: f32 },
}

pub struct SpringConstraint {
    pub drone_a: DroneId,
    pub drone_b: DroneId,
    pub rest_length: f32,
    pub stiffness: f32,
    pub damping: f32,
}

pub struct RepulsionField {
    pub radius: f32,
    pub min_distance: f32,
}

impl SpringConstraint {
    pub fn new(drone_a: DroneId, drone_b: DroneId, rest_length: f32, stiffness: f32, damping: f32) -> Self {
        Self {
            drone_a,
            drone_b,
            rest_length,
            stiffness,
            damping,
        }
    }

    pub fn compute_force(&self, pos_a: Vec3, pos_b: Vec3) -> Vec3 {
        let delta = pos_b - pos_a;
        let distance = delta.length();
        let direction = if distance > 0.0 { delta / distance } else { Vec3::ZERO };

        // Spring force: F = k * (current_length - rest_length)
        let displacement = distance - self.rest_length;
        let force_magnitude = self.stiffness * displacement;

        direction * force_magnitude
    }
}

impl RepulsionField {
    pub fn new(radius: f32, min_distance: f32) -> Self {
        Self { radius, min_distance }
    }

    pub fn compute_force(&self, pos_a: Vec3, pos_b: Vec3) -> Vec3 {
        let delta = pos_a - pos_b;
        let distance = delta.length();

        if distance < self.radius && distance > 0.0 {
            let direction = delta / distance;
            // Inverse-square repulsion (stronger when closer)
            let force_magnitude = (self.min_distance / distance).powi(2);
            direction * force_magnitude
        } else {
            Vec3::ZERO
        }
    }
}

impl FormationController {
    pub fn new(pattern: FormationPattern) -> Self {
        Self {
            pattern,
            springs: Vec::new(),
            repulsion: Vec::new(),
            data_locality_aware: false,
        }
    }

    pub fn compute_setpoint(&self, drone_id: &DroneId, current_pos: Vec3, peer_positions: &Vec<(DroneId, Vec3)>) -> Vec3 {
        let mut total_force = Vec3::ZERO;

        // Spring forces (maintain formation)
        for spring in &self.springs {
            if spring.drone_a == *drone_id {
                if let Some((_, pos_b)) = peer_positions.iter().find(|(id, _)| *id == spring.drone_b) {
                    total_force = total_force + spring.compute_force(current_pos, *pos_b);
                }
            } else if spring.drone_b == *drone_id {
                if let Some((_, pos_a)) = peer_positions.iter().find(|(id, _)| *id == spring.drone_a) {
                    total_force = total_force + spring.compute_force(current_pos, *pos_a);
                }
            }
        }

        // Repulsion forces (collision avoidance)
        for repulsion in &self.repulsion {
            for (peer_id, peer_pos) in peer_positions {
                if peer_id != drone_id {
                    total_force = total_force + repulsion.compute_force(current_pos, *peer_pos);
                }
            }
        }

        // Target position = current + force
        current_pos + total_force
    }

    pub fn switch_formation(&mut self, new_pattern: FormationPattern) {
        self.pattern = new_pattern;
        // Recompute springs based on new pattern (simplified)
    }
}
