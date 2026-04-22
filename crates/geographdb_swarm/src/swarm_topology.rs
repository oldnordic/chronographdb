use crate::error::{Result, SwarmError};
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

pub type DroneId = String;

#[derive(Clone, Debug)]
pub struct PeerState {
    pub id: DroneId,
    pub status: PeerStatus,
    pub last_heartbeat: Instant,
    pub link_quality: LinkQuality,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PeerStatus {
    Active,
    Degraded,
    Offline,
}

#[derive(Clone, Copy, Debug)]
pub struct LinkQuality {
    pub packet_loss: f32,
    pub latency_ms: f32,
}

pub struct SwarmTopology {
    pub local_id: DroneId,
    pub peers: BTreeMap<DroneId, PeerState>,
    pub mesh: P2PMesh,
}

pub struct P2PMesh {
    pub heartbeat_interval: Duration,
    pub peer_timeout: Duration,
}

impl SwarmTopology {
    pub fn new(local_id: DroneId) -> Self {
        Self {
            local_id,
            peers: BTreeMap::new(),
            mesh: P2PMesh {
                heartbeat_interval: Duration::from_millis(500),
                peer_timeout: Duration::from_secs(1),
            },
        }
    }

    pub async fn discover_peers(&mut self) -> Result<()> {
        // Simulate peer discovery (in real implementation, this would use mDNS)
        self.peers.insert("drone_b".to_string(), PeerState {
            id: "drone_b".to_string(),
            status: PeerStatus::Active,
            last_heartbeat: Instant::now(),
            link_quality: LinkQuality { packet_loss: 0.0, latency_ms: 10.0 },
        });

        self.peers.insert("drone_c".to_string(), PeerState {
            id: "drone_c".to_string(),
            status: PeerStatus::Active,
            last_heartbeat: Instant::now(),
            link_quality: LinkQuality { packet_loss: 0.0, latency_ms: 15.0 },
        });

        Ok(())
    }

    pub fn list_peers(&self) -> BTreeSet<DroneId> {
        self.peers.keys().cloned().collect()
    }

    pub fn add_peer(&mut self, id: DroneId) {
        self.peers.insert(id.clone(), PeerState {
            id,
            status: PeerStatus::Active,
            last_heartbeat: Instant::now(),
            link_quality: LinkQuality { packet_loss: 0.0, latency_ms: 0.0 },
        });
    }

    pub fn check_heartbeats(&mut self) {
        let now = Instant::now();
        for peer in self.peers.values_mut() {
            if now.duration_since(peer.last_heartbeat) > self.mesh.peer_timeout {
                peer.status = PeerStatus::Degraded;
            }
        }
    }

    pub fn get_peer(&self, id: &str) -> Option<&PeerState> {
        self.peers.get(id)
    }

    pub async fn send_to(&self, peer_id: &str, _message: Vec<u8>) -> Result<()> {
        let peer = self.peers.get(peer_id)
            .ok_or_else(|| SwarmError::PeerUnreachable(peer_id.to_string()))?;

        if peer.status == PeerStatus::Offline {
            return Err(SwarmError::PeerUnreachable(peer_id.to_string()));
        }

        // Simulate sending (in real impl, use actual networking)
        Ok(())
    }

    pub async fn broadcast(&self, message: Vec<u8>) -> Result<()> {
        for peer_id in self.peers.keys() {
            self.send_to(peer_id, message.clone()).await?;
        }
        Ok(())
    }
}
