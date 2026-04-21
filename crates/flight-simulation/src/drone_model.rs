use crate::asteroid_environment::{AsteroidEnvironment, Landmark, Obstacle};
use nalgebra::{Quaternion, Vector3};
use std::time::Duration;

pub struct Drone {
    pub id: u64,
    pub position: Vector3<f32>,
    pub velocity: Vector3<f32>,
    pub attitude: Quaternion<f32>,
    pub battery_level: f32,
}

impl Drone {
    pub fn new(id: u64, start_position: Vector3<f32>) -> Self {
        Self {
            id,
            position: start_position,
            velocity: Vector3::new(0.0, 0.0, 0.0),
            attitude: Quaternion::new(1.0, 0.0, 0.0, 0.0),
            battery_level: 100.0,
        }
    }

    pub fn update(&mut self, environment: &AsteroidEnvironment, dt: Duration) {
        // Apply gravity
        self.velocity += environment.gravity * dt.as_secs_f32();
        self.position += self.velocity * dt.as_secs_f32();

        // Consume battery
        self.battery_level -= 0.01; // 0.01% per update
    }

    pub fn sense_environment<'a>(&self, environment: &'a AsteroidEnvironment) -> Vec<&'a Obstacle> {
        environment
            .obstacles
            .iter()
            .filter(|obs| {
                (self.position - obs.position).magnitude() < obs.radius + 10.0
            })
            .collect()
    }

    pub fn detect_landmarks<'a>(&self, environment: &'a AsteroidEnvironment) -> Vec<&'a Landmark> {
        environment
            .visual_landmarks
            .iter()
            .filter(|lm| {
                (self.position - lm.position).magnitude() < 50.0
            })
            .collect()
    }
}
