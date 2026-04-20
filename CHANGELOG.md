# Changelog

All notable changes to the GeoGraphDB swarm simulation will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased] - Storage Hardening Phase

### Added
- **Documentation Hardening**
  - `MANUAL.md` - Practical operator/developer manual
  - `docs/API.md` - Complete public API reference
  - `docs/ARCHITECTURE.md` - System architecture documentation
  - `docs/INVARIANTS.md` - Engineering invariants and contracts
  - `docs/ALGORITHMS.md` - Algorithm inventory from code
  - `docs/BENCHMARKS.md` - Benchmark documentation with measurements

- **KV Cache Store Concurrent Read Support**
  - Internal `RwLock` for metadata enables concurrent-safe reads
  - `get_block`, `read_block_payload`, `query_kv_for_sequence` are thread-safe
  - 4-thread concurrent read tests passing
  - Documented 13.8x contention factor for same-sequence hotspot access

- **Integration Tests for Concurrent Access**
  - `test_geograph_api_exposes_kv_cache_store` - Verifies API exposure
  - `test_geograph_properties_concurrent_access` - Concurrent property reads
  - `test_geograph_api_uses_store_methods_for_counts` - API layer alignment

- **KV Contention Benchmarks**
  - `benches/kv_contention_benchmarks.rs` - Dedicated contention benchmark
  - Single-thread baseline: ~9 µs per 10-block cycle
  - 4-thread concurrent same-sequence: ~127 µs (13.8x contention)

### Fixed
- **BlobStore Hang Fixed**
  - Lock shadowing bug in `store()` resolved
  - Explicit `drop(header)` before re-acquiring lock
  - All 15 BlobStore tests passing

- **CFG Telemetry Test Stabilization**
  - `record_build_failed()` now increments `cfg_build_total` before failed count
  - Fixes `build_failure_rate()` calculation
  - All 8 telemetry tests deterministic

- **GC Logic Fixes**
  - Initial blob `ref_count` changed from 1 to 0 (unreferenced by default)
  - Tombstoning check fixed: `size == 0 && compressed_size == 0`
  - File initialization ensures minimum sizes for mmap

### Changed
- **GeoGraph API Simplification**
  - Removed unnecessary `Arc::get_mut()` for property storage
  - Direct `self.store.store_node_properties()` call (takes `&self`)
  - Enables concurrent property storage without serialization

- **Store API Alignment**
  - Added `node_count()` and `edge_count()` public methods
  - GeoGraph API now uses Store methods instead of direct `storage_manager` access
  - Proper layering: API → Store → internal manager

- **KV Cache Store API**
  - `kv_cache_store()` returns `&Arc<KvCacheStore>` (no outer Mutex)
  - Internal `RwLock` provides concurrent-safe reads
  - Write operations remain `&mut self` by design

### Technical Debt
- One ignored test in `storage/edge_store.rs` (deadlock under parallel test run)
- One ignored test in `lib.rs` (backend temporal filtering requires SIMD)
- `perf::auto_tuner` test assumes CPU count ≥ 2 (fails on single-CPU)

## [0.7.0] - 2026-02-26

### Added
- **Physics Validation Infrastructure** - Regression-guarded orbital mechanics
  - `src/physics_validation.rs` - Validation registry with JSON persistence
  - `tests/physics_validation_test.rs` - CI test that fails build if physics regresses
  - `examples/mars_validation.rs` - Earth-Mars Hohmann transfer validation
  - Comparison against poliastro reference: **0.047% Δv error, 0.005% TOF error**
  - Validation thresholds: Δv < 1.0%, TOF < 1.0%, SMA < 1.0%, Ecc < 0.01
  - Persistent storage to `./data/validation/mars_validation_history.json`
  - Regression detection across runs
- **Debris Avoidance Demo** (`debris_avoidance.rs`) - Industry-serious decision kernel
  - **Covariance-based uncertainty**: 3D ellipsoids with full 6-component covariance matrix
  - **Multi-threat prioritization**: BinaryHeap priority queue with CRITICAL > HIGH > MODERATE > LOW
  - **Mission fuel tracking**: Rocket equation integration (Δv = g₀·Isp·ln(m₀/mf))
  - **Monte Carlo validation**: 100-sample perturbation sweep with 95% pass threshold
  - **Deterministic runtime bounds**: O(n_debris × n_primitives) where n_primitives = 5 (constant)
  - Measured: 0.14ms actual / 1.65ms worst-case bound (11.9× safety margin)
  - Real-time capable: < 100ms threshold for flight software integration
  - Maneuver primitives: Prograde, Retrograde, RadialOut, RadialIn, Normal
