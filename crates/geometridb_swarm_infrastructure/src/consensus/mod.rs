//! Hardened Consensus for Swarm Infrastructure.
//!
//! Re-uses and wires the verified AdaptiveGame logic to SwarmNode.

pub use geographdb_prototype::consensus::simulation::{
    AdaptiveGame, GameConfig, GameResults, GameState,
};
pub use geographdb_prototype::consensus::situational::ConsensusMode;
