# Urban Drone Navigation - Data Ingestion Module Design

**Date:** 2026-04-20
**Status:** Design Draft
**Phase:** 1 of 4 (Data Ingestion)

---

## Goal

Create a robust pipeline that transforms OpenStreetMap XML data into 3D building volumes stored in GeoMetriDB's octree, enabling drone navigation through real city environments.

**Success Criteria:**
- Load and visualize a real city block (San Francisco SOMA or similar)
- Buildings stored as 3D volumes with accurate footprints
- GeoMetriDB octree spatial index built automatically
- Terminal ASCII visualization for engineering validation
- Configurable test areas (synthetic/real/campus)

---

## Architecture Overview

```
CLI Entry Point (cargo run --example urban_drone --area sf-soma --blocks 4)
        │
        ├─── Synthetic Generator ──────┐
        │                               │
        ├─── OSM Parser (XML) ──────────┼──► Coordinate Converter (lat/lon → meters)
        │                               │               │
        └─── Campus Generator ─────────┘               │
                                                        ▼
                                            Building Extruder (2D + height → 3D AABB)
                                                        │
                                                        ▼
                                            GeoMetriDB Ingestor (nodes + octree)
                                                        │
                                                        ▼
                                            Validation & Metrics (ASCII map, stats)
```

---

## Components

### 1. OSM Parser (`osm_import::OSMParser`)

**File:** `crates/geographdb_prototype/src/osm_import/parser.rs`

**Responsibility:** Parse OpenStreetMap XML files and extract building elements

**Interface:**
```rust
pub struct OSMParser {
    file_path: String,
}

impl OSMParser {
    pub fn from_file(path: &str) -> Result<Self>;
    pub fn parse(&mut self) -> Result<Vec<OSMBuilding>>;
}

pub struct OSMBuilding {
    pub id: u64,
    pub footprint: Vec<(f64, f64)>, // (lat, lon) vertices
    pub tags: HashMap<String, String>, // height, levels, building type
}
```

**Dependencies:** `quick_xml` crate

**Error Handling:**
- Malformed XML → `ImportError::MalformedXML` with line number
- Missing required tags → Skip building, log warning
- Unclosed polygon → Skip building, log error

---

### 2. Coordinate Converter (`coord::LocalProjection`)

**File:** `crates/geographdb_prototype/src/coord/projection.rs`

**Responsibility:** Convert lat/lon to local Cartesian meters using equirectangular projection

**Interface:**
```rust
pub struct LocalProjection {
    origin_lat: f64,
    origin_lon: f64,
}

impl LocalProjection {
    pub fn new(origin_lat: f64, origin_lon: f64) -> Self;
    pub fn latlon_to_meters(&self, lat: f64, lon: f64) -> (f32, f32);
    pub fn meters_to_latlon(&self, x: f32, y: f32) -> (f64, f64);
    pub fn from_bounds(buildings: &[OSMBuilding]) -> Self;
}
```

**Formulas:**
- `x = (lon - origin_lon) × 111320 × cos(origin_lat)`
- `y = (lat - origin_lat) × 110540`

**Error Handling:**
- Invalid lat/lon (outside ±90°/±180°) → `ImportError::InvalidCoordinate`

---

### 3. Building Extruder (`buildings::BuildingExtruder`)

**File:** `crates/geographdb_prototype/src/buildings/extruder.rs`

**Responsibility:** Convert 2D footprints + height metadata into 3D volumes with AABB

**Interface:**
```rust
pub struct Building3D {
    pub id: u64,
    pub footprint: Vec<Vec3>, // Local meters
    pub aabb: (Vec3, Vec3),   // (min, max) bounding box
    pub height_meters: f32,
    pub ground_elevation: f32,
}

pub struct BuildingExtruder {
    projection: LocalProjection,
}

impl BuildingExtruder {
    pub fn new(projection: LocalProjection) -> Self;
    pub fn extrude(&self, osm_building: OSMBuilding, elevation: f32) -> Result<Building3D>;
    pub fn extract_height(&self, tags: &HashMap<String, String>) -> f32;
}
```

**Height Extraction Priority:**
1. `height=*` tag in meters
2. `building:levels=*` × 3 meters per level
3. Default 10 meters

**Error Handling:**
- Empty footprint → `ImportError::InvalidGeometry`
- Height < 0 → Clamp to 0
- Non-simple polygon → Simplify to convex hull

---

### 4. GeoMetriDB Ingestor (`ingestor::OctreeIngestor`)

**File:** `crates/geographdb_prototype/src/ingestor/osm_ingestor.rs`

