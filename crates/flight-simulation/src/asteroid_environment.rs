use nalgebra::Vector3;
use std::time::Duration;

pub struct AsteroidEnvironment {
    pub gravity: Vector3<f32>,
    pub size: f32,
    pub obstacles: Vec<Obstacle>,
    pub visual_landmarks: Vec<Landmark>,
}

#[derive(Clone)]
pub struct Obstacle {
    pub position: Vector3<f32>,
    pub radius: f32,
    pub obstacle_type: ObstacleType,
}

#[derive(Clone)]
pub enum ObstacleType {
    StaticRock,
    DustCloud,
    Debris,
}

pub struct Landmark {
    pub id: u64,
    pub position: Vector3<f32>,
    pub visual_features: Vec<u8>,
}

impl AsteroidEnvironment {
    pub fn new() -> Self {
        Self {
            gravity: Vector3::new(0.0, 0.0, -0.1), // Weak asteroid gravity
            size: 1000.0,
            obstacles: Vec::new(),
            visual_landmarks: Vec::new(),
        }
    }

    pub fn add_random_obstacles(&mut self, count: usize) {
        for _ in 0..count {
            let position = Vector3::new(
                rand::random::<f32>() * self.size,
                rand::random::<f32>() * self.size,
                rand::random::<f32>() * self.size,
            );
            let radius = rand::random::<f32>() * 10.0 + 5.0;

            self.obstacles.push(Obstacle {
                position,
                radius,
                obstacle_type: ObstacleType::StaticRock,
            });
        }
    }

    pub fn add_random_landmarks(&mut self, count: usize) {
        for i in 0..count {
            let position = Vector3::new(
                rand::random::<f32>() * self.size,
                rand::random::<f32>() * self.size,
                rand::random::<f32>() * self.size,
            );

            self.visual_landmarks.push(Landmark {
                id: i as u64,
                position,
                visual_features: vec![0u8; 128], // Placeholder features
            });
        }
    }

    pub fn step(&mut self, _dt: Duration) {
        // Simulate dust storms, debris movement, etc.
        // For now, static environment
    }
}
