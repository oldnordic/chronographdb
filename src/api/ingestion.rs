//! Data ingestion from CSV and JSON files.

use super::{GeoGraph, Node};
use anyhow::{Context, Result};
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

/// CSV format for nodes: id,x,y,z[,properties...]
/// Example: 1,48.8566,2.3522,0.0
pub fn import_nodes_csv(db: &mut GeoGraph, path: impl AsRef<Path>) -> Result<usize> {
    let file = File::open(path.as_ref())
        .with_context(|| format!("Failed to open nodes CSV: {:?}", path.as_ref()))?;
    let reader = BufReader::new(file);

    let mut count = 0;
    let mut lines = reader.lines();

    // Skip header if present
    if let Some(Ok(first_line)) = lines.next() {
        if !first_line.starts_with(char::is_numeric) {
            // It's a header, skip it
        } else {
            // It's data, process it
            if let Some(node) = parse_node_line(&first_line)? {
                db.insert_node(node.x, node.y, node.z, node.properties)?;
                count += 1;
            }
        }
    }

    // Process remaining lines
    for line_result in lines {
        let line = line_result?;
        if line.trim().is_empty() {
            continue;
        }

        if let Some(node) = parse_node_line(&line)? {
            db.insert_node(node.x, node.y, node.z, node.properties)?;
            count += 1;
        }
    }

    Ok(count)
}

/// CSV format for edges: src,dst,weight
/// Example: 1,2,878.0
pub fn import_edges_csv(db: &mut GeoGraph, path: impl AsRef<Path>) -> Result<usize> {
    let file = File::open(path.as_ref())
        .with_context(|| format!("Failed to open edges CSV: {:?}", path.as_ref()))?;
    let reader = BufReader::new(file);

    let mut count = 0;
    let mut lines = reader.lines();

    // Skip header if present
    if let Some(Ok(first_line)) = lines.next() {
        if !first_line.starts_with(char::is_numeric) {
            // It's a header, skip it
        } else {
            // It's data, process it
            if let Some((src, dst, weight)) = parse_edge_line(&first_line)? {
                db.insert_edge(src, dst, weight)?;
                count += 1;
            }
        }
    }

    // Process remaining lines
    for line_result in lines {
        let line = line_result?;
        if line.trim().is_empty() {
            continue;
        }

        if let Some((src, dst, weight)) = parse_edge_line(&line)? {
            db.insert_edge(src, dst, weight)?;
            count += 1;
        }
    }

    Ok(count)
}

fn parse_node_line(line: &str) -> Result<Option<Node>> {
    let parts: Vec<&str> = line.split(',').collect();

    if parts.len() < 4 {
        return Ok(None); // Skip invalid lines
    }

    let _id: u64 = parts[0]
        .trim()
        .parse()
        .with_context(|| format!("Invalid node ID: {}", parts[0]))?;
    let x: f32 = parts[1]
        .trim()
        .parse()
        .with_context(|| format!("Invalid x coordinate: {}", parts[1]))?;
    let y: f32 = parts[2]
        .trim()
        .parse()
        .with_context(|| format!("Invalid y coordinate: {}", parts[2]))?;
    let z: f32 = parts[3]
        .trim()
        .parse()
        .with_context(|| format!("Invalid z coordinate: {}", parts[3]))?;

    Ok(Some(Node {
        id: _id,
        x,
        y,
        z,
        properties: HashMap::new(),
    }))
}

fn parse_edge_line(line: &str) -> Result<Option<(u64, u64, f32)>> {
    let parts: Vec<&str> = line.split(',').collect();

    if parts.len() < 3 {
        return Ok(None); // Skip invalid lines
    }

    let src: u64 = parts[0]
        .trim()
        .parse()
        .with_context(|| format!("Invalid source ID: {}", parts[0]))?;
    let dst: u64 = parts[1]
        .trim()
        .parse()
        .with_context(|| format!("Invalid destination ID: {}", parts[1]))?;
    let weight: f32 = parts[2]
        .trim()
        .parse()
        .with_context(|| format!("Invalid weight: {}", parts[2]))?;

    Ok(Some((src, dst, weight)))
}

impl GeoGraph {
    /// Import nodes from a CSV file.
    ///
    /// # CSV Format
    /// ```csv
    /// id,x,y,z
    /// 1,48.8566,2.3522,0.0
    /// 2,52.5200,13.4050,0.0
    /// ```
    ///
    /// # Arguments
    /// * `path` - Path to nodes CSV file
    ///
    /// # Returns
    /// Number of nodes imported
    pub fn import_nodes_csv(&mut self, path: impl AsRef<Path>) -> Result<usize> {
        import_nodes_csv(self, path)
    }

    /// Import edges from a CSV file.
    ///
    /// # CSV Format
    /// ```csv
    /// src,dst,weight
    /// 1,2,878.0
    /// 2,3,932.0
    /// ```
    ///
    /// # Arguments
    /// * `path` - Path to edges CSV file
    ///
    /// # Returns
    /// Number of edges imported
    pub fn import_edges_csv(&mut self, path: impl AsRef<Path>) -> Result<usize> {
        import_edges_csv(self, path)
    }
}