**Responsibility:** Insert 3D buildings into GeoMetriDB with proper spatial indexing

**Interface:**
```rust
pub struct OctreeIngestor<'a> {
    db: &'a mut GeoGraph,
}

impl<'a> OctreeIngestor<'a> {
    pub fn new(db: &'a mut GeoGraph) -> Self;
    pub fn insert_building(&mut self, building: &Building3D) -> Result<u64>;
    pub fn insert_aabb_property(&mut self, node_id: u64, aabb: &(Vec3, Vec3));
    pub fn insert_footprint_property(&mut self, node_id: u64, footprint: &[Vec3]);
    pub fn build_octree(&mut self) -> Result<OctreeStats>;
}

pub struct OctreeStats {
    pub nodes: usize,
    pub depth: usize,
    pub building_count: usize,
}
```

**Storage Format:**
```rust
// Node properties stored in GeoMetriDB
{
    "type": "building",
    "building_id": "12345",
    "aabb_min": "120.0,675.0,12.5",  // Fast collision detection
    "aabb_max": "130.0,685.0,57.5",
    "footprint": "[[120.0,675.0,12.5], [130.0,685.0,12.5], ...]",  // Accurate display
    "height_meters": "45.0",
    "ground_elevation": "12.5"
}
```

**Dependencies:** `geographdb_prototype::GeoGraph`

**Error Handling:**
- Insertion failure → `ImportError::StorageFailure`
- Duplicate building_id → Update existing

---

### 5. Synthetic Generator (`synthetic::GridGenerator`)

**File:** `crates/geographdb_prototype/src/synthetic/grid.rs`

**Responsibility:** Generate deterministic synthetic city blocks for testing

**Interface:**
```rust
pub struct GridConfig {
    pub blocks_x: usize,     // Default: 4
    pub blocks_y: usize,     // Default: 4
    pub block_size: f32,     // Default: 100m
    pub building_gap: f32,   // Default: 10m
    pub building_height_range: (f32, f32), // Default: (10m, 50m)
}

impl Default for GridConfig {
    fn default() -> Self;
}

pub struct GridGenerator {
    rng: StdRng,
}

impl GridGenerator {
    pub fn new(seed: u64) -> Self;
    pub fn generate(&mut self, config: &GridConfig) -> Vec<Building3D>;
}
```

**Dependencies:** `rand` crate (for seeded RNG)

---

### 6. Validation & Metrics (`validate::CityValidator`)

**File:** `crates/geographdb_prototype/src/validate/city_validator.rs`

**Responsibility:** Validate imported data and report statistics

**Interface:**
```rust
pub struct IngestionMetrics {
    pub total_buildings: usize,
    pub avg_height_meters: f32,
    pub max_height_meters: f32,
    pub total_footprint_vertices: usize,
    pub aabb_coverage_ratio: f32,    // AABB volume vs footprint volume
    pub bounds: (Vec3, Vec3),        // City bounds in meters
}

pub struct CityValidator;

impl CityValidator {
    pub fn new() -> Self;
    pub fn validate(&self, buildings: &[Building3D]) -> Result<IngestionMetrics>;
    pub fn check_aabb_accuracy(&self, buildings: &[Building3D]) -> f32;
    pub fn print_ascii_map(&self, buildings: &[Building3D], bounds: (Vec3, Vec3));
}
```

**Validation Checks:**
- No degenerate buildings (height = 0, single vertex)
- All vertices within city bounds
- AABB contains footprint (accuracy > 95%)

**ASCII Map Format:**
```
    TOP-DOWN VIEW (X-Y plane at ground level):
    ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
    Y↑
    30│    ·   ·   ·   █   █   ·   ·   ·
    25│    ·   █   █   █   █   █   █   ·
    20│    ·   █   █   █   █   █   █   ·
    15│    █   █   █   █   █   █   █   █
    10│    █   █   █   █   █   █   █   █
     5│    ·   █   █   █   █   █   █   ·
     0│    ·   ·   ·   █   █   ·   ·   ·
       └─────────────────────────────────────────→ X
       0    5   10   15   20   25   30   35   40

    Legend: █ = Building | · = Empty space
```

---

## Data Flow

### Main Pipeline Entry Point

**File:** `crates/geographdb_prototype/examples/urban_drone.rs`