- **Asteroid Autonomy Proof Demo** (`asteroid_autonomy_proof.rs`) - Research-grade autonomy simulation
  - **Claim**: Swarm operates autonomously when Earth is unreachable (20-min light-speed delay)
  - **Hardware profiles**: RAD750 (200MHz), ARM Cortex-M7 (400MHz), Desktop baseline (3GHz)
  - **Realistic timing**: Hardware-anchored cycle counts + measured computation
    - RAD750: 39.4μs avg, 75μs worst-case
    - Cortex-M7: 8.4μs avg, 15μs worst-case
  - **Proper λ₂ computation**: Power iteration method (100 iterations, 1e-6 convergence)
  - **Covariance uncertainty**: 3D position tracking with Mahalanobis-weighted triangulation
  - **Sensor noise models**: Gaussian range finder (50cm 1σ), IMU drift (1cm/s 1σ)
  - **Energy constraints**: Battery tracking (30-50Wh capacity, 15W active drain)
  - **Results (RAD750)**: 30M× faster than Earth, 70% survival, λ₂=4.73 (connected)
  - **Reproducible outputs**: JSON per run with hardware/timestamp/seed
  - **Usage**: `cargo run --example asteroid_autonomy_proof --release -- --hardware rad750`
  - **Time-series recording**: Frame-by-frame state capture for visualization
    - `timeseries_*.json` contains 240 frames with full drone/threat state
    - Includes position, estimate, covariance, battery, neighbors per drone
    - Visualization via Python VisPy (`visualize_autonomy.py`)
    - Interactive controls: Space (pause/play), ←/→ (step), R (reset)
- **Visualization** (`visualize_autonomy.py`) - 3D GPU-accelerated animation
  - Drone positions with category-based colors (Base, Relay, Miner, Surveyor)
  - Real-time communication link visualization
  - Threat indicators with severity-based coloring and pulsing effects
  - λ₂ connectivity metric display
  - Battery and connectivity status overlay
  - Camera: turntable controls for 3D navigation
  - **Requirements**: `pip install visPy PySide6 numpy`
- **Documentation**
  - `docs/PHYSICS_MODEL.md` - Orbital mechanics model declaration (two-body, patched conics)
  - `docs/PROJECT_VISION_AND_STRATEGY.md` - Strategic vision for autonomous space operations
  - Constants sourced from JPL DE440, units declaration (km, s, km/s, m/s for Δv)

### Changed
- Physics validation now guards the codebase against orbital mechanics regressions
- All autonomy demos now trace back to validated physics core

## [0.6.0] - 2026-02-26

### Added
- **Obstacle Avoidance Demo** (`obstacle_avoidance.rs`) - CV-based swarm navigation
  - Multi-modal sensor fusion (camera, lidar, sonar) with noise simulation
  - Obstacle types: StaticBuilding (🏢), MovingVehicle (🚗), Bird (🐦), Tree (🌳)
  - Velocity estimation and collision prediction
  - Swarm-wide obstacle sharing via GeoGraphDB
  - Safety corridor analysis for communication links
  - λ₂-aware re-routing to maintain connectivity
  - Persistent storage for obstacle observations and drone snapshots
  - Monte Carlo analysis for statistical confidence bounds
  - Top-down ASCII visualization with risk indicators
  - CLI flags: `--drones <n>`, `--obstacles <n>`, `--sensor-range <m>`, `--duration <sec>`, `--monte-carlo <n>`, `--no-storage`, `--db-path <path>`

## [0.5.0] - 2026-02-26

### Added
- **Asteroid Mining Swarm Demo** (`asteroid_swarm.rs`) - Peaceful civilian space operations
  - Irregular asteroid geometry with occlusion simulation
  - Node types: Miners (⛏), Relays (📡), Surveyors (🔭), Base (🏠)
  - State tracking: pose, fuel, battery, thermal, storage fill
  - Resource map with multiple material types (H₂O, Pt, Ni, Fe, REE)
  - Shadow zone visualization showing occluded nodes
  - Adaptive degree cap recommendations based on λ₂
  - Control recommendations for relay positioning
