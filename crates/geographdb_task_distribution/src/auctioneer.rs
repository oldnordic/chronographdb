use crate::{
    AuctioneerId, DroneId, TaskId,
    tasks::{Task, SpatialZone},
    bidding::TaskBid,
    consensus::{ConsensusState, AuctioneerRole, Proposal, ProposalStatus, Vote},
    utility::{compute_utility, compute_vote_weight},
};
use anyhow::{Result, Context};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Auctioneer implements the distributed auction protocol for task allocation.
///
/// The auctioneer is responsible for:
/// 1. Announcing tasks to the swarm
/// 2. Collecting multi-attribute bids from drones
/// 3. Evaluating bids using utility scores
/// 4. Running location-weighted voting for consensus
/// 5. Coordinating with redundant auctioneers for fault tolerance
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Auctioneer {
    pub id: AuctioneerId,
    pub consensus_state: ConsensusState,
    pub pending_tasks: HashMap<TaskId, Task>,
    pub active_auctions: HashMap<TaskId, AuctionState>,
}

/// Tracks the state of an active auction for a task.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuctionState {
    pub task: Task,
    pub bids: HashMap<DroneId, TaskBid>,
    pub status: AuctionStatus,
    pub start_time: u64,
    pub deadline: Option<u64>,
}

/// The current phase of an auction.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum AuctionStatus {
    /// Task is being announced to the swarm
    Announcing,
    /// Collecting bids from drones
    Collecting,
    /// Evaluating received bids
    Evaluating,
    /// Running consensus among auctioneers
    Consensus,
    /// Auction completed and winner selected
    Completed,
}

/// Result of bid evaluation with winner selection details.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuctionResult {
    pub task_id: TaskId,
    pub winner: DroneId,
    pub winning_bid: TaskBid,
    pub utility_scores: HashMap<DroneId, f32>,
    pub vote_weights: HashMap<AuctioneerId, f32>,
    pub justification: String,
}

impl Auctioneer {
    /// Creates a new auctioneer with the specified role.
    ///
    /// # Arguments
    ///
    /// * `id` - Unique identifier for this auctioneer
    /// * `role` - Role in the consensus protocol (Primary or Redundant)
    pub fn new(id: AuctioneerId, role: AuctioneerRole) -> Self {
        Auctioneer {
            id: id.clone(),
            consensus_state: ConsensusState::new(role),
            pending_tasks: HashMap::new(),
            active_auctions: HashMap::new(),
        }
    }

    /// Announces a task to the swarm and starts an auction.
    ///
    /// # Arguments
    ///
    /// * `task` - The task to be auctioned
    ///
    /// # Returns
    ///
    /// Returns Ok(()) if the task was successfully announced.
    pub async fn announce_task(&mut self, task: Task) -> Result<()> {
        let task_id = task.id.clone();

        let auction_state = AuctionState {
            task: task.clone(),
            bids: HashMap::new(),
            status: AuctionStatus::Announcing,
            start_time: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_secs(),
            deadline: task.deadline.map(|d| {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_secs() + d.as_secs()
            }),
        };

        self.active_auctions.insert(task_id.clone(), auction_state);
        self.pending_tasks.insert(task_id, task);

        Ok(())
    }

    /// Submits a bid from a drone for an active auction.
    ///
    /// # Arguments
    ///
    /// * `task_id` - The task being bid on
    /// * `bid` - The bid from the drone
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - The auction is not found
    /// - The auction is not in Collecting status
    pub async fn submit_bid(&mut self, task_id: &TaskId, bid: TaskBid) -> Result<()> {
        let auction = self.active_auctions
            .get_mut(task_id)
            .context("Auction not found")?;

        if auction.status != AuctionStatus::Collecting {
            anyhow::bail!("Auction not accepting bids");
        }

        auction.bids.insert(bid.drone_id.clone(), bid);

        Ok(())
    }