```rust
use anyhow::Result;
use geographdb_prototype::{
    ingestor::OctreeIngestor,
    osm_import::OSMParser,
    buildings::BuildingExtruder,
    synthetic::GridGenerator,
    validate::CityValidator,
    coord::LocalProjection,
    GeoGraph,
};

struct Config {
    area: AreaType,
    db_path: String,
    osm_file: Option<String>,
    synthetic_config: GridConfig,
}

enum AreaType {
    Synthetic,
    Real,
    Campus,
}

fn main() -> Result<()> {
    let config = Config::parse()?;

    // 1. Generate or load buildings
    let buildings = match config.area {
        AreaType::Synthetic => {
            let mut generator = GridGenerator::new(42); // Seeded
            generator.generate(&config.synthetic_config)?
        }
        AreaType::Real => {
            let osm_data = std::fs::read_to_string(&config.osm_file.unwrap())?;
            let parser = OSMParser::from_file(&config.osm_file.unwrap())?;
            let osm_buildings = parser.parse()?;

            let projection = LocalProjection::from_bounds(&osm_buildings);
            let extruder = BuildingExtruder::new(projection);
            let elevation = 0.0; // TODO: SRTM or default

            osm_buildings.into_iter()
                .map(|b| extruder.extrude(b, elevation))
                .collect::<Result<Vec<_>>>()?
        }
        AreaType::Campus => {
            generate_campus_layout(&config)?
        }
    };

    // 2. Open GeoMetriDB
    let mut db = GeoGraph::open(&config.db_path)?;
    let mut ingestor = OctreeIngestor::new(&mut db);

    // 3. Ingest buildings
    for building in &buildings {
        let node_id = ingestor.insert_building(building)?;
        if building.id % 10 == 0 {
            println!("Inserted building {} as node {}", building.id, node_id);
        }
    }

    // 4. Build octree spatial index
    let stats = ingestor.build_octree()?;
    println!("\nOctree built: {} nodes, depth {}", stats.nodes, stats.depth);

    // 5. Validate and visualize
    let validator = CityValidator::new();
    let metrics = validator.validate(&buildings)?;
    validator.print_ascii_map(&buildings, metrics.bounds);

    // 6. Print metrics
    println!("\n╔════════════════════════════════════════════════════════════╗");
    println!("║              INGESTION COMPLETE                             ║");
    println!("╠════════════════════════════════════════════════════════════╣");
    println!("║  Total buildings:     {:38} ║", metrics.total_buildings);
    println!("║  Avg height:          {:38.1} ║", metrics.avg_height_meters);
    println!("║  Max height:          {:38.1} ║", metrics.max_height_meters);
    println!("║  AABB accuracy:       {:36.1}% ║", metrics.aabb_coverage_ratio * 100.0);
    println!("║  Footprint vertices:  {:38} ║", metrics.total_footprint_vertices);
    println!("╚════════════════════════════════════════════════════════════╝");

    Ok(())
}
```

### Coordinate Conversion Example

```
Input (OSM Building):
  id: 12345
  footprint: [(37.7749, -122.4194), (37.7750, -122.4193), (37.7750, -122.4194), (37.7749, -122.4194)]
  tags: { "building": "yes", "height": "45", "levels": "15" }

↓ LocalProjection::latlon_to_meters() (origin: 37.7749, -122.4194)

Local Meters:
  footprint: [(0.0, 0.0), (11.1, 11.0), (11.1, 0.0), (0.0, 11.0)]

↓ BuildingExtruder::extrude() (height: 45m, elevation: 12.5m)

Building3D:
  id: 12345
  footprint: Vec3[(0.0, 0.0, 12.5), (11.1, 11.0, 12.5), (11.1, 0.0, 12.5), (0.0, 11.0, 12.5)]
  aabb: (Vec3(0.0, 0.0, 12.5), Vec3(11.1, 11.0, 57.5))
  height_meters: 45.0
  ground_elevation: 12.5
```

---

## CLI Interface

```bash
# Synthetic grid (default)
cargo run --example urban_drone -- --area synthetic --blocks 4

# Real OSM data
cargo run --example urban_drone -- --area real --osm-file data/sf_soma.osm

# Campus layout
cargo run --example urban_drone -- --area campus

# Custom synthetic config
cargo run --example urban_drone -- \
    --area synthetic \
    --blocks-x 6 --blocks-y 6 \
    --block-size 150 \
    --building-height 10:80

# Database path
cargo run --example urban_drone -- --db-path ./data/urban_city
```

---

## Error Handling

All errors use `anyhow::Result<T>` with context propagation:

