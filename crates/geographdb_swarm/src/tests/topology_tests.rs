use super::super::swarm_topology::*;
use std::time::Duration;

#[tokio::test]
async fn test_peer_discovery_finds_all_peers() {
    let mut topology = SwarmTopology::new("drone_a".to_string());

    // Simulate peer discovery
    topology.discover_peers().await.unwrap();

    let peers = topology.list_peers();
    assert!(peers.len() >= 2, "Should discover at least 2 peers");
}

#[test]
fn test_heartbeat_timeout_marks_peer_degraded() {
    let mut topology = SwarmTopology::new("drone_a".to_string());

    // Add peer
    topology.add_peer("drone_b".to_string());

    // Simulate heartbeat timeout
    std::thread::sleep(Duration::from_millis(1100));
    topology.check_heartbeats();

    let peer_b = topology.get_peer("drone_b").unwrap();
    assert_eq!(peer_b.status, PeerStatus::Degraded);
}