    /// Evaluates all bids for a task and selects a winner.
    ///
    /// # Arguments
    ///
    /// * `task_id` - The task to evaluate bids for
    ///
    /// # Returns
    ///
    /// Returns an AuctionResult containing the winner and evaluation details.
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - The auction is not found
    /// - No bids were received
    /// - Winner cannot be determined
    pub async fn evaluate_bids(&mut self, task_id: &TaskId) -> Result<AuctionResult> {
        let auction = self.active_auctions
            .get_mut(task_id)
            .context("Auction not found")?;

        if auction.bids.is_empty() {
            anyhow::bail!("No bids received");
        }

        auction.status = AuctionStatus::Evaluating;

        let task = &auction.task;
        let mut utility_scores: HashMap<DroneId, f32> = HashMap::new();

        // Compute utility for each bid
        for (drone_id, bid) in &auction.bids {
            let utility = compute_utility(bid, task);
            utility_scores.insert(drone_id.clone(), utility);
        }

        // Find winner (highest utility)
        let winner = utility_scores
            .iter()
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
            .map(|(id, _)| id.clone())
            .ok_or_else(|| anyhow::anyhow!("Failed to determine winner"))?;

        let winning_bid = auction.bids
            .get(&winner)
            .context("Winning bid not found")?
            .clone();

        // Compute vote weights based on location
        let mut vote_weights: HashMap<AuctioneerId, f32> = HashMap::new();
        let task_location = task.zone.center();

        for (peer_id, _peer) in &self.consensus_state.peers {
            // For now, use peer address as proxy for location
            // In real implementation, peer would have position field
            let peer_position = glam::Vec3::new(0.0, 0.0, 0.0);
            let base_distance = 100.0;
            let weight = compute_vote_weight(peer_position, task_location, base_distance);
            vote_weights.insert(peer_id.clone(), weight);
        }

        let justification = format!(
            "Winner selected based on highest utility score ({:.2})",
            utility_scores.get(&winner).unwrap_or(&0.0)
        );

        Ok(AuctionResult {
            task_id: task_id.clone(),
            winner: winner.clone(),
            winning_bid,
            utility_scores,
            vote_weights,
            justification,
        })
    }

    /// Initiates consensus phase for an auction result.
    ///
    /// Creates a proposal and submits it to the consensus state.
    ///
    /// # Arguments
    ///
    /// * `result` - The auction result to reach consensus on
    pub async fn initiate_consensus(&mut self, result: AuctionResult) -> Result<()> {
        let proposal = Proposal {
            task_id: result.task_id.clone(),
            proposed_winner: result.winner.clone(),
            proposer: self.id.clone(),
            votes: HashMap::new(),
            proposal_status: ProposalStatus::Pending,
        };

        self.consensus_state.submit_proposal(proposal);

        // Transition auction to consensus phase
        if let Some(auction) = self.active_auctions.get_mut(&result.task_id) {
            auction.status = AuctionStatus::Consensus;
        }

        Ok(())
    }

    /// Records a vote from an auctioneer for a proposal.
    ///
    /// # Arguments
    ///
    /// * `task_id` - The task being voted on
    /// * `vote` - The vote to record
    ///
    /// # Errors
    ///
    /// Returns an error if the proposal is not found.
    pub async fn record_vote(&mut self, task_id: &TaskId, vote: Vote) -> Result<()> {
        let proposal = self.consensus_state
            .pending_proposals
            .get_mut(task_id)
            .context("Proposal not found")?;

        proposal.votes.insert(vote.auctioneer_id.clone(), vote);

        Ok(())
    }

    /// Checks if consensus has been reached for a task.
    ///
    /// # Arguments
    ///
    /// * `task_id` - The task to check consensus for
    ///
    /// # Returns
    ///
    /// Returns true if consensus has been reached (majority of weighted votes).
    ///
    /// # Errors
    ///
    /// Returns an error if the proposal is not found.
    pub async fn check_consensus(&mut self, task_id: &TaskId) -> Result<bool> {
        let proposal = self.consensus_state
            .pending_proposals
            .get(task_id)
            .context("Proposal not found")?;

        if proposal.votes.is_empty() {
            return Ok(false);
        }

        // Calculate weighted vote totals
        let mut totals: HashMap<DroneId, f32> = HashMap::new();
        for vote in proposal.votes.values() {
            let entry = totals.entry(vote.selected_bid.clone()).or_insert(0.0);
            *entry += vote.weight;
        }

        // Check if any candidate has majority of weighted votes
        let total_weight: f32 = proposal.votes.values().map(|v| v.weight).sum();
        let threshold = total_weight / 2.0;

        for (_, weight) in totals {
            if weight > threshold {
                return Ok(true);
            }
        }

        Ok(false)
    }

