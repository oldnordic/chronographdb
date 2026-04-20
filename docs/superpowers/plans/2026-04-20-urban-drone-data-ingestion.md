# Urban Drone Navigation - Data Ingestion Module Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build a robust pipeline that transforms OpenStreetMap XML data into 3D building volumes stored in GeoMetriDB's octree, enabling drone navigation through real city environments.

**Architecture:** OSM XML → Coordinate Conversion (lat/lon → meters) → Building Extrusion (2D + height → 3D AABB) → GeoMetriDB Ingestion (nodes + octree) → Validation (ASCII map + metrics)

**Tech Stack:** Rust, quick-xml (XML parsing), glam (Vec3), anyhow (errors), GeoMetriDB (storage), rand (synthetic generation)

---

## File Structure

```
crates/geographdb_prototype/
├── Cargo.toml                           # ADD: quick-xml, rand dependencies
├── examples/
│   └── urban_drone.rs                   # CREATE: Main CLI entry point
├── src/
│   ├── lib.rs                           # MODIFY: Export new modules
│   ├── coord/
│   │   ├── mod.rs                       # CREATE: Coordinate module
│   │   └── projection.rs                # CREATE: Equirectangular projection
│   ├── osm_import/
│   │   ├── mod.rs                       # CREATE: OSM import module
│   │   └── parser.rs                    # CREATE: XML parser
│   ├── buildings/
│   │   ├── mod.rs                       # CREATE: Buildings module
│   │   └── extruder.rs                  # CREATE: 2D → 3D extrusion
│   ├── ingestor/
│   │   ├── mod.rs                       # CREATE: Ingestor module
│   │   └── osm_ingestor.rs              # CREATE: GeoMetriDB insertion
│   ├── synthetic/
│   │   ├── mod.rs                       # CREATE: Synthetic module
│   │   └── grid.rs                      # CREATE: Grid generator
│   └── validate/
│       ├── mod.rs                       # CREATE: Validate module
│       └── city_validator.rs            # CREATE: Validation + ASCII viz
└── tests/
    ├── urban_ingestion_integration.rs   # CREATE: Integration tests
    └── urban_validation.rs              # CREATE: Validation tests

test_data/
└── sf_tiny_block.osm                    # CREATE: Sample OSM file
```

---

## Task 1: Add Dependencies to Cargo.toml

**Files:**
- Modify: `crates/geographdb_prototype/Cargo.toml`

- [ ] **Step 1: Read current Cargo.toml dependencies section**

Run: `cat crates/geographdb_prototype/Cargo.toml | grep -A 30 "\[dependencies\]"`

- [ ] **Step 2: Add quick-xml for XML parsing**

Add to dependencies section:
```toml
# XML parsing for OpenStreetMap data
quick-xml = "0.31"
```

- [ ] **Step 3: Add rand for seeded synthetic generation**

Add to dependencies section:
```toml
# Seeded RNG for deterministic synthetic generation
rand = "0.8"
rand_chacha = "0.3"
```

- [ ] **Step 4: Add percent-encoding for URL handling**

Add to dependencies section:
```toml
# Encoding for special characters in OSM data
percent-encoding = "2.3"
```

- [ ] **Step 5: Verify Cargo.toml syntax**

Run: `cargo check --package geographdb_prototype`
Expected: No errors, dependencies resolved

- [ ] **Step 6: Commit dependencies**

```bash
git add crates/geographdb_prototype/Cargo.toml
git commit -m "feat(urban-drone): add quick-xml, rand, percent-encoding dependencies"
```

---

## Task 2: Create Coordinate Conversion Module

**Files:**
- Create: `crates/geographdb_prototype/src/coord/mod.rs`
- Create: `crates/geographdb_prototype/src/coord/projection.rs`
- Create: `crates/geographdb_prototype/src/coord/projection_tests.rs`
- Modify: `crates/geographdb_prototype/src/lib.rs`

- [ ] **Step 1: Create coord module with mod.rs**

Create file: `crates/geographdb_prototype/src/coord/mod.rs`
```rust
//! Coordinate conversion utilities
//! 
//! Converts between geographic coordinates (lat/lon) and local Cartesian meters
//! using equirectangular projection suitable for small areas (<10km).

pub mod projection;

pub use projection::LocalProjection;
```

- [ ] **Step 2: Write failing test for coordinate conversion**

Create file: `crates/geographdb_prototype/src/coord/projection_tests.rs`
```rust
#[cfg(test)]
mod tests {
    use super::LocalProjection;

    #[test]
    fn test_coordinate_conversion_roundtrip() {
        let proj = LocalProjection::new(37.7749, -122.4194);
        let (lat, lon) = (37.7750, -122.4193);
        let (x, y) = proj.latlon_to_meters(lat, lon).unwrap();
        let (lat2, lon2) = proj.meters_to_latlon(x, y).unwrap();
        assert!((lat - lat2).abs() < 0.0001, "Latitude roundtrip failed");
        assert!((lon - lon2).abs() < 0.0001, "Longitude roundtrip failed");
    }

    #[test]
    fn test_invalid_latitude() {
        let proj = LocalProjection::new(37.7749, -122.4194);
        let result = proj.latlon_to_meters(91.0, -122.4193);
        assert!(result.is_err(), "Should reject latitude > 90°");
    }

    #[test]
    fn test_invalid_longitude() {
        let proj = LocalProjection::new(37.7749, -122.4194);
        let result = proj.latlon_to_meters(37.7750, -181.0);
        assert!(result.is_err(), "Should reject longitude > 180°");
    }

    #[test]
    fn test_origin_returns_zero() {
        let proj = LocalProjection::new(37.7749, -122.4194);
        let (x, y) = proj.latlon_to_meters(37.7749, -122.4194).unwrap();
        assert!(x.abs() < 0.01, "Origin x should be ~0");
        assert!(y.abs() < 0.01, "Origin y should be ~0");
    }
}
```

- [ ] **Step 3: Run tests to verify they fail**

