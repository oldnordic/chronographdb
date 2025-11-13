use std::sync::Arc;

use glam::Vec3;

use geographdb_prototype::acceleration::compute_backend::{CpuComputeBackend, DistanceMetric};
use geographdb_prototype::acceleration::compute_context::ComputeContext;
use geographdb_prototype::acceleration::gpu_layout::NodeSoABuffers;
use geographdb_prototype::storage::data_structures::{NodeRec, VERSION_COMMITTED};

fn sample_node(id: u64, x: f32, y: f32, z: f32) -> NodeRec {
    NodeRec {
        id,
        morton_code: 0,
        x,
        y,
        z,
        edge_off: 0,
        edge_len: 0,
        flags: 0,
        begin_ts: 0,
        end_ts: 0,
        tx_id: 0,
        visibility: VERSION_COMMITTED,
        _padding: [0; 7],
    }
}

#[test]
fn compute_context_distance_mask_matches_backend() {
    let backend = Arc::new(CpuComputeBackend::new());
    let context = ComputeContext::with_backend(backend.clone());
    let nodes = vec![
        sample_node(1, 0.0, 0.0, 0.0),
        sample_node(2, 3.0, 4.0, 0.0),
        sample_node(3, 10.0, 0.0, 0.0),
    ];
    let layout = NodeSoABuffers::from_nodes(&nodes);

    let mut mask = vec![0u8; layout.ids.len()];
    context
        .distance_mask(
            DistanceMetric::L2Squared,
            &layout,
            Vec3::ZERO,
            25.0,
            &mut mask,
        )
        .expect("distance filter");

    assert_eq!(mask, vec![1, 1, 0], "mask should mark near nodes");
}
