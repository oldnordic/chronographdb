use thiserror::Error;

#[derive(Error, Debug)]
pub enum SwarmError {
    #[error("Peer {0} unreachable")]
    PeerUnreachable(String),

    #[error("Mesh partitioned: {0}% peers reachable")]
    MeshPartitioned(f32),

    #[error("Insufficient landmarks: {0} detected (need 3+)")]
    InsufficientLandmarks(usize),

    #[error("Position uncertainty too high: {0}m")]
    UncertaintyTooHigh(f32),

    #[error("Landmark conflict: ID {0} positions differ by >2m")]
    LandmarkConflict(u64),

    #[error("Formation impossible: {0}")]
    FormationImpossible(String),

    #[error("Collision imminent: distance <2m to peer {0}")]
    CollisionImminent(String),

    #[error("Battery low: {0}%")]
    BatteryLow(u8),
}

pub type Result<T> = std::result::Result<T, SwarmError>;