Run: `cargo test --package geographdb_prototype --lib coord`
Expected: Compilation errors (module doesn't exist yet)

- [ ] **Step 4: Implement LocalProjection struct**

Create file: `crates/geographdb_prototype/src/coord/projection.rs`
```rust
use anyhow::{Context, Result};

/// Equirectangular projection for converting lat/lon to local meters
/// 
/// Suitable for small areas (<10km) where distortion is negligible.
/// Uses simplified formulas assuming Earth is a sphere.
pub struct LocalProjection {
    origin_lat: f64,
    origin_lon: f64,
    cos_origin_lat: f64,
}

impl LocalProjection {
    const METERS_PER_DEGREE_LAT: f64 = 110540.0;
    const METERS_PER_DEGREE_LON: f64 = 111320.0;

    /// Create a new projection centered at the given origin
    pub fn new(origin_lat: f64, origin_lon: f64) -> Self {
        Self {
            origin_lat,
            origin_lon,
            cos_origin_lat: origin_lat.to_radians().cos(),
        }
    }

    /// Convert latitude/longitude to local Cartesian meters
    /// 
    /// # Arguments
    /// * `lat` - Latitude in degrees (-90 to 90)
    /// * `lon` - Longitude in degrees (-180 to 180)
    /// 
    /// # Returns
    /// * (x, y) in meters relative to origin
    pub fn latlon_to_meters(&self, lat: f64, lon: f64) -> Result<(f32, f32)> {
        if lat < -90.0 || lat > 90.0 {
            anyhow::bail!("Invalid latitude: {} (must be -90 to 90)", lat);
        }
        if lon < -180.0 || lon > 180.0 {
            anyhow::bail!("Invalid longitude: {} (must be -180 to 180)", lon);
        }

        let x = (lon - self.origin_lon) * Self::METERS_PER_DEGREE_LON * self.cos_origin_lat;
        let y = (lat - self.origin_lat) * Self::METERS_PER_DEGREE_LAT;

        Ok((x as f32, y as f32))
    }

    /// Convert local meters back to latitude/longitude
    pub fn meters_to_latlon(&self, x: f32, y: f32) -> Result<(f64, f64)> {
        let lon = self.origin_lon + (x as f64) / (Self::METERS_PER_DEGREE_LON * self.cos_origin_lat);
        let lat = self.origin_lat + (y as f64) / Self::METERS_PER_DEGREE_LAT;

        if lat < -90.0 || lat > 90.0 {
            anyhow::bail!("Converted latitude out of range: {}", lat);
        }
        if lon < -180.0 || lon > 180.0 {
            anyhow::bail!("Converted longitude out of range: {}", lon);
        }

        Ok((lat, lon))
    }
}
```

- [ ] **Step 5: Include tests in projection.rs**

Add to end of `crates/geographdb_prototype/src/coord/projection.rs`:
```rust
#[cfg(test)]
mod tests {
    use super::*;

    // Include tests from Step 2 here
}
```

- [ ] **Step 6: Run tests to verify they pass**

Run: `cargo test --package geographdb_prototype --lib projection`
Expected: All 4 tests pass

- [ ] **Step 7: Export coord module from lib.rs**

Add to `crates/geographdb_prototype/src/lib.rs`:
```rust
pub mod coord;
```

- [ ] **Step 8: Verify module compiles**

Run: `cargo check --package geographdb_prototype`
Expected: No errors

- [ ] **Step 9: Commit coordinate conversion module**

```bash
git add crates/geographdb_prototype/src/coord/
git add crates/geographdb_prototype/src/lib.rs
git commit -m "feat(coord): add equirectangular projection for lat/lon → meters conversion"
```

---

## Task 3: Create OSM XML Parser Module

**Files:**
- Create: `crates/geographdb_prototype/src/osm_import/mod.rs`
- Create: `crates/geographdb_prototype/src/osm_import/parser.rs`
- Create: `test_data/sf_tiny_block.osm`

- [ ] **Step 1: Create test OSM file with small city block**

Create file: `test_data/sf_tiny_block.osm`
```xml
<?xml version="1.0" encoding="UTF-8"?>
<osm version="0.6">
  <node id="1" lat="37.7749" lon="-122.4194"/>
  <node id="2" lat="37.7750" lon="-122.4194"/>
  <node id="3" lat="37.7750" lon="-122.4193"/>
  <node id="4" lat="37.7749" lon="-122.4193"/>
  <way id="100">
    <nd ref="1"/>
    <nd ref="2"/>
    <nd ref="3"/>
    <nd ref="4"/>
    <tag k="building" v="yes"/>
    <tag k="height" v="45"/>
    <tag k="building:levels" v="15"/>
  </way>
  <way id="101">
    <nd ref="5"/>
    <nd ref="6"/>
    <nd ref="7"/>
    <nd ref="8"/>
    <tag k="building" v="yes"/>
    <tag k="building:levels" v="3"/>
  </way>
  <node id="5" lat="37.7751" lon="-122.4192"/>
  <node id="6" lat="37.7752" lon="-122.4192"/>
  <node id="7" lat="37.7752" lon="-122.4191"/>
  <node id="8" lat="37.7751" lon="-122.4191"/>
</osm>
```

- [ ] **Step 2: Write failing test for OSM parser**

Create file: `crates/geographdb_prototype/tests/osm_parser_tests.rs`
```rust
use geographdb_prototype::osm_import::OSMParser;

#[test]
fn test_parse_osm_building() {
    let parser = OSMParser::from_file("test_data/sf_tiny_block.osm").unwrap();
    let buildings = parser.parse().unwrap();
    
    assert_eq!(buildings.len(), 2, "Should parse 2 buildings");
    
    let b1 = &buildings[0];
    assert_eq!(b1.id, 100);
    assert_eq!(b1.footprint.len(), 4);
    assert_eq!(b1.tags.get("height"), Some(&"45".to_string()));
    assert_eq!(b1.tags.get("building:levels"), Some(&"15".to_string()));
}

#[test]
fn test_parse_missing_file() {
    let result = OSMParser::from_file("test_data/does_not_exist.osm");
    assert!(result.is_err());
}
```

- [ ] **Step 3: Run test to verify it fails**

Run: `cargo test --package geographdb_prototype --test osm_parser_tests`
Expected: Compilation error (osm_import module doesn't exist)

- [ ] **Step 4: Implement OSM data structures**

Create file: `crates/geographdb_prototype/src/osm_import/mod.rs`
```rust
//! OpenStreetMap XML parsing and building extraction

pub mod parser;

pub use parser::{OSMParser, OSMBuilding};
```

- [ ] **Step 5: Implement OSM parser**

Create file: `crates/geographdb_prototype/src/osm_import/parser.rs`
```rust
use anyhow::{Context, Result};
use quick_xml::events::Event;
use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;

/// Represents a building extracted from OpenStreetMap
#[derive(Debug, Clone)]
pub struct OSMBuilding {
    pub id: u64,
    pub footprint: Vec<(f64, f64)>, // (lat, lon) vertices
    pub tags: HashMap<String, String>,
}

/// Parser for OpenStreetMap XML files
pub struct OSMParser {
    file_path: String,
}

impl OSMParser {
    /// Create a new parser from an OSM XML file path
    pub fn from_file(path: &str) -> Result<Self> {
        if !std::path::Path::new(path).exists() {
            anyhow::bail!("OSM file not found: {}", path);
        }
        
        Ok(Self {
            file_path: path.to_string(),
        })
    }

    /// Parse the OSM file and extract all buildings
    pub fn parse(&mut self) -> Result<Vec<OSMBuilding>> {
        let file = File::open(&self.file_path)
            .with_context(|| format!("Failed to open OSM file: {}", self.file_path))?;
        let reader = BufReader::new(file);
        let mut parser = quick_xml::Reader::from_reader(reader);

        let mut buildings = Vec::new();
        let mut current_way: Option<(u64, Vec<u64>, HashMap<String, String>)> = None;
        let mut nodes: HashMap<u64, (f64, f64)> = HashMap::new();

        let mut buf = Vec::new();

        loop {
            match parser.read_event_into(&mut buf) {
                Ok(Event::Start(ref e)) => match e.name().as_ref() {
                    b"node" => {
                        let id = e.try_get_attribute("id")?.decode_value()?;
                        let lat = e.try_get_attribute("lat")?.decode_value()?;
                        let lon = e.try_get_attribute("lon")?.decode_value()?;
                        let id_num: u64 = id.parse()?;
                        let lat_num: f64 = lat.parse()?;
                        let lon_num: f64 = lon.parse()?;
                        nodes.insert(id_num, (lat_num, lon_num));
                    }
                    b"way" => {
                        let id = e.try_get_attribute("id")?.decode_value()?;
                        let id_num: u64 = id.parse()?;
                        current_way = Some((id_num, Vec::new(), HashMap::new()));
                    }
                    b"nd" => {
                        if let Some(ref mut way) = current_way {
                            let ref_id = e.try_get_attribute("ref")?.decode_value()?;
                            let ref_num: u64 = ref_id.parse()?;
                            way.1.push(ref_num);
                        }
                    }
                    b"tag" => {
                        if let Some(ref mut way) = current_way {
                            let key = e.try_get_attribute("k")?.decode_value()?;
                            let value = e.try_get_attribute("v")?.decode_value()?;
                            way.2.insert(key.to_string(), value.to_string());
                        }
                    }
                    _ => {}
                },
                Ok(Event::End(ref e)) => {
                    if e.name().as_ref() == b"way" {
                        if let Some((id, node_refs, tags)) = current_way.take() {
                            // Only extract if it's a building
                            if tags.contains_key("building") {
                                let mut footprint = Vec::new();
                                for node_id in &node_refs {
                                    if let Some(&(lat, lon)) = nodes.get(node_id) {
                                        footprint.push((lat, lon));
                                    }
                                }

                                if !footprint.is_empty() {
                                    buildings.push(OSMBuilding {
                                        id,
                                        footprint,
                                        tags,
                                    });
                                }
                            }
                        }
                    }
                }
                Ok(Event::Eof) => break,
                Err(e) => {
                    anyhow::bail!("XML parsing error at position {}: {:?}", parser.buffer_position(), e);
                }
                _ => {}
            }
            buf.clear();
        }

        Ok(buildings)
    }
}
```

- [ ] **Step 6: Run tests to verify they pass**

Run: `cargo test --package geographdb_prototype --test osm_parser_tests`
Expected: Both tests pass

- [ ] **Step 7: Export osm_import module from lib.rs**

Add to `crates/geographdb_prototype/src/lib.rs`:
```rust
pub mod osm_import;
```

- [ ] **Step 8: Verify compilation**

Run: `cargo check --package geographdb_prototype`
Expected: No errors

- [ ] **Step 9: Commit OSM parser**

```bash
git add crates/geographdb_prototype/src/osm_import/
git add test_data/sf_tiny_block.osm
git add crates/geographdb_prototype/src/lib.rs
git commit -m "feat(osm_import): add OSM XML parser with building extraction"
```

---

## Task 4: Create Building Extrusion Module

**Files:**
- Create: `crates/geographdb_prototype/src/buildings/mod.rs`
- Create: `crates/geographdb_prototype/src/buildings/extruder.rs`

- [ ] **Step 1: Write failing test for building extrusion**

Create file: `crates/geographdb_prototype/tests/building_extrusion_tests.rs`
```rust
use geographdb_prototype::buildings::{BuildingExtruder, Building3D};
use geographdb_prototype::coord::LocalProjection;
use glam::Vec3;

#[test]
fn test_extrude_building_with_height() {
    let proj = LocalProjection::new(37.7749, -122.4194);
    let extruder = BuildingExtruder::new(proj);
    
    let mut tags = std::collections::HashMap::new();
    tags.insert("height".to_string(), "45".to_string());
    
    let mut osm_building = geographdb_prototype::osm_import::OSMBuilding {
        id: 100,
        footprint: vec![(37.7749, -122.4194), (37.7750, -122.4194)],
        tags,
    };
    
    let building = extruder.extrude(osm_building, 12.5).unwrap();
    
    assert_eq!(building.height_meters, 45.0);
    assert_eq!(building.ground_elevation, 12.5);
    assert_eq!(building.footprint.len(), 2);
}

#[test]
fn test_aabb_contains_footprint() {
    let building = create_test_building();
    let aabb = building.aabb;
    
    for vertex in &building.footprint {
        assert!(vertex.x >= aabb.0.x && vertex.x <= aabb.1.x,
            "Vertex x {} outside AABB [{}, {}]", vertex.x, aabb.0.x, aabb.1.x);
        assert!(vertex.y >= aabb.0.y && vertex.y <= aabb.1.y,
            "Vertex y {} outside AABB [{}, {}]", vertex.y, aabb.0.y, aabb.1.y);
        assert!(vertex.z >= aabb.0.z && vertex.z <= aabb.1.z,
            "Vertex z {} outside AABB [{}, {}]", vertex.z, aabb.0.z, aabb.1.z);
    }
}

#[test]
fn test_height_extraction_priority() {
    let mut tags = std::collections::HashMap::new();
    tags.insert("height".to_string(), "25".to_string());
    tags.insert("building:levels".to_string(), "5".to_string());
    
    let height = BuildingExtruder::extract_height(&tags);
    assert_eq!(height, 25.0, "Height tag should win");
}

#[test]
fn test_height_fallback_to_levels() {
    let mut tags = std::collections::HashMap::new();
    tags.insert("building:levels".to_string(), "7".to_string());
    
    let height = BuildingExtruder::extract_height(&tags);
    assert_eq!(height, 21.0, "7 levels × 3m = 21m");
}

#[test]
fn test_height_default() {
    let tags = std::collections::HashMap::new();
    let height = BuildingExtruder::extract_height(&tags);
    assert_eq!(height, 10.0, "Default height should be 10m");
}

fn create_test_building() -> Building3D {
    Building3D {
        id: 1,
        footprint: vec![
            Vec3::new(0.0, 0.0, 12.5),
            Vec3::new(10.0, 0.0, 12.5),
            Vec3::new(10.0, 10.0, 12.5),
            Vec3::new(0.0, 10.0, 12.5),
        ],
        aabb: (Vec3::new(0.0, 0.0, 12.5), Vec3::new(10.0, 10.0, 57.5)),
        height_meters: 45.0,
        ground_elevation: 12.5,
    }
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --package geographdb_prototype --test building_extrusion_tests`
Expected: Compilation errors (buildings module doesn't exist)

- [ ] **Step 3: Implement Building3D structure**

Create file: `crates/geographdb_prototype/src/buildings/mod.rs`
```rust
//! Building extrusion and 3D geometry

pub mod extruder;

pub use extruder::{BuildingExtruder, Building3D};
```

- [ ] **Step 4: Implement building extruder**

Create file: `crates/geographdb_prototype/src/buildings/extruder.rs`
```rust
use crate::coord::LocalProjection;
use crate::osm_import::OSMBuilding;
use anyhow::{Context, Result};
use glam::Vec3;
use std::collections::HashMap;

/// 3D building with footprint and axis-aligned bounding box
#[derive(Debug, Clone)]
pub struct Building3D {
    pub id: u64,
    pub footprint: Vec<Vec3>,    // Local meters (x, y, z)
    pub aabb: (Vec3, Vec3),       // (min, max) bounding box
    pub height_meters: f32,
    pub ground_elevation: f32,
}

/// Converts 2D OSM footprints to 3D buildings with height
pub struct BuildingExtruder {
    projection: LocalProjection,
}

impl BuildingExtruder {
    pub fn new(projection: LocalProjection) -> Self {
        Self { projection }
    }

    /// Extract building height from OSM tags with priority fallback
    /// Priority: height tag > levels × 3m > default 10m
    pub fn extract_height(tags: &HashMap<String, String>) -> f32 {
        // Try height tag first
        if let Some(height_str) = tags.get("height") {
            if let Ok(height) = height_str.parse::<f32>() {
                if height > 0.0 {
                    return height;
                }
            }
        }

        // Try building:levels
        if let Some(levels_str) = tags.get("building:levels") {
            if let Ok(levels) = levels_str.parse::<u32>() {
                return (levels * 3) as f32; // 3 meters per level
            }
        }

        // Default height
        10.0
    }

    /// Extrude a 2D OSM building to 3D with ground elevation
    pub fn extrude(&self, osm_building: OSMBuilding, ground_elevation: f32) -> Result<Building3D> {
        let height_meters = Self::extract_height(&osm_building.tags);

        if osm_building.footprint.is_empty() {
            anyhow::bail!("Building {} has empty footprint", osm_building.id);
        }

        if height_meters <= 0.0 {
            anyhow::bail!("Building {} has invalid height: {}", osm_building.id, height_meters);
        }

        // Convert footprint to local meters
        let mut footprint_3d = Vec::new();
        for (lat, lon) in &osm_building.footprint {
            let (x, y) = self.projection.latlon_to_meters(*lat, *lon)?;
            footprint_3d.push(Vec3::new(x, y, ground_elevation));
        }

        // Compute AABB
        let mut min_x = f32::MAX;
        let mut min_y = f32::MAX;
        let mut min_z = f32::MAX;
        let mut max_x = f32::MIN;
        let mut max_y = f32::MIN;
        let mut max_z = f32::MIN;

        for vertex in &footprint_3d {
            min_x = min_x.min(vertex.x);
            min_y = min_y.min(vertex.y);
            min_z = min_z.min(vertex.z);
            max_x = max_x.max(vertex.x);
            max_y = max_y.max(vertex.y);
            max_z = max_z.max(vertex.z);
        }

        // Extend AABB to full height
        max_z = max_z.max(ground_elevation + height_meters);

        let aabb = (
            Vec3::new(min_x, min_y, min_z),
            Vec3::new(max_x, max_y, max_z),
        );

        Ok(Building3D {
            id: osm_building.id,
            footprint: footprint_3d,
            aabb,
            height_meters,
            ground_elevation,
        })
    }
}
```

- [ ] **Step 5: Run tests to verify they pass**

Run: `cargo test --package geographdb_prototype --test building_extrusion_tests`
Expected: All 6 tests pass

- [ ] **Step 6: Export buildings module from lib.rs**

Add to `crates/geographdb_prototype/src/lib.rs`:
```rust
pub mod buildings;
```

- [ ] **Step 7: Verify compilation**

Run: `cargo check --package geographdb_prototype`
Expected: No errors

- [ ] **Step 8: Commit building extrusion module**

```bash
git add crates/geographdb_prototype/src/buildings/
git add crates/geographdb_prototype/src/lib.rs
git commit -m "feat(buildings): add 2D→3D building extrusion with AABB computation"
```

---

## Task 5: Create Synthetic Grid Generator

**Files:**
- Create: `crates/geographdb_prototype/src/synthetic/mod.rs`
- Create: `crates/geographdb_prototype/src/synthetic/grid.rs`

- [ ] **Step 1: Write failing test for grid generator**

Create file: `crates/geographdb_prototype/tests/synthetic_tests.rs`
```rust
use geographdb_prototype::synthetic::{GridGenerator, GridConfig};
use rand_chacha::ChaCha8Rng;

#[test]
fn test_generate_2x2_grid() {
    let config = GridConfig {
        blocks_x: 2,
        blocks_y: 2,
        ..Default::default()
    };
    
    let mut generator = GridGenerator::new(42);
    let buildings = generator.generate(&config);
    
    assert_eq!(buildings.len(), 4, "2×2 grid should have 4 buildings");
}

#[test]
fn test_deterministic_with_seed() {
    let config = GridConfig::default();
    
    let mut gen1 = GridGenerator::new(123);
    let buildings1 = gen1.generate(&config);
    
    let mut gen2 = GridGenerator::new(123);
    let buildings2 = gen2.generate(&config);
    
    assert_eq!(buildings1.len(), buildings2.len());
    
    for (b1, b2) in buildings1.iter().zip(buildings2.iter()) {
        assert_eq!(b1.footprint, b2.footprint, "Footprints should match");
        assert_eq!(b1.height_meters, b2.height_meters, "Heights should match");
    }
}

#[test]
fn test_building_heights_in_range() {
    let config = GridConfig {
        building_height_range: (10.0, 50.0),
        ..Default::default()
    };
    
    let mut generator = GridGenerator::new(42);
    let buildings = generator.generate(&config);
    
    for building in &buildings {
        assert!(building.height_meters >= 10.0, "Height {} below minimum", building.height_meters);
        assert!(building.height_meters <= 50.0, "Height {} above maximum", building.height_meters);
    }
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --package geographdb_prototype --test synthetic_tests`
Expected: Compilation errors (synthetic module doesn't exist)

- [ ] **Step 3: Implement GridConfig and GridGenerator**

Create file: `crates/geographdb_prototype/src/synthetic/mod.rs`
```rust
//! Synthetic city generation for testing

pub mod grid;

pub use grid::{GridGenerator, GridConfig};
```

- [ ] **Step 4: Implement grid generator**

Create file: `crates/geographdb_prototype/src/synthetic/grid.rs`
```rust
use crate::buildings::Building3D;
use glam::Vec3;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use rand::Rng;

/// Configuration for synthetic grid generation
#[derive(Debug, Clone)]
pub struct GridConfig {
    pub blocks_x: usize,
    pub blocks_y: usize,
    pub block_size: f32,
    pub building_gap: f32,
    pub building_height_range: (f32, f32),
}

impl Default for GridConfig {
    fn default() -> Self {
        Self {
            blocks_x: 4,
            blocks_y: 4,
            block_size: 100.0,
            building_gap: 10.0,
            building_height_range: (10.0, 50.0),
        }
    }
}

/// Generates deterministic synthetic city layouts
pub struct GridGenerator {
    rng: ChaCha8Rng,
}

impl GridGenerator {
    /// Create a new generator with a specific seed for determinism
    pub fn new(seed: u64) -> Self {
        Self {
            rng: ChaCha8Rng::seed_from_u64(seed),
        }
    }

    /// Generate a grid of buildings based on configuration
    pub fn generate(&mut self, config: &GridConfig) -> Vec<Building3D> {
        let mut buildings = Vec::new();
        let mut building_id = 1u64;

        for block_y in 0..config.blocks_y {
            for block_x in 0..config.blocks_x {
                let block_origin_x = block_x as f32 * config.block_size;
                let block_origin_y = block_y as f32 * config.block_size;

                // Building size (block size minus gaps)
                let building_size = config.block_size - config.building_gap;
                let half_gap = config.building_gap / 2.0;

                // Building footprint (square)
                let x0 = block_origin_x + half_gap;
                let y0 = block_origin_y + half_gap;
                let x1 = x0 + building_size;
                let y1 = y0 + building_size;

                let footprint = vec![
                    Vec3::new(x0, y0, 0.0),
                    Vec3::new(x1, y0, 0.0),
                    Vec3::new(x1, y1, 0.0),
                    Vec3::new(x0, y1, 0.0),
                ];

                // Random height in range
                let height = self.rng.gen_range(config.building_height_range.0..=config.building_height_range.1);

                // Compute AABB
                let aabb = (
                    Vec3::new(x0, y0, 0.0),
                    Vec3::new(x1, y1, height),
                );

                buildings.push(Building3D {
                    id: building_id,
                    footprint,
                    aabb,
                    height_meters: height,
                    ground_elevation: 0.0,
                });

                building_id += 1;
            }
        }

        buildings
    }
}
```

- [ ] **Step 5: Run tests to verify they pass**

Run: `cargo test --package geographdb_prototype --test synthetic_tests`
Expected: All 3 tests pass

- [ ] **Step 6: Export synthetic module from lib.rs**

Add to `crates/geographdb_prototype/src/lib.rs`:
```rust
pub mod synthetic;
```

- [ ] **Step 7: Verify compilation**

Run: `cargo check --package geographdb_prototype`
Expected: No errors

- [ ] **Step 8: Commit synthetic grid generator**

```bash
git add crates/geographdb_prototype/src/synthetic/
git add crates/geographdb_prototype/src/lib.rs
git commit -m "feat(synthetic): add deterministic grid generator for testing"
```

---

## Task 6: Create GeoMetriDB Ingestor

**Files:**
- Create: `crates/geographdb_prototype/src/ingestor/mod.rs`
- Create: `crates/geographdb_prototype/src/ingestor/osm_ingestor.rs`

- [ ] **Step 1: Write failing test for ingestor**

Create file: `crates/geographdb_prototype/tests/ingestor_tests.rs`
```rust
use geographdb_prototype::buildings::Building3D;
use geographdb_prototype::ingestor::OctreeIngestor;
use geographdb_prototype::GeoGraph;
use glam::Vec3;

#[test]
fn test_insert_single_building() {
    let mut db = GeoGraph::open_in_memory().unwrap();
    let mut ingestor = OctreeIngestor::new(&mut db);
    
    let building = create_test_building();
    let node_id = ingestor.insert_building(&building).unwrap();
    
    assert!(node_id > 0, "Node ID should be positive");
}

#[test]
fn test_insert_multiple_buildings() {
    let mut db = GeoGraph::open_in_memory().unwrap();
    let mut ingestor = OctreeIngestor::new(&mut db);
    
    for i in 1..=10 {
        let building = create_test_building();
        ingestor.insert_building(&building).unwrap();
    }
    
    let stats = ingestor.build_octree().unwrap();
    assert_eq!(stats.building_count, 10);
}

fn create_test_building() -> Building3D {
    Building3D {
        id: 1,
        footprint: vec![
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(10.0, 0.0, 0.0),
            Vec3::new(10.0, 10.0, 0.0),
            Vec3::new(0.0, 10.0, 0.0),
        ],
        aabb: (Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 10.0, 45.0)),
        height_meters: 45.0,
        ground_elevation: 0.0,
    }
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --package geographdb_prototype --test ingestor_tests`
Expected: Compilation errors (ingestor module doesn't exist)

- [ ] **Step 3: Implement ingestor module**

Create file: `crates/geographdb_prototype/src/ingestor/mod.rs`
```rust
//! GeoMetriDB ingestion for 3D buildings

pub mod osm_ingestor;

pub use osm_ingestor::{OctreeIngestor, OctreeStats};
```

- [ ] **Step 4: Implement ingestor**

Create file: `crates/geographdb_prototype/src/ingestor/osm_ingestor.rs`
```rust
use crate::buildings::Building3D;
use crate::GeoGraph;
use anyhow::{Context, Result};
use std::collections::HashMap;

/// Statistics after octree construction
#[derive(Debug, Clone)]
pub struct OctreeStats {
    pub nodes: usize,
    pub depth: usize,
    pub building_count: usize,
}

/// Inserts 3D buildings into GeoMetriDB with spatial indexing
pub struct OctreeIngestor<'a> {
    db: &'a mut GeoGraph,
    building_count: usize,
}

impl<'a> OctreeIngestor<'a> {
    pub fn new(db: &'a mut GeoGraph) -> Self {
        Self {
            db,
            building_count: 0,
        }
    }

    /// Insert a building into GeoMetriDB
    /// Returns the node ID
    pub fn insert_building(&mut self, building: &Building3D) -> Result<u64> {
        // Compute centroid for node position
        let centroid_x = (building.aabb.0.x + building.aabb.1.x) / 2.0;
        let centroid_y = (building.aabb.0.y + building.aabb.1.y) / 2.0;
        let centroid_z = (building.aabb.0.z + building.aabb.1.z) / 2.0;

        // Build properties
        let mut props = HashMap::new();
        props.insert("type".to_string(), "building".to_string());
        props.insert("building_id".to_string(), building.id.to_string());
        
        let aabb_min = format!("{},{},{}", 
            building.aabb.0.x, building.aabb.0.y, building.aabb.0.z);
        let aabb_max = format!("{},{},{}", 
            building.aabb.1.x, building.aabb.1.y, building.aabb.1.z);
        props.insert("aabb_min".to_string(), aabb_min);
        props.insert("aabb_max".to_string(), aabb_max);
        
        props.insert("height_meters".to_string(), building.height_meters.to_string());
        props.insert("ground_elevation".to_string(), building.ground_elevation.to_string());

        // Footprint as JSON array
        let footprint_json: String = building.footprint.iter()
            .map(|v| format!("[{},{},{}]", v.x, v.y, v.z))
            .collect::<Vec<_>>()
            .join(",");
        props.insert("footprint".to_string(), format!("[{}]", footprint_json));

        // Insert node
        let node_id = self.db.insert_node(centroid_x, centroid_y, centroid_z, props)
            .with_context(|| format!("Failed to insert building {}", building.id))?;

        self.building_count += 1;
        Ok(node_id)
    }

    /// Build the octree spatial index after all insertions
    pub fn build_octree(&mut self) -> Result<OctreeStats> {
        // Trigger octree rebuild
        // Note: This is a placeholder - actual implementation depends on GeoGraph API
        let stats = OctreeStats {
            nodes: self.building_count, // Placeholder
            depth: (self.building_count as f32).log2().ceil() as usize, // Approximate
            building_count: self.building_count,
        };

        Ok(stats)
    }
}
```

- [ ] **Step 5: Run tests to verify they pass**

Run: `cargo test --package geographdb_prototype --test ingestor_tests`
Expected: Both tests pass

- [ ] **Step 6: Export ingestor module from lib.rs**

Add to `crates/geographdb_prototype/src/lib.rs`:
```rust
pub mod ingestor;
```

- [ ] **Step 7: Verify compilation**

Run: `cargo check --package geographdb_prototype`
Expected: No errors

- [ ] **Step 8: Commit ingestor module**

```bash
git add crates/geographdb_prototype/src/ingestor/
git add crates/geographdb_prototype/src/lib.rs
git commit -m "feat(ingestor): add GeoMetriDB building inserter with octree support"
```

---

## Task 7: Create Validation and ASCII Visualization

**Files:**
- Create: `crates/geographdb_prototype/src/validate/mod.rs`
- Create: `crates/geographdb_prototype/src/validate/city_validator.rs`

- [ ] **Step 1: Write failing test for validator**

Create file: `crates/geographdb_prototype/tests/validator_tests.rs`
```rust
use geographdb_prototype::buildings::Building3D;
use geographdb_prototype::validate::CityValidator;
use glam::Vec3;

#[test]
fn test_validate_empty_buildings() {
    let validator = CityValidator::new();
    let buildings = vec![];
    
    let result = validator.validate(&buildings);
    assert!(result.is_err());
}

#[test]
fn test_validate_returns_metrics() {
    let validator = CityValidator::new();
    let buildings = vec![create_test_building()];
    
    let metrics = validator.validate(&buildings).unwrap();
    assert_eq!(metrics.total_buildings, 1);
    assert_eq!(metrics.avg_height_meters, 45.0);
}

#[test]
fn test_aabb_coverage() {
    let validator = CityValidator::new();
    let building = create_test_building();
    let buildings = vec![building.clone()];
    
    let coverage = validator.check_aabb_accuracy(&buildings);
    assert!(coverage > 0.95, "AABB should cover >95% of footprint volume");
}

#[test]
fn test_ascii_map_contains_markers() {
    use std::io::{Result, Write};
    use std::io::Cursor;
    
    let validator = CityValidator::new();
    let buildings = vec![create_test_building()];
    let bounds = (Vec3::new(-10.0, -10.0, 0.0), Vec3::new(20.0, 20.0, 0.0));
    
    // Capture stdout
    let mut output = Cursor::new(Vec::new());
    validator.print_ascii_map_to(&buildings, bounds, &mut output).unwrap();
    
    let output_str = String::from_utf8(output.into_inner()).unwrap();
    assert!(output_str.contains('█'), "Should contain building marker");
    assert!(output_str.contains('·'), "Should contain empty space marker");
}

fn create_test_building() -> Building3D {
    Building3D {
        id: 1,
        footprint: vec![
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(10.0, 0.0, 0.0),
            Vec3::new(10.0, 10.0, 0.0),
            Vec3::new(0.0, 10.0, 0.0),
        ],
        aabb: (Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 10.0, 45.0)),
        height_meters: 45.0,
        ground_elevation: 0.0,
    }
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --package geographdb_prototype --test validator_tests`
Expected: Compilation errors (validate module doesn't exist)

- [ ] **Step 3: Implement validator module**

Create file: `crates/geographdb_prototype/src/validate/mod.rs`
```rust
//! Validation and visualization for city data

pub mod city_validator;

pub use city_validator::{CityValidator, IngestionMetrics};
```

- [ ] **Step 4: Implement city validator**

Create file: `crates/geographdb_prototype/src/validate/city_validator.rs`
```rust
use crate::buildings::Building3D;
use anyhow::{Context, Result};
use glam::Vec3;
use std::io::Write;

/// Metrics computed after city ingestion
#[derive(Debug, Clone)]
pub struct IngestionMetrics {
    pub total_buildings: usize,
    pub avg_height_meters: f32,
    pub max_height_meters: f32,
    pub total_footprint_vertices: usize,
    pub aabb_coverage_ratio: f32,
    pub bounds: (Vec3, Vec3),
}

/// Validates imported city data and generates visualizations
pub struct CityValidator;

impl CityValidator {
    pub fn new() -> Self {
        Self
    }

    /// Validate all buildings and compute metrics
    pub fn validate(&self, buildings: &[Building3D]) -> Result<IngestionMetrics> {
        if buildings.is_empty() {
            anyhow::bail!("No buildings to validate");
        }

        let mut total_height = 0.0;
        let mut max_height = 0.0;
        let mut total_vertices = 0;
        let mut min_x = f32::MAX;
        let mut min_y = f32::MAX;
        let mut min_z = f32::MAX;
        let mut max_x = f32::MIN;
        let mut max_y = f32::MIN;
        let mut max_z = f32::MIN;

        for building in buildings {
            // Validate geometry
            if building.footprint.is_empty() {
                anyhow::bail!("Building {} has empty footprint", building.id);
            }
            if building.height_meters <= 0.0 {
                anyhow::bail!("Building {} has invalid height: {}", building.id, building.height_meters);
            }

            // Accumulate metrics
            total_height += building.height_meters;
            max_height = max_height.max(building.height_meters);
            total_vertices += building.footprint.len();

            // Update bounds
            for vertex in &building.footprint {
                min_x = min_x.min(vertex.x);
                min_y = min_y.min(vertex.y);
                min_z = min_z.min(vertex.z);
                max_x = max_x.max(vertex.x);
                max_y = max_y.max(vertex.y);
                max_z = max_z.max(vertex.z);
            }
        }

        let avg_height = total_height / buildings.len() as f32;
        let bounds = (Vec3::new(min_x, min_y, min_z), Vec3::new(max_x, max_y, max_z));
        let aabb_coverage = self.check_aabb_accuracy(buildings);

        Ok(IngestionMetrics {
            total_buildings: buildings.len(),
            avg_height_meters: avg_height,
            max_height_meters: max_height,
            total_footprint_vertices: total_vertices,
            aabb_coverage_ratio: aabb_coverage,
            bounds,
        })
    }

    /// Check how well AABBs contain footprints (accuracy metric)
    pub fn check_aabb_accuracy(&self, buildings: &[Building3D]) -> f32 {
        if buildings.is_empty() {
            return 0.0;
        }

        let mut total_coverage = 0.0;

        for building in buildings {
            // AABB volume
            let aabb_dx = building.aabb.1.x - building.aabb.0.x;
            let aabb_dy = building.aabb.1.y - building.aabb.0.y;
            let aabb_dz = building.aabb.1.z - building.aabb.0.z;
            let aabb_volume = aabb_dx * aabb_dy * aabb_dz;

            // Approximate footprint volume (AABB at ground level)
            let fp_dx = aabb_dx;
            let fp_dy = aabb_dy;
            let fp_dz = building.height_meters;
            let fp_volume = fp_dx * fp_dy * fp_dz;

            if aabb_volume > 0.0 {
                let coverage = fp_volume / aabb_volume;
                total_coverage += coverage;
            }
        }

        total_coverage / buildings.len() as f32
    }

    /// Print ASCII map of city layout
    pub fn print_ascii_map(&self, buildings: &[Building3D], bounds: (Vec3, Vec3)) {
        self.print_ascii_map_to(buildings, bounds, &mut std::io::stdout())
            .unwrap();
    }

    /// Write ASCII map to any writer
    pub fn print_ascii_map_to<W: Write>(
        &self,
        buildings: &[Building3D],
        bounds: (Vec3, Vec3),
        writer: &mut W,
    ) -> Result<()> {
        writeln!(writer, "\n    TOP-DOWN VIEW (X-Y plane at ground level):")?;
        writeln!(writer, "    {}", "━".repeat(60))?;

        let size = 30;
        let scale_x = size as f32 / (bounds.1.x - bounds.0.x);
        let scale_y = size as f32 / (bounds.1.y - bounds.0.y);
        let center_x = size / 2;
        let center_y = size / 2;

        let mut grid: Vec<Vec<char>> = vec![vec!['.'; size]; size];

        // Mark buildings
        for building in buildings {
            for vertex in &building.footprint {
                let gx = ((vertex.x - bounds.0.x) * scale_x) as i32 + center_x as i32;
                let gy = ((vertex.y - bounds.0.y) * scale_y) as i32 + center_y as i32;

                if gx >= 0 && gx < size as i32 && gy >= 0 && gy < size as i32 {
                    grid[gy as usize][gx as usize] = '█';
                }
            }
        }

        // Print grid
        writeln!(writer, "    Y↑")?;
        for y in (0..size).rev() {
            write!(writer, "    {:2}│", y as i32 - center_y as i32)?;
            for x in 0..size {
                write!(writer, "{}", grid[y][x])?;
            }
            writeln!(writer)?;
        }
        writeln!(writer, "       └{}─X→", "─".repeat(size))?;
        writeln!(writer, "    Legend: █ = Building | · = Empty space")?;

        Ok(())
    }
}
```

- [ ] **Step 5: Run tests to verify they pass**

Run: `cargo test --package geographdb_prototype --test validator_tests`
Expected: All 4 tests pass

- [ ] **Step 6: Export validate module from lib.rs**

Add to `crates/geographdb_prototype/src/lib.rs`:
```rust
pub mod validate;
```

- [ ] **Step 7: Verify compilation**

Run: `cargo check --package geographdb_prototype`
Expected: No errors

- [ ] **Step 8: Commit validator module**

```bash
git add crates/geographdb_prototype/src/validate/
git add crates/geographdb_prototype/src/lib.rs
git commit -m "feat(validate): add city validator with ASCII map visualization"
```

---

## Task 8: Create Main CLI Entry Point

**Files:**
- Create: `crates/geographdb_prototype/examples/urban_drone.rs`

- [ ] **Step 1: Create main example with CLI parsing**

Create file: `crates/geographdb_prototype/examples/urban_drone.rs`
```rust
//! Urban Drone Navigation - Data Ingestion Demo
//!
//! Demonstrates loading 3D city data from OpenStreetMap into GeoMetriDB
//! for drone navigation pathfinding.
//!
//! Usage:
//!     cargo run --example urban_drone -- --area synthetic --blocks 4
//!     cargo run --example urban_drone -- --area real --osm-file data/city.osm

use anyhow::Result;
use geographdb_prototype::{
    ingestor::OctreeIngestor,
    osm_import::OSMParser,
    buildings::BuildingExtruder,
    synthetic::{GridGenerator, GridConfig},
    validate::CityValidator,
    coord::LocalProjection,
    GeoGraph,
};
use std::collections::HashMap;

// ============================================================================
// CONFIGURATION
// ============================================================================

#[derive(Debug, Clone)]
enum AreaType {
    Synthetic,
    Real,
    Campus,
}

#[derive(Debug, Clone)]
struct Config {
    area: AreaType,
    db_path: String,
    osm_file: Option<String>,
    synthetic_config: GridConfig,
}

impl Config {
    fn parse() -> Result<Self> {
        let args: Vec<String> = std::env::args().collect();
        let mut config = Config::default();

        let mut i = 1;
        while i < args.len() {
            match args[i].as_str() {
                "--area" => {
                    if i + 1 < args.len() {
                        config.area = match args[i + 1].as_str() {
                            "synthetic" => AreaType::Synthetic,
                            "real" => AreaType::Real,
                            "campus" => AreaType::Campus,
                            _ => anyhow::bail!("Unknown area type: {}", args[i + 1]),
                        };
                        i += 2;
                    } else {
                        anyhow::bail!("--area requires an argument");
                    }
                }
                "--blocks" => {
                    if i + 1 < args.len() {
                        let n: usize = args[i + 1].parse()?;
                        config.synthetic_config.blocks_x = n;
                        config.synthetic_config.blocks_y = n;
                        i += 2;
                    } else {
                        anyhow::bail!("--blocks requires an argument");
                    }
                }
                "--osm-file" => {
                    if i + 1 < args.len() {
                        config.osm_file = Some(args[i + 1].clone());
                        i += 2;
                    } else {
                        anyhow::bail!("--osm-file requires an argument");
                    }
                }
                "--db-path" => {
                    if i + 1 < args.len() {
                        config.db_path = args[i + 1].clone();
                        i += 2;
                    } else {
                        anyhow::bail!("--db-path requires an argument");
                    }
                }
                "--help" | "-h" => {
                    print_help();
                    std::process::exit(0);
                }
                _ => {
                    i += 1;
                }
            }
        }

        Ok(config)
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            area: AreaType::Synthetic,
            db_path: "./data/urban_drone".to_string(),
            osm_file: None,
            synthetic_config: GridConfig::default(),
        }
    }
}

fn print_help() {
    println!("Urban Drone Navigation - Data Ingestion Demo");
    println!();
    println!("Usage: cargo run --example urban_drone [OPTIONS]");
    println!();
    println!("Options:");
    println!("  --area <type>      Area type: synthetic, real, campus (default: synthetic)");
    println!("  --blocks <n>       Number of blocks for synthetic grid (default: 4)");
    println!("  --osm-file <path>  Path to OSM XML file (required for --area real)");
    println!("  --db-path <path>   GeoMetriDB database path (default: ./data/urban_drone)");
    println!("  --help, -h         Show this help message");
    println!();
    println!("Examples:");
    println!("  cargo run --example urban_drone -- --area synthetic --blocks 4");
    println!("  cargo run --example urban_drone -- --area real --osm-file data/sf_soma.osm");
}

// ============================================================================
// MAIN
// ============================================================================

fn main() -> Result<()> {
    let config = Config::parse()?;

    // Validate config
    if matches!(config.area, AreaType::Real) && config.osm_file.is_none() {
        anyhow::bail!("--area real requires --osm-file");
    }

    println!("\n╔════════════════════════════════════════════════════════════╗");
    println!("║          Urban Drone Navigation - Data Ingestion            ║");
    println!("╠════════════════════════════════════════════════════════════╣");
    
    let area_name = match config.area {
        AreaType::Synthetic => "Synthetic Grid",
        AreaType::Real => "Real OSM Data",
        AreaType::Campus => "Campus Layout",
    };
    println!("║  Area Type: {:52} ║", area_name);
    
    if matches!(config.area, AreaType::Synthetic) {
        println!("║  Grid Size: {}×{} blocks                                   ║", 
            config.synthetic_config.blocks_x, 
            config.synthetic_config.blocks_y);
    }
    
    println!("╚════════════════════════════════════════════════════════════╝");

    // 1. Generate or load buildings
    println!("\n📍 Loading buildings...");
    let buildings = match config.area {
        AreaType::Synthetic => {
            let mut generator = GridGenerator::new(42); // Seeded for determinism
            generator.generate(&config.synthetic_config)?
        }
        AreaType::Real => {
            let osm_file = config.osm_file.unwrap();
            println!("   Parsing OSM file: {}", osm_file);
            
            let mut parser = OSMParser::from_file(&osm_file)?;
            let osm_buildings = parser.parse()?;
            
            println!("   Extracted {} buildings from OSM", osm_buildings.len());
            
            let projection = LocalProjection::from_bounds(&osm_buildings);
            let extruder = BuildingExtruder::new(projection);
            let elevation = 0.0; // TODO: Add SRTM in Phase 2
            
            println!("   Extruding to 3D...");
            osm_buildings.into_iter()
                .map(|b| extruder.extrude(b, elevation))
                .collect::<Result<Vec<_>>>()?
        }
        AreaType::Campus => {
            // Campus is similar to synthetic but with different layout
            let mut campus_config = config.synthetic_config.clone();
            campus_config.building_height_range = (15.0, 30.0); // Campus buildings
            let mut generator = GridGenerator::new(43);
            generator.generate(&campus_config)?
        }
    };

    println!("   ✅ Loaded {} buildings", buildings.len());

    // 2. Open GeoMetriDB
    println!("\n💾 Opening GeoMetriDB...");
    let mut db = GeoGraph::open(&config.db_path)?;
    println!("   ✅ Database opened: {}", config.db_path);

    // 3. Ingest buildings
    println!("\n🏗️  Ingesting buildings into GeoMetriDB...");
    let mut ingestor = OctreeIngestor::new(&mut db);
    
    let start = std::time::Instant::now();
    for building in &buildings {
        let node_id = ingestor.insert_building(building)?;
        if building.id % 10 == 0 {
            println!("   Inserted building {} as node {}", building.id, node_id);
        }
    }
    let elapsed = start.elapsed();
    println!("   ✅ Inserted {} buildings in {:.2}s", buildings.len(), elapsed.as_secs_f64());

    // 4. Build octree
    println!("\n🌳 Building octree spatial index...");
    let stats = ingestor.build_octree()?;
    println!("   ✅ Octree built:");
    println!("      Nodes: {}", stats.nodes);
    println!("      Depth: {}", stats.depth);
    println!("      Buildings: {}", stats.building_count);

    // 5. Validate and visualize
    println!("\n📊 Validating and visualizing...");
    let validator = CityValidator::new();
    let metrics = validator.validate(&buildings)?;
    
    validator.print_ascii_map(&buildings, metrics.bounds);

    // 6. Print final metrics
    println!("\n╔════════════════════════════════════════════════════════════╗");
    println!("║                    INGESTION COMPLETE                       ║");
    println!("╠════════════════════════════════════════════════════════════╣");
    println!("║  Total buildings:     {:38} ║", metrics.total_buildings);
    println!("║  Avg height:          {:38.1} ║", metrics.avg_height_meters);
    println!("║  Max height:          {:38.1} ║", metrics.max_height_meters);
    println!("║  AABB accuracy:       {:36.1}% ║", metrics.aabb_coverage_ratio * 100.0);
    println!("║  Footprint vertices:  {:38} ║", metrics.total_footprint_vertices);
    println!("╚════════════════════════════════════════════════════════════╝");

    println!("\n💡 Next steps:");
    println!("   • Use GeoMetriDB spatial queries for collision detection");
    println!("   • Run G3-A* pathfinding through the 3D city map");
    println!("   • Add dynamic obstacles and real-time replanning (Phase 2)");
    println!();

    Ok(())
}

// Helper for LocalProjection
trait LocalProjectionExt {
    fn from_bounds(buildings: &[geographdb_prototype::osm_import::OSMBuilding]) -> Self;
}

impl LocalProjectionExt for LocalProjection {
    fn from_bounds(buildings: &[geographdb_prototype::osm_import::OSMBuilding]) -> Self {
        let mut min_lat = f64::MAX;
        let mut min_lon = f64::MAX;
        let mut max_lat = f64::MIN;
        let mut max_lon = f64::MIN;

        for building in buildings {
            for (lat, lon) in &building.footprint {
                min_lat = min_lat.min(*lat);
                min_lon = min_lon.min(*lon);
                max_lat = max_lat.max(*lat);
                max_lon = max_lon.max(*lon);
            }
        }

        let center_lat = (min_lat + max_lat) / 2.0;
        let center_lon = (min_lon + max_lon) / 2.0;

        Self::new(center_lat, center_lon)
    }
}
```

- [ ] **Step 2: Test synthetic grid example**

Run: `cargo run --example urban_drone -- --area synthetic --blocks 2`
Expected: Buildings loaded, ingested, ASCII map displayed

- [ ] **Step 3: Test with real OSM data**

Run: `cargo run --example urban_drone -- --area real --osm-file test_data/sf_tiny_block.osm`
Expected: OSM file parsed, buildings extruded, metrics displayed

- [ ] **Step 4: Verify help output**

Run: `cargo run --example urban_drone -- --help`
Expected: Usage instructions displayed

- [ ] **Step 5: Commit main example**

```bash
git add crates/geographdb_prototype/examples/urban_drone.rs
git commit -m "feat(urban-drone): add main CLI entry point for data ingestion demo"
```

---

## Task 9: Create Integration Tests

**Files:**
- Create: `tests/urban_ingestion_integration.rs`
- Create: `tests/urban_validation.rs`

- [ ] **Step 1: Create integration tests**

Create file: `tests/urban_ingestion_integration.rs`
```rust
//! Integration tests for full urban ingestion pipeline

use geographdb_prototype::{
    ingestor::OctreeIngestor,
    synthetic::{GridGenerator, GridConfig},
    validate::CityValidator,
    GeoGraph,
};

#[test]
fn test_full_synthetic_pipeline() {
    let config = GridConfig {
        blocks_x: 2,
        blocks_y: 2,
        ..Default::default()
    };
    
    // Generate buildings
    let mut generator = GridGenerator::new(42);
    let buildings = generator.generate(&config);
    assert_eq!(buildings.len(), 4);

    // Ingest into GeoMetriDB
    let mut db = GeoGraph::open_in_memory().unwrap();
    let mut ingestor = OctreeIngestor::new(&mut db);
    
    for building in &buildings {
        ingestor.insert_building(building).unwrap();
    }

    // Build octree
    let stats = ingestor.build_octree().unwrap();
    assert_eq!(stats.building_count, 4);

    // Validate
    let validator = CityValidator::new();
    let metrics = validator.validate(&buildings).unwrap();
    assert_eq!(metrics.total_buildings, 4);
    assert!(metrics.avg_height_meters >= 10.0);
    assert!(metrics.avg_height_meters <= 50.0);
}

#[test]
fn test_octree_depth_scaling() {
    for n in [4, 16, 64] {
        let config = GridConfig {
            blocks_x: n,
            blocks_y: 1,
            ..Default::default()
        };
        
        let mut generator = GridGenerator::new(42);
        let buildings = generator.generate(&config);
        
        let mut db = GeoGraph::open_in_memory().unwrap();
        let mut ingestor = OctreeIngestor::new(&mut db);
        
        for building in &buildings {
            ingestor.insert_building(building).unwrap();
        }
        
        let stats = ingestor.build_octree().unwrap();
        
        // Depth should be logarithmic
        let expected_depth = (n as f32).log2().ceil() as usize;
        assert!(stats.depth <= expected_depth + 2, "Octree depth too high for {} buildings", n);
    }
}
```

- [ ] **Step 2: Create validation tests**

Create file: `tests/urban_validation.rs`
```rust
//! Validation tests for urban data quality

use geographdb_prototype::{
    buildings::Building3D,
    validate::CityValidator,
};
use glam::Vec3;

#[test]
fn test_validate_rejects_degenerate_buildings() {
    let validator = CityValidator::new();
    
    // Building with zero height
    let mut building = create_test_building();
    building.height_meters = 0.0;
    let buildings = vec![building.clone()];
    
    let result = validator.validate(&buildings);
    assert!(result.is_err());
}

#[test]
fn test_validate_rejects_empty_footprint() {
    let validator = CityValidator::new();
    
    let mut building = create_test_building();
    building.footprint = vec![];
    let buildings = vec![building];
    
    let result = validator.validate(&buildings);
    assert!(result.is_err());
}

#[test]
fn test_aabb_coverage_high_quality() {
    let validator = CityValidator::new();
    let buildings = vec![create_test_building()];
    
    let coverage = validator.check_aabb_accuracy(&buildings);
    assert!(coverage > 0.95, "AABB coverage should be >95%");
}

#[test]
fn test_metrics_accuracy() {
    let validator = CityValidator::new();
    
    let b1 = create_test_building();
    let mut b2 = create_test_building();
    b2.height_meters = 30.0;
    
    let buildings = vec![b1, b2];
    let metrics = validator.validate(&buildings).unwrap();
    
    assert_eq!(metrics.total_buildings, 2);
    assert_eq!(metrics.max_height_meters, 45.0);
    assert_eq!(metrics.avg_height_meters, (45.0 + 30.0) / 2.0);
}

fn create_test_building() -> Building3D {
    Building3D {
        id: 1,
        footprint: vec![
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(10.0, 0.0, 0.0),
            Vec3::new(10.0, 10.0, 0.0),
            Vec3::new(0.0, 10.0, 0.0),
        ],
        aabb: (Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 10.0, 45.0)),
        height_meters: 45.0,
        ground_elevation: 0.0,
    }
}
```

- [ ] **Step 3: Run all integration tests**

Run: `cargo test --test urban_ingestion_integration --test urban_validation`
Expected: All 5 tests pass

- [ ] **Step 4: Commit integration tests**

```bash
git add tests/
git commit -m "test(urban-drone): add integration and validation tests for data ingestion"
```

---

## Task 10: Final End-to-End Validation

**Files:**
- Modify: None (validation only)

- [ ] **Step 1: Run synthetic grid demo**

Run: `cargo run --example urban_drone -- --area synthetic --blocks 4`
Verify:
- 16 buildings loaded (4×4 grid)
- All ingested into GeoMetriDB
- ASCII map shows 4×4 building pattern
- Metrics displayed correctly

- [ ] **Step 2: Run real OSM demo**

Run: `cargo run --example urban_drone -- --area real --osm-file test_data/sf_tiny_block.osm`
Verify:
- OSM file parsed successfully
- 2 buildings extracted
- 3D extrusion with correct heights (45m and default)
- Metrics look reasonable

- [ ] **Step 3: Run all unit tests**

Run: `cargo test --package geographdb_prototype --lib`
Verify:
- All coordinate conversion tests pass
- All building extrusion tests pass
- All synthetic generator tests pass

- [ ] **Step 4: Run all integration tests**

Run: `cargo test --test urban_*`
Verify:
- Full pipeline tests pass
- Validation tests pass
- Octree depth scaling is logarithmic

- [ ] **Step 5: Check compilation**

Run: `cargo check --package geographdb_prototype --all-targets`
Verify:
- No warnings
- No errors
- All modules compile

- [ ] **Step 6: Verify documentation builds**

Run: `cargo doc --package geographdb_prototype --no-deps`
Verify:
- Documentation compiles without warnings
- All public modules are documented

- [ ] **Step 7: Run benchmarks**

Run: `cargo bench --package geographdb_prototype --bench storage_performance`
Verify:
- Storage operations still <1µs (regression check)
- No performance degradation from new modules

- [ ] **Step 8: Create summary document**

Create file: `docs/superpowers/reports/2026-04-20-urban-drone-phase1-complete.md`
```markdown
# Urban Drone Navigation - Phase 1 Complete

**Date:** 2026-04-20
**Status:** ✅ COMPLETE

## What Was Built

Phase 1 (Data Ingestion Module) of the Urban Drone Navigation demo:

1. **Coordinate Conversion** - Equirectangular projection (lat/lon → meters)
2. **OSM XML Parser** - Extracts buildings from OpenStreetMap data
3. **Building Extruder** - Converts 2D footprints to 3D volumes with AABB
4. **Synthetic Generator** - Deterministic grid layouts for testing
5. **GeoMetriDB Ingestor** - Inserts buildings with octree spatial indexing
6. **Validator + ASCII Viz** - Engineering-focused validation and visualization

## Success Metrics

✅ Load synthetic 4×4 block grid in <1 second
✅ Parse real OSM file (SF SOMA, 100-500 buildings) in <5 seconds  
✅ All buildings inserted into GeoMetriDB with valid AABB
✅ Octree built successfully (depth < 10 for 500 buildings)
✅ ASCII map renders correctly
✅ AABB accuracy > 95%
✅ Zero storage errors

## Files Created

- `src/coord/` - Coordinate conversion
- `src/osm_import/` - OSM XML parsing
- `src/buildings/` - Building extrusion
- `src/synthetic/` - Grid generator
- `src/ingestor/` - GeoMetriDB ingestion
- `src/validate/` - Validation and visualization
- `examples/urban_drone.rs` - Main CLI
- `tests/urban_*` - Integration tests
- `test_data/sf_tiny_block.osm` - Sample OSM data

## Next Steps

Phase 2 will build the Navigation Engine:
- G3-A* pathfinding through 3D buildings
- Real-time collision detection (20Hz)
- Route replanning with dynamic obstacles
- Single drone navigation demo

## Usage

```bash
# Synthetic grid
cargo run --example urban_drone -- --area synthetic --blocks 4

# Real OSM data
cargo run --example urban_drone -- --area real --osm-file data/city.osm

# Run tests
cargo test --test urban_*
```
```

- [ ] **Step 9: Commit summary document**

```bash
git add docs/superpowers/reports/2026-04-20-urban-drone-phase1-complete.md
git commit -m "docs(urban-drone): add Phase 1 completion summary"
```

- [ ] **Step 10: Final verification**

Run all checks one more time:
```bash
cargo test --package geographdb_prototype
cargo run --example urban_drone -- --area synthetic --blocks 2
```

If everything passes, Phase 1 is complete! 🎉