```rust
use anyhow::{Result, Context};

#[derive(Debug)]
pub enum ImportError {
    MalformedXML { line: usize, message: String },
    InvalidCoordinate { value: f64, field: String },
    InvalidGeometry { building_id: u64, reason: String },
    StorageFailure { building_id: u64, message: String },
}
```

**Recovery Strategies:**
- **Malformed XML** → Skip building, log warning: `⚠ Skipping building #123: malformed XML at line 45`
- **Missing height tag** → Use fallback (levels × 3m → default 10m)
- **Invalid geometry** → Skip building, increment error counter
- **Storage failure** → Abort ingestion, report partial success (e.g., "Loaded 45/50 buildings")

**Exit Codes:**
- `0` = Success
- `1` = CLI argument error
- `2` = File not found
- `3` = Parsing error (show building ID and line number)
- `4` = Storage error

---

## Testing Strategy

### Unit Tests (Per Module)

**File:** `crates/geographdb_prototype/src/coord/projection.rs`

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_coordinate_conversion_roundtrip() {
        let proj = LocalProjection::new(37.7749, -122.4194);
        let (lat, lon) = (37.7750, -122.4193);
        let (x, y) = proj.latlon_to_meters(lat, lon).unwrap();
        let (lat2, lon2) = proj.meters_to_latlon(x, y).unwrap();
        assert!((lat - lat2).abs() < 0.0001);
        assert!((lon - lon2).abs() < 0.0001);
    }

    #[test]
    fn test_invalid_coordinates() {
        let proj = LocalProjection::new(37.7749, -122.4194);
        let result = proj.latlon_to_meters(91.0, -122.4193); // Invalid lat
        assert!(result.is_err());
    }
}
```

**File:** `crates/geographdb_prototype/src/buildings/extruder.rs`

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_aabb_contains_footprint() {
        let building = create_test_building();
        let aabb = building.aabb;
        for vertex in &building.footprint {
            assert!(vertex.x >= aabb.0.x && vertex.x <= aabb.1.x);
            assert!(vertex.y >= aabb.0.y && vertex.y <= aabb.1.y);
            assert!(vertex.z >= aabb.0.z && vertex.z <= aabb.1.z);
        }
    }

    #[test]
    fn test_height_extraction_priority() {
        let mut tags = HashMap::new();
        tags.insert("height".to_string(), "25".to_string());
        tags.insert("building:levels".to_string(), "5".to_string());
        let height = BuildingExtruder::extract_height(&tags);
        assert_eq!(height, 25.0); // height tag wins
    }

    #[test]
    fn test_height_fallback_to_levels() {
        let mut tags = HashMap::new();
        tags.insert("building:levels".to_string(), "7".to_string());
        let height = BuildingExtruder::extract_height(&tags);
        assert_eq!(height, 21.0); // 7 levels × 3m
    }

    #[test]
    fn test_height_default() {
        let tags = HashMap::new();
        let height = BuildingExtruder::extract_height(&tags);
        assert_eq!(height, 10.0); // Default
    }
}
```

### Integration Tests

**File:** `tests/urban_ingestion_integration.rs`

```rust
use geographdb_prototype::{
    synthetic::GridGenerator,
    ingestor::OctreeIngestor,
    validate::CityValidator,
    GeoGraph,
};

#[test]
fn test_synthetic_grid_ingestion() {
    let config = GridConfig {
        blocks_x: 2,
        blocks_y: 2,
        ..Default::default()
    };
    let mut generator = GridGenerator::new(42);
    let buildings = generator.generate(&config);
    assert_eq!(buildings.len(), 4); // 2×2 blocks

    let mut db = GeoGraph::open_in_memory()?;
    let mut ingestor = OctreeIngestor::new(&mut db);
    for building in &buildings {
        ingestor.insert_building(building).unwrap();
    }
    let stats = ingestor.build_octree().unwrap();
    assert_eq!(stats.building_count, 4);
}

#[test]
fn test_osm_real_data_ingestion() {
    // Use bundled test OSM file
    let osm_data = include_str!("../test_data/sf_tiny_block.osm");
    let parser = OSMParser::from_str(osm_data).unwrap();
    let buildings = parser.parse().unwrap();
    assert!(buildings.len() > 0);

    // Validate all buildings have valid AABB
    for building in &buildings {
        assert!(building.aabb.0.x < building.aabb.1.x);
        assert!(building.aabb.0.y < building.aabb.1.y);
        assert!(building.aabb.0.z < building.aabb.1.z);
    }

    // Validate all buildings have reasonable heights
    for building in &buildings {
        assert!(building.height_meters > 0.0);
        assert!(building.height_meters < 500.0); // No 5km buildings
    }
}
```

