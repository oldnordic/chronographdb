use crate::{AuctioneerId, DroneId, TaskId};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsensusState {
    pub view_number: u64,
    pub auctioneer_role: AuctioneerRole,
    pub peers: HashMap<AuctioneerId, AuctioneerPeer>,
    pub pending_proposals: HashMap<TaskId, Proposal>,
    pub decided_log: Vec<TaskDecision>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum AuctioneerRole {
    Primary,
    Redundant,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuctioneerPeer {
    pub id: AuctioneerId,
    pub address: String,
    pub status: PeerStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum PeerStatus {
    Active,
    Degraded,
    Offline,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ProposalStatus {
    Pending,
    Accepted,
    Rejected,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Vote {
    pub auctioneer_id: AuctioneerId,
    pub selected_bid: DroneId,
    pub justification: String,
    pub weight: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Proposal {
    pub task_id: TaskId,
    pub proposed_winner: DroneId,
    pub proposer: AuctioneerId,
    pub votes: HashMap<AuctioneerId, Vote>,
    pub proposal_status: ProposalStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskDecision {
    pub task_id: TaskId,
    pub winner: DroneId,
    pub decided_at: u64,
}

impl ConsensusState {
    pub fn new(role: AuctioneerRole) -> Self {
        ConsensusState {
            view_number: 0,
            auctioneer_role: role,
            peers: HashMap::new(),
            pending_proposals: HashMap::new(),
            decided_log: Vec::new(),
        }
    }

    pub fn add_peer(&mut self, peer: AuctioneerPeer) {
        self.peers.insert(peer.id.clone(), peer);
    }

    pub fn remove_peer(&mut self, peer_id: &AuctioneerId) {
        self.peers.remove(peer_id);
    }

    pub fn get_active_peers(&self) -> Vec<AuctioneerId> {
        self.peers
            .values()
            .filter(|p| p.status == PeerStatus::Active)
            .map(|p| p.id.clone())
            .collect()
    }

    pub fn submit_proposal(&mut self, proposal: Proposal) {
        self.pending_proposals.insert(proposal.task_id.clone(), proposal);
    }

    pub fn record_decision(&mut self, decision: TaskDecision) {
        self.decided_log.push(decision);
    }

    pub fn advance_view(&mut self) {
        self.view_number += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_consensus_state_creation() {
        let state = ConsensusState::new(AuctioneerRole::Primary);
        assert_eq!(state.view_number, 0);
        assert_eq!(state.auctioneer_role, AuctioneerRole::Primary);
        assert_eq!(state.peers.len(), 0);
        assert_eq!(state.pending_proposals.len(), 0);
        assert_eq!(state.decided_log.len(), 0);
    }

    #[test]
    fn test_proposal_lifecycle() {
        let mut state = ConsensusState::new(AuctioneerRole::Redundant);

        let proposal = Proposal {
            task_id: "task_1".to_string(),
            proposed_winner: "drone_1".to_string(),
            proposer: "auctioneer_1".to_string(),
            votes: HashMap::new(),
            proposal_status: ProposalStatus::Pending,
        };

        state.submit_proposal(proposal);
        assert_eq!(state.pending_proposals.len(), 1);

        let proposal = state.pending_proposals.get_mut("task_1").unwrap();
        proposal.proposal_status = ProposalStatus::Accepted;

        let decision = TaskDecision {
            task_id: "task_1".to_string(),
            winner: "drone_1".to_string(),
            decided_at: 12345,
        };

        state.record_decision(decision);
        assert_eq!(state.pending_proposals.len(), 1);
        assert_eq!(state.decided_log.len(), 1);
    }

    #[test]
    fn test_vote_aggregation() {
        let mut state = ConsensusState::new(AuctioneerRole::Primary);

        let mut proposal = Proposal {
            task_id: "task_1".to_string(),
            proposed_winner: "drone_1".to_string(),
            proposer: "auctioneer_1".to_string(),
            votes: HashMap::new(),
            proposal_status: ProposalStatus::Pending,
        };

        let vote1 = Vote {
            auctioneer_id: "auctioneer_1".to_string(),
            selected_bid: "drone_1".to_string(),
            justification: "Proximity".to_string(),
            weight: 2.0,
        };

        let vote2 = Vote {
            auctioneer_id: "auctioneer_2".to_string(),
            selected_bid: "drone_1".to_string(),
            justification: "Best utility".to_string(),
            weight: 1.0,
        };

        proposal.votes.insert(vote1.auctioneer_id.clone(), vote1);
        proposal.votes.insert(vote2.auctioneer_id.clone(), vote2);

        state.submit_proposal(proposal);

        let retrieved = state.pending_proposals.get("task_1").unwrap();
        assert_eq!(retrieved.votes.len(), 2);
        assert_eq!(retrieved.proposal_status, ProposalStatus::Pending);
    }
}