    /// Finalizes an auction after consensus is reached.
    ///
    /// Records the decision in the consensus log and marks the auction as completed.
    ///
    /// # Arguments
    ///
    /// * `task_id` - The task to finalize
    ///
    /// # Errors
    ///
    /// Returns an error if the proposal is not found.
    pub async fn finalize_auction(&mut self, task_id: &TaskId) -> Result<()> {
        let proposal = self.consensus_state
            .pending_proposals
            .get(task_id)
            .context("Proposal not found")?;

        let decision = crate::consensus::TaskDecision {
            task_id: task_id.clone(),
            winner: proposal.proposed_winner.clone(),
            decided_at: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_secs(),
        };

        self.consensus_state.record_decision(decision);

        if let Some(auction) = self.active_auctions.get_mut(task_id) {
            auction.status = AuctionStatus::Completed;
        }

        Ok(())
    }
}

impl SpatialZone {
    /// Returns the center point of the spatial zone.
    pub fn center(&self) -> glam::Vec3 {
        match self {
            SpatialZone::Point { center } => *center,
            SpatialZone::Sphere { center, radius: _ } => *center,
            SpatialZone::Region { bounds } => {
                let (min, max) = bounds;
                glam::Vec3::new(
                    (min.x + max.x) / 2.0,
                    (min.y + max.y) / 2.0,
                    (min.z + max.z) / 2.0,
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        tasks::{Task, TaskType, SpatialZone, Priority, Granularity, TaskRequirements},
        bidding::{TaskBid, BidJustification},
        consensus::{AuctioneerRole, Vote},
    };
    use glam::Vec3;
    use std::time::Duration;

    #[tokio::test]
    async fn test_auctioneer_creation() {
        let auctioneer = Auctioneer::new("auctioneer_1".to_string(), AuctioneerRole::Primary);

        assert_eq!(auctioneer.id, "auctioneer_1");
        assert_eq!(auctioneer.consensus_state.auctioneer_role, AuctioneerRole::Primary);
        assert_eq!(auctioneer.pending_tasks.len(), 0);
        assert_eq!(auctioneer.active_auctions.len(), 0);
    }

    #[tokio::test]
    async fn test_task_announcement() {
        let mut auctioneer = Auctioneer::new("auctioneer_1".to_string(), AuctioneerRole::Redundant);

        let task = Task {
            id: "task_1".to_string(),
            task_type: TaskType::Survey { resolution: 5.0 },
            zone: SpatialZone::Point {
                center: Vec3::new(100.0, 200.0, 50.0),
            },
            priority: Priority::Medium,
            deadline: Some(Duration::from_secs(300)),
            phase: "phase_1".to_string(),
            granularity: Granularity::Coarse,
            requirements: TaskRequirements::default(),
        };

        auctioneer.announce_task(task).await.unwrap();

        assert_eq!(auctioneer.active_auctions.len(), 1);
        assert_eq!(auctioneer.pending_tasks.len(), 1);

        let auction = auctioneer.active_auctions.get("task_1").unwrap();
        assert_eq!(auction.status, AuctionStatus::Announcing);
    }

    #[tokio::test]
    async fn test_bid_submission() {
        let mut auctioneer = Auctioneer::new("auctioneer_1".to_string(), AuctioneerRole::Primary);

        let task = Task {
            id: "task_1".to_string(),
            task_type: TaskType::Survey { resolution: 10.0 },
            zone: SpatialZone::Point {
                center: Vec3::new(100.0, 200.0, 50.0),
            },
            priority: Priority::High,
            deadline: Some(Duration::from_secs(600)),
            phase: "phase_1".to_string(),
            granularity: Granularity::Medium,
            requirements: TaskRequirements::default(),
        };

        auctioneer.announce_task(task).await.unwrap();

        let auction = auctioneer.active_auctions.get_mut("task_1").unwrap();
        auction.status = AuctionStatus::Collecting;

        let bid = TaskBid::new(
            "task_1".to_string(),
            "drone_1".to_string(),
            0.3,
            Duration::from_secs(300),
            0.9,
            0.2,
            BidJustification::Proximity { distance: 150.0 },
            Vec3::new(100.0, 200.0, 50.0),
            0.8,
        ).unwrap();

        auctioneer.submit_bid(&"task_1".to_string(), bid).await.unwrap();

        let auction = auctioneer.active_auctions.get("task_1").unwrap();
        assert_eq!(auction.bids.len(), 1);
    }

    #[tokio::test]
    async fn test_bid_evaluation() {
        let mut auctioneer = Auctioneer::new("auctioneer_1".to_string(), AuctioneerRole::Redundant);

        let task = Task {
            id: "task_1".to_string(),
            task_type: TaskType::Survey { resolution: 2.0 },
            zone: SpatialZone::Point {
                center: Vec3::new(100.0, 200.0, 50.0),
            },
            priority: Priority::Low,
            deadline: Some(Duration::from_secs(900)),
            phase: "phase_1".to_string(),
            granularity: Granularity::Fine,
            requirements: TaskRequirements::default(),
        };

        auctioneer.announce_task(task).await.unwrap();

        let auction = auctioneer.active_auctions.get_mut("task_1").unwrap();
        auction.status = AuctionStatus::Collecting;

        // Submit multiple bids
        let bid1 = TaskBid::new(
            "task_1".to_string(),
            "drone_1".to_string(),
            0.3,
            Duration::from_secs(300),
            0.9,
            0.2,
            BidJustification::Proximity { distance: 100.0 },
            Vec3::new(100.0, 200.0, 50.0),
            0.8,
        ).unwrap();

        let bid2 = TaskBid::new(
            "task_1".to_string(),
            "drone_2".to_string(),
            0.5,
            Duration::from_secs(400),
            0.7,
            0.3,
            BidJustification::Proximity { distance: 200.0 },
            Vec3::new(150.0, 250.0, 60.0),
            0.6,
        ).unwrap();

        auctioneer.submit_bid(&"task_1".to_string(), bid1).await.unwrap();
        auctioneer.submit_bid(&"task_1".to_string(), bid2).await.unwrap();

        let result = auctioneer.evaluate_bids(&"task_1".to_string()).await.unwrap();

        assert_eq!(result.task_id, "task_1");
        assert!(result.utility_scores.contains_key("drone_1"));
        assert!(result.utility_scores.contains_key("drone_2"));

        // drone_1 should win (lower cost, higher confidence, closer)
        assert_eq!(result.winner, "drone_1");
    }

    #[tokio::test]
    async fn test_consensus_workflow() {
        let mut auctioneer = Auctioneer::new("auctioneer_1".to_string(), AuctioneerRole::Primary);

        let task = Task {
            id: "task_1".to_string(),
            task_type: TaskType::Survey { resolution: 5.0 },
            zone: SpatialZone::Point {
                center: Vec3::new(100.0, 200.0, 50.0),
            },
            priority: Priority::Medium,
            deadline: Some(Duration::from_secs(300)),
            phase: "phase_1".to_string(),
            granularity: Granularity::Coarse,
            requirements: TaskRequirements::default(),
        };

        auctioneer.announce_task(task).await.unwrap();

        let auction = auctioneer.active_auctions.get_mut("task_1").unwrap();
        auction.status = AuctionStatus::Collecting;

        let bid = TaskBid::new(
            "task_1".to_string(),
            "drone_1".to_string(),
            0.3,
            Duration::from_secs(300),
            0.9,
            0.2,
            BidJustification::Proximity { distance: 150.0 },
            Vec3::new(100.0, 200.0, 50.0),
            0.8,
        ).unwrap();

        auctioneer.submit_bid(&"task_1".to_string(), bid).await.unwrap();

        let result = auctioneer.evaluate_bids(&"task_1".to_string()).await.unwrap();
        auctioneer.initiate_consensus(result).await.unwrap();

        assert!(auctioneer.consensus_state.pending_proposals.contains_key("task_1"));

        let auction = auctioneer.active_auctions.get("task_1").unwrap();
        assert_eq!(auction.status, AuctionStatus::Consensus);

        // Add vote
        let vote = Vote {
            auctioneer_id: "auctioneer_2".to_string(),
            selected_bid: "drone_1".to_string(),
            justification: "Agrees with primary".to_string(),
            weight: 2.0,
        };

        auctioneer.record_vote(&"task_1".to_string(), vote).await.unwrap();

        let has_consensus = auctioneer.check_consensus(&"task_1".to_string()).await.unwrap();
        assert!(has_consensus);

        auctioneer.finalize_auction(&"task_1".to_string()).await.unwrap();

        let auction = auctioneer.active_auctions.get("task_1").unwrap();
        assert_eq!(auction.status, AuctionStatus::Completed);

        assert_eq!(auctioneer.consensus_state.decided_log.len(), 1);
    }
}