### Validation Tests

**File:** `tests/urban_validation.rs`

```rust
#[test]
fn test_ascii_map_rendering() {
    let buildings = load_test_city();
    let validator = CityValidator::new();

    // Capture stdout
    let mut output = Vec::new();
    validator.print_ascii_map(&buildings, /* to output */);

    let output_str = String::from_utf8(output).unwrap();
    assert!(output_str.contains('█')); // Building marker
    assert!(output_str.contains('·')); // Empty space
    assert!(output_str.contains("X-Y plane")); // Header
}
```

---

## Dependencies

### New Crate Dependencies (add to `Cargo.toml`)

```toml
[dependencies]
# XML parsing (pure Rust)
quick-xml = "0.31"

# Encoding for special characters
percent-encoding = "2.3"

# Seeded RNG for deterministic synthetic generation
rand = "0.8"
rand_chacha = "0.3"

# HTTP client for Overpass API (optional, later phase)
reqwest = { version = "0.12", optional = true }
```

### Existing Dependencies (already in GeoMetriDB)

- `glam` - Vec3 type for 3D coordinates
- `anyhow` - Error handling
- `geographdb_prototype` - GeoGraph API

---

## Success Metrics

**Phase 1 Success Criteria:**
1. ✅ Load synthetic 4×4 block grid in <1 second
2. ✅ Parse real OSM file (SF SOMA, 100-500 buildings) in <5 seconds
3. ✅ All buildings inserted into GeoMetriDB with valid AABB
4. ✅ Octree built successfully (depth < 10 for 500 buildings)
5. ✅ ASCII map renders correctly (buildings visible, bounds correct)
6. ✅ AABB accuracy > 95% (AABB volume vs footprint volume)
7. ✅ Zero storage errors (all insertions succeed)

**Performance Targets:**
- Coordinate conversion: <1µs per vertex
- Building extrusion: <10µs per building
- GeoMetriDB insertion: <100µs per building (your benchmarks prove this)
- Total ingestion time: <5 seconds for 500 buildings

**Validation Targets:**
- All buildings have non-degenerate geometry (area > 0, height > 0)
- All AABBs contain their footprints (no false negatives in collision detection)
- Octree depth is logarithmic (O(log n) for spatial queries)

---

## File Structure

```
crates/geographdb_prototype/
├── examples/
│   └── urban_drone.rs                 # Main entry point
├── src/
│   ├── osm_import/
│   │   ├── mod.rs
│   │   └── parser.rs                  # OSM XML parsing
│   ├── coord/
│   │   ├── mod.rs
│   │   └── projection.rs              # Equirectangular projection
│   ├── buildings/
│   │   ├── mod.rs
│   │   └── extruder.rs                # 2D → 3D building extrusion
│   ├── ingestor/
│   │   ├── mod.rs
│   │   └── osm_ingestor.rs            # GeoMetriDB insertion
│   ├── synthetic/
│   │   ├── mod.rs
│   │   └── grid.rs                    # Synthetic grid generator
│   ├── validate/
│   │   ├── mod.rs
│   │   └── city_validator.rs          # Validation and ASCII visualization
│   └── lib.rs                         # Export public modules
└── tests/
    ├── urban_ingestion_integration.rs
    └── urban_validation.rs

test_data/
└── sf_tiny_block.osm                  # Sample OSM file for testing
```

---

## Next Steps (Phase 2 Preview)

Once Phase 1 is complete, Phase 2 will build the **Navigation Engine**:

1. **G3-A* Pathfinding** - Navigate through 3D building obstacles
2. **Real-time Collision Detection** - Spatial queries at 20Hz
3. **Route Replanning** - Dynamic obstacle avoidance
4. **Single Drone Demo** - Navigate 2-3 city blocks without collision

Phase 1 provides the foundation: the 3D city map in GeoMetriDB that Phase 2 will navigate through.

---

## Open Questions

1. **SRTM Elevation Data** - Should we fetch SRTM data now or use default elevation (0.0)?
   - **Decision:** Use default elevation for Phase 1, add SRTM in Phase 2

2. **Building Footprint Simplification** - Should we simplify complex polygons to reduce vertex count?
   - **Decision:** No simplification in Phase 1, measure vertex count first

3. **Octree Rebuilding** - Should we rebuild octree after each insertion or batch at end?
   - **Decision:** Batch at end (your storage benchmarks show <100µs per insertion)

---

*This design document specifies Phase 1 (Data Ingestion Module) of the Urban Drone Navigation demo.*
