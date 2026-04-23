// Task 2: Implement task data structures
pub mod tasks;

// Task 3: Implement bidding structures
pub mod bidding;

// Task 4: Utility functions
pub mod utility;

// Task 5: Consensus state
pub mod consensus;

// Future modules (to be implemented in later tasks)
// pub mod auctioneer;

// Re-exports for tasks (implemented in Task 2)
pub use tasks::{Task, TaskType, TaskRequirements, Priority, Granularity, SpatialZone, SensorType};

// Re-exports for bidding (implemented in Task 3)
pub use bidding::{TaskBid, BidJustification};

// Re-exports for utility (implemented in Task 4)
pub use utility::{compute_utility, compute_vote_weight};

// Re-exports for consensus (implemented in Task 5)
pub use consensus::{ConsensusState, AuctioneerRole, AuctioneerPeer, PeerStatus, Proposal, TaskDecision, ProposalStatus, Vote};

// Future re-exports (to be implemented in later tasks)
// pub use auctioneer::{Auctioneer, AuctioneerRole, AuctionState};

pub type TaskId = String;
pub type DroneId = String;
pub type AuctioneerId = String;
pub type PhaseId = String;
