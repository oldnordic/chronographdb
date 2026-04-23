use crate::{AuctioneerId, DroneId, TaskId};
use crate::bidding::TaskBid;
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
    GroundControl,
    DroneBackup,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Proposal {
    pub task_id: TaskId,
    pub proposed_winner: DroneId,
    pub winning_bid: TaskBid,
    pub justification: String,
    pub timestamp: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskDecision {
    pub task_id: TaskId,
    pub winner: DroneId,
    pub bid: TaskBid,
    pub justification: String,
    pub view_number: u64,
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
    use crate::bidding::{TaskBid, BidJustification};
    use glam::Vec3;
    use std::time::Duration;

    #[test]
    fn test_consensus_state_creation() {
        let state = ConsensusState::new(AuctioneerRole::GroundControl);
        assert_eq!(state.view_number, 0);
        assert_eq!(state.auctioneer_role, AuctioneerRole::GroundControl);
        assert_eq!(state.peers.len(), 0);
        assert_eq!(state.pending_proposals.len(), 0);
        assert_eq!(state.decided_log.len(), 0);
    }

    #[test]
    fn test_peer_management() {
        let mut state = ConsensusState::new(AuctioneerRole::DroneBackup);

        let peer = AuctioneerPeer {
            id: "auctioneer_1".to_string(),
            address: "192.168.1.100:8080".to_string(),
            status: PeerStatus::Active,
        };

        state.add_peer(peer);
        assert_eq!(state.peers.len(), 1);

        let active = state.get_active_peers();
        assert_eq!(active.len(), 1);
        assert_eq!(active[0], "auctioneer_1");

        state.remove_peer(&"auctioneer_1".to_string());
        assert_eq!(state.peers.len(), 0);
    }

    #[test]
    fn test_proposal_tracking() {
        let mut state = ConsensusState::new(AuctioneerRole::GroundControl);

        let bid = TaskBid::new(
            "task_1".to_string(),
            "drone_1".to_string(),
            0.3,
            Duration::from_secs(300),
            0.9,
            0.2,
            BidJustification::Proximity { distance: 150.0 },
            Vec3::new(10.0, 20.0, 30.0),
            0.8,
        ).unwrap();

        let proposal = Proposal {
            task_id: "task_1".to_string(),
            proposed_winner: "drone_1".to_string(),
            winning_bid: bid,
            justification: "Best bid".to_string(),
            timestamp: 1000,
        };

        state.submit_proposal(proposal);
        assert_eq!(state.pending_proposals.len(), 1);
        assert!(state.pending_proposals.contains_key("task_1"));
    }

    #[test]
    fn test_decision_logging() {
        let mut state = ConsensusState::new(AuctioneerRole::DroneBackup);

        let bid = TaskBid::new(
            "task_1".to_string(),
            "drone_1".to_string(),
            0.3,
            Duration::from_secs(300),
            0.9,
            0.2,
            BidJustification::Proximity { distance: 150.0 },
            Vec3::new(10.0, 20.0, 30.0),
            0.8,
        ).unwrap();

        let decision = TaskDecision {
            task_id: "task_1".to_string(),
            winner: "drone_1".to_string(),
            bid,
            justification: "Best bid".to_string(),
            view_number: 0,
        };

        state.record_decision(decision);
        assert_eq!(state.decided_log.len(), 1);
        assert_eq!(state.decided_log[0].view_number, 0);
    }

    #[test]
    fn test_view_advancement() {
        let mut state = ConsensusState::new(AuctioneerRole::GroundControl);
        assert_eq!(state.view_number, 0);

        state.advance_view();
        assert_eq!(state.view_number, 1);

        state.advance_view();
        assert_eq!(state.view_number, 2);
    }

    #[test]
    fn test_peer_status_filtering() {
        let mut state = ConsensusState::new(AuctioneerRole::GroundControl);

        let peer1 = AuctioneerPeer {
            id: "auctioneer_1".to_string(),
            address: "192.168.1.100:8080".to_string(),
            status: PeerStatus::Active,
        };

        let peer2 = AuctioneerPeer {
            id: "auctioneer_2".to_string(),
            address: "192.168.1.101:8080".to_string(),
            status: PeerStatus::Degraded,
        };

        state.add_peer(peer1);
        state.add_peer(peer2);

        let active = state.get_active_peers();
        assert_eq!(active.len(), 1);
        assert_eq!(active[0], "auctioneer_1");
    }
}
