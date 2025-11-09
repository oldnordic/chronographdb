# GeoGraphDB Examples

## API Usage Example

Basic usage of the GeoGraphDB public API:

```bash
cargo run --example api_usage
```

Demonstrates:
- Opening/creating a database
- Inserting nodes with 3D coordinates
- Creating edges between nodes
- Spatial queries (radius search)

## CSV Import Example

Bulk data loading from CSV files:

```bash
cargo run --example csv_import
```

Demonstrates:
- Creating sample CSV data
- Importing nodes from CSV
- Importing edges from CSV
- Querying imported data

### CSV Format

**Nodes CSV** (`nodes.csv`):
```csv
id,x,y,z
1,48.8566,2.3522,0.0
2,52.5200,13.4050,0.0
```

**Edges CSV** (`edges.csv`):
```csv
src,dst,weight
1,2,878.0
2,3,932.0
```

## CLI Import Command

Use the command-line interface for production imports:

```bash
# Import both nodes and edges
cargo run --bin geographdb -- import \
  --nodes data/nodes.csv \
  --edges data/edges.csv \
  --db-path ./data/mydb

# Import only nodes
cargo run --bin geographdb -- import \
  --nodes data/nodes.csv \
  --db-path ./data/mydb
```

## Performance Notes

- CSV import uses WAL batching for fast bulk inserts
- Spatial indexing (Octree) updates happen automatically
- LSTS temporal slices are populated during ingestion
- Expected throughput: ~1000-5000 nodes/sec (depends on hardware)
