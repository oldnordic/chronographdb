// Task 2: Implement task data structures
pub mod tasks;

// Task 3: Implement bidding structures
pub mod bidding;

// Future modules (to be implemented in later tasks)
// pub mod auctioneer;
// pub mod consensus;
// pub mod utility;

// Re-exports for tasks (implemented in Task 2)
pub use tasks::{Task, TaskType, TaskRequirements, Priority, Granularity, SpatialZone, SensorType};

// Future re-exports (to be implemented in later tasks)
// pub use auctioneer::{Auctioneer, AuctioneerRole, AuctionState};
// pub use consensus::{ConsensusState, Proposal, Vote};
pub use bidding::{TaskBid, BidJustification};
// pub use utility::{compute_utility, compute_vote_weight};

pub type TaskId = String;
pub type DroneId = String;
pub type AuctioneerId = String;
pub type PhaseId = String;