- **Asteroid Swarm Persistent Edition** (`asteroid_swarm_persistent.rs`) - Database integration
  - Monte Carlo analysis mode with statistical confidence bounds
  - Demonstrates GeoGraphDB persistent storage (nodes.dat, edges.csr, octree.idx, store.wal)
  - In-memory statistical analysis with regime classification probabilities
  - Histogram visualization of λ₂ distribution across runs
  - Future work: Property-based querying for historical analysis
- **Persistent Storage Integration** across all demos
  - `asteroid_swarm.rs` - Monte Carlo mode with `--monte-carlo <n>`
  - `iss_tracker.rs` - Tracking snapshots with `--db-path <path>`
  - `iss_routing_advanced.rs` - LOS windows and handoff storage
  - Shared storage utilities in `shared_storage.rs`
  - CLI flags: `--no-storage`, `--db-path <path>`
  - Enables replay and analysis of satellite visibility patterns
  - Enables statistical analysis of network topology over multiple runs
- **GPS-Denied Navigation Demo** (`gps_denied_navigation.rs`) - Swarm navigation without GPS
  - Dead reckoning from velocity and IMU data
  - Relative positioning from neighboring drones
  - Sensor fusion combining GPS, dead reckoning, and neighbor constraints
  - Position uncertainty visualization with confidence metrics
  - Shows how λ₂ (swarm connectivity) directly impacts navigation accuracy
  - Monte Carlo analysis for statistical confidence bounds
  - `asteroid_swarm.rs` - Monte Carlo mode with `--monte-carlo <n>`
  - `iss_tracker.rs` - Tracking snapshots with `--db-path <path>`
  - `iss_routing_advanced.rs` - LOS windows and handoff storage
  - Shared storage utilities in `shared_storage.rs`
  - CLI flags: `--no-storage`, `--db-path <path>`
  - Enables replay and analysis of satellite visibility patterns
  - Enables statistical analysis of network topology over multiple runs
- **Unified CLI** across all ISS routing examples with shared flags
  - `--stations <path>` - Custom stations.json file
  - `--mask-deg <degrees>` - Minimum elevation angle (default: 10)
  - `--horizon <seconds>` - Prediction horizon (default: 3600)
  - `--tick-ms <ms>` - Update interval for tracking (default: 1000)
  - `--help` - Show help message
- **Validation banner** per example showing:
  - Data source (Open-Notify API vs CelesTrak TLE vs Built-in)
  - Accuracy note (~1km snapshot vs ~10km Kepler)
  - Current configuration (mask, horizon, stations)
  - Current timestamp
- **ISS Tracker Demo** (`iss_tracker.rs`) - Visual real-time satellite communication demo
- **Advanced ISS Routing** (`iss_routing_advanced.rs`) with TLE propagation
- TLE (Two-Line Element) orbital data fetching from CelesTrak
- Keplerian orbit propagation for satellite position prediction
- Predictive LOS (Line-of-Sight) windows up to 60 minutes ahead
- Handoff opportunity detection with overlap analysis
- ECI (Earth-Centered Inertial) to ECEF (Earth-Centered Earth-Fixed) coordinate conversion
- GMST (Greenwich Mean Sidereal Time) calculation for Earth rotation
- Ground station network with 27 worldwide stations
- **ASCII world map** with live ISS position and station visibility
- **Connectivity timeline** showing upcoming LOS windows visually
- **Predictive route planner** with maximum overlap margin selection
- Time-window routing instead of instant routing
- **Accuracy documentation** explaining Kepler vs SGP4 tradeoffs

### Changed
- Improved position accuracy using orbital mechanics instead of snapshot API
- System now predicts satellite visibility BEFORE connections are established
- Route selection prioritizes stability over instantaneous latency
- All ISS examples now share `iss_config.rs` module for consistency

## [0.4.1] - 2025-02-26

### Added
- **Hysteresis dead zone** for adaptive topology control
- Wider threshold gap (0.65 to 0.95) prevents oscillation
- 30% stable zone where system maintains current cap

### Changed
- Adaptive thresholds: `λ₂ < 0.65` → expand, `λ₂ > 0.95` → save (was 0.7/0.9)
- Improved stability logging shows "stable zone" status

