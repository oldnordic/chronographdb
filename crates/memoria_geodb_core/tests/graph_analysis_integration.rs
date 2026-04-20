//! Integration test for graph_analysis module exposure
//!
//! Verifies that all graph_analysis types are accessible from memoria_geodb_core

use memoria_geodb_core::{
    MemoriaDb, OpenMode,
    graph_analysis::{
        Communities, CommunityAlgorithm, LabelPropagation, Louvain,
        LouvainConfig, ChunkedLouvain, ChunkedStats,
        detect_spatial_communities,
    },
};

/// Test that Communities type is accessible and usable
#[test]
fn test_communities_type_accessible() {
    let communities = Communities::new(10);
    assert_eq!(communities.n_nodes(), 10);
    assert_eq!(communities.n_communities(), 10);

    // Check initial assignment (each node in own community)
    for i in 0..10 {
        assert_eq!(communities.get(i), i);
    }
}

/// Test that LabelPropagation algorithm is accessible
#[test]
fn test_label_propagation_accessible() {
    let lp = LabelPropagation::default_config();

    // Simple test data: two clear cliques
    let edges = vec![
        (0, 1, 1.0),
        (1, 2, 1.0),
        (2, 0, 1.0),  // Clique 1: 0,1,2
        (3, 4, 1.0),
        (4, 5, 1.0),
        (5, 3, 1.0),  // Clique 2: 3,4,5
    ];

    let communities = lp.detect_communities(6, edges.into_iter());
    assert_eq!(communities.n_nodes(), 6);
    // Should detect 2 communities (or possibly merge if bridge exists)
    assert!(communities.n_communities() >= 1);
}

/// Test that Louvain algorithm is accessible
#[test]
fn test_louvain_accessible() {
    let louvain = Louvain::default_config();

    let edges = vec![
        (0, 1, 1.0),
        (1, 2, 1.0),
        (2, 0, 1.0),
        (3, 4, 1.0),
        (4, 5, 1.0),
        (5, 3, 1.0),
    ];

    let communities = louvain.detect_communities(6, edges.into_iter());
    assert_eq!(communities.n_nodes(), 6);

    // Nodes 0,1,2 should be in same community
    let comm_0 = communities.get(0);
    assert_eq!(communities.get(1), comm_0);
    assert_eq!(communities.get(2), comm_0);
}

/// Test that ChunkedLouvain is accessible with 64-node default
#[test]
fn test_chunked_louvain_accessible() {
    let chunked = ChunkedLouvain::default();

    let edges = vec![
        (0, 1, 1.0),
        (1, 2, 1.0),
        (2, 0, 1.0),
    ];

    let (communities, stats) = chunked.detect_communities(3, edges.into_iter());
    assert_eq!(communities.n_nodes(), 3);
    assert_eq!(stats.chunk_size, 64); // Default chunk size
}

/// Test that detect_spatial_communities function is accessible
#[test]
fn test_detect_spatial_communities_accessible() {
    // Two spatial clusters
    let positions = vec![
        (0.0, 0.0, 0.0),
        (10.0, 0.0, 0.0),
        (0.0, 10.0, 0.0),
        (100.0, 0.0, 0.0),
        (110.0, 0.0, 0.0),
        (100.0, 10.0, 0.0),
    ];

    let communities = detect_spatial_communities(
        &positions,
        50.0,  // max_distance
        CommunityAlgorithm::LabelPropagation,
    );

    assert_eq!(communities.n_nodes(), 6);
    assert!(communities.n_communities() >= 1);

    // Check that cluster 1 nodes are together
    let comm_0 = communities.get(0);
    assert_eq!(communities.get(1), comm_0);
    assert_eq!(communities.get(2), comm_0);

    // Check that cluster 2 nodes are together
    let comm_3 = communities.get(3);
    assert_eq!(communities.get(4), comm_3);
    assert_eq!(communities.get(5), comm_3);

    // But cluster 1 and 2 should be different
    assert_ne!(comm_0, comm_3);
}

/// Test that MemoriaDb community detection methods work
#[test]
fn test_memoria_db_community_methods() {
    let temp = tempfile::tempdir().unwrap();
    let db_path = temp.path().join("test_db");

    let db = MemoriaDb::create(&db_path).unwrap();

    // Test data with two clear spatial clusters
    let positions = vec![
        (0.0, 0.0, 0.0),
        (10.0, 0.0, 0.0),
        (20.0, 0.0, 0.0),
        (1000.0, 0.0, 0.0),
        (1010.0, 0.0, 0.0),
        (1020.0, 0.0, 0.0),
    ];

    // Test fast path (Label Propagation)
    let communities_fast = db.detect_communities_fast(&positions, 50.0);
    assert_eq!(communities_fast.n_nodes(), 6);
    assert!(communities_fast.n_communities() >= 1);

    // Test quality path (Louvain)
    let communities_quality = db.detect_communities_quality(&positions, 50.0);
    assert_eq!(communities_quality.n_nodes(), 6);
    assert!(communities_quality.n_communities() >= 1);

    // Test with custom config (Label Propagation)
    let communities_custom = db.detect_communities_with_config(
        &positions,
        50.0,
        CommunityAlgorithm::LabelPropagation,
    );
    assert_eq!(communities_custom.n_nodes(), 6);

    // Test with custom config (Louvain with custom settings)
    let config = LouvainConfig::default();
    let communities_louvain = db.detect_communities_with_config(
        &positions,
        50.0,
        CommunityAlgorithm::Louvain(config),
    );
    assert_eq!(communities_louvain.n_nodes(), 6);
}

/// Test that ChunkedStats is accessible
#[test]
fn test_chunked_stats_accessible() {
    let chunked = ChunkedLouvain::with_chunk_size(128);

    let edges = vec![
        (0, 1, 1.0),
        (1, 2, 1.0),
    ];

    let (_communities, stats) = chunked.detect_communities(3, edges.into_iter());

    // Verify stats are populated
    assert_eq!(stats.chunk_size, 128);
    assert!(stats.n_chunks > 0);
}

/// Test modularity calculation on Communities
#[test]
fn test_communities_modularity() {
    let mut communities = Communities::new(4);

    // Put all nodes in same community
    for i in 0..4 {
        communities.set(i, 0);
    }
    communities.set_n_communities(1);

    // Complete graph
    let edges = vec![
        (0, 1, 1.0),
        (0, 2, 1.0),
        (0, 3, 1.0),
        (1, 2, 1.0),
        (1, 3, 1.0),
        (2, 3, 1.0),
    ];

    let q = communities.modularity(&edges);
    assert!(q.is_finite(), "Modularity should be finite");
}
