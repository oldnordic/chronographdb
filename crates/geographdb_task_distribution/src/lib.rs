pub mod auctioneer;
pub mod consensus;
pub mod bidding;
pub mod utility;
pub mod tasks;

pub use auctioneer::{Auctioneer, AuctioneerRole, AuctionState};
pub use consensus::{ConsensusState, Proposal, Vote};
pub use bidding::{TaskBid, BidJustification};
pub use utility::{compute_utility, compute_vote_weight};
pub use tasks::{Task, TaskType, TaskRequirements, Priority, Granularity};

use serde::{Deserialize, Serialize};

pub type TaskId = String;
pub type DroneId = String;
pub type AuctioneerId = String;
pub type PhaseId = String;