### Fixed
- Bang-bang control oscillation in adaptive mode
- System now stays stable at cap=10 when λ₂ is in 0.65-0.95 range

## [0.4.0] - 2025-02-26

### Added
- **Adaptive topology control** with λ₂-based degree cap adjustment
- `max_neighbors=999` enables self-regulating mode
- Dynamic cap adjustment: expand (14) / maintain (10) / save (8)
- Config-driven experimentation (no recompilation needed)

### Changed
- `examples/swarm_config.txt` for parameter tuning
- `examples/swarm_config.rs` for config parsing

## [0.3.0] - 2025-02-26

### Added
- **Configuration file system** - edit parameters without touching code
- `num_agents`, `comm_range`, `world_size`, `obstacle_count`, `max_neighbors`
- Config file loaded at startup from `examples/swarm_config.txt`

### Changed
- Removed hardcoded constants in favor of config-driven values
- Banner shows "CONFIG FILE" mode when using config

## [0.2.2] - 2025-02-26

### Added
- **Three-regime classification**: Subcritical, Near-Critical, Dense Supercritical
- **Algebraic connectivity (λ₂)** tracking via Fiedler value approximation
- **Bridge edge detection** - edges whose removal increases component count
- **Bridge ratio metric** - bridge_edges / total_edges
- **Largest component ratio** - giant_component_size / n

### Changed
- Enhanced percolation view with bridge edge analysis section
- Real-time header shows regime classification, λ₂, bridge %

## [0.2.0] - 2025-02-26

### Added
- **Percolation theory analysis** with phase transition detection
- **NetworkDensity modes**: Sparse, Percolation, Dense
- Centrality computation (degree, betweenness)
- Articulation point detection (critical relay nodes)
- k-NN proximity graphs for local coordination
- Connected components monitoring
- Component count tracking over time
- Robustness testing (simulated hub failure)
- Comprehensive audit logging

### Changed
- Swarm simulation now runs in automatic demo mode
- Cycles through 8 visualization views every 20 frames

## [0.1.0] - Initial Release

### Added
- Basic swarm simulation with 100 autonomous agents
- 3D spatial positioning with random initialization
- Collision avoidance using simple repulsion
- P2P message passing between agents
- Real-time visualization with agent positions
- Obstacle generation and avoidance

---

## Version Summary

| Version | Date | Key Features |
|---------|------|--------------|
| 0.1.0 | 2025-02-20 | Basic swarm simulation |
| 0.2.0 | 2025-02-26 | Percolation analysis, centrality, articulation points |
| 0.2.2 | 2025-02-26 | Three-regime classification, λ₂, bridge edges |
| 0.3.0 | 2025-02-26 | Config file system |
| 0.4.0 | 2025-02-26 | Adaptive topology control |
| 0.4.1 | 2025-02-26 | Hysteresis stability |
| 0.5.0 | 2026-02-26 | Persistent storage, GPS-denied navigation, ISS routing |
| 0.6.0 | 2026-02-26 | CV-based obstacle avoidance |
| 0.7.0 | 2026-02-26 | Physics validation, debris avoidance, asteroid autonomy proof |

---

## Test Results Summary

| Configuration | n | r | cap | k | λ₂ | Edges | Status |
|--------------|---|---|-----|---|----|----|--------|
| SPARSE | 100 | 150m | 0 | 1.1 | <0.1 | ~55 | Fragmented |
| PERCOLATION | 100 | 230m | 0 | 5.0 | ~0.3 | ~250 | Near threshold |
| DENSE | 100 | 300m | 0 | 7.3 | 0.38 | ~365 | Dense supercritical |
| KNEE | 150 | 300m | 0 | 12.3 | 1.02 | ~927 | Optimal |
| OVERKILL | 200 | 300m | 0 | 14.8 | 1.09 | ~1479 | Diminishing returns |
| FIXED CAP | 200 | 300m | 12 | 11.1 | 0.83 | ~1110 | -25% edges |
| ADAPTIVE | 200 | 300m | 999* | 10.1 | 0.7† | ~1010 | Self-regulating |

* Adaptive mode oscillates: cap=10-14 based on λ₂ with hysteresis
† λ₂ ranges 0.66-0.88 (self-regulating with dead zone 0.65-0.95)
