# Spatial Transformer: ROCmForge Integration Plan

**Date:** 2026-02-28
**Status:** Design Phase
**Base:** ROCmForge CPU inference (working, optimized SIMD kernels)

---

## Why ROCmForge is the Perfect Base

```
┌─────────────────────────────────────────────────────────────────┐
│                    ROCmForge Capabilities                       │
├─────────────────────────────────────────────────────────────────┤
│  ✅ CPU inference working (SIMD optimized)                      │
│  ✅ GGUF model loading (F32/F16/Q8_0/Q4_0/Q4_1/Q5_0/Q5_1...)   │
│  ✅ Phi3 architecture (fused QKV, SwiGLU)                       │
│  ✅ Deterministic repro + parity diagnostics                    │
│  ✅ Pure Rust - no FFI overhead                                │
│  ✅ You control the code - modify as needed                     │
└─────────────────────────────────────────────────────────────────┘
```

**vs llama.cpp FFI approach:**
- ❌ FFI overhead
- ❌ Not your code
- ❌ Harder to modify
- ❌ C++ dependency

---

## Architecture: ROCmForge + GeoGraphDB

```
┌─────────────────────────────────────────────────────────────────┐
│                   SPATIAL TRANSFORMER ENGINE                    │
├─────────────────────────────────────────────────────────────────┤
│                                                                  │
│  ┌─────────────────┐         ┌──────────────────────────┐      │
│  │   ROCmForge     │────────▶│   GeoGraphDB Spatial     │      │
│  │   CPU Engine    │         │   Memory Layer           │      │
│  │                 │         │                          │      │
│  │  • GGUF Load    │         │  • 3D semantic space     │      │
│  │  • Attention    │         │  • Token embeddings      │      │
│  │  • MLP/SwiGLU   │         │  • Knowledge vectors     │      │
│  │  • Sampler      │◀────────│  • Temporal window       │      │
│  └─────────────────┘         │  • Octree indexing       │      │
│         │                   └──────────────────────────┘      │
│         │                                                          │
│         ▼                                                          │
│   Logits                                                          │
│         │                                                          │
│         └──────────────┬───────────────────────┐                  │
│                        │                       │                  │
│                        ▼                       ▼                  │
│              Base logits            Spatial bias (logit)          │
│                        │                       │                  │
│                        └───────────┬───────────┘                  │
│                                    ▼                              │
│                           Biased logits                         │
│                                    │                             │
│                                    ▼                             │
│                                 Output                          │
│                                                                  │
└─────────────────────────────────────────────────────────────────┘
```

---

## Integration Points

### 1. Sampler Extension (Key Integration Point)

**File:** `src/sampler/spatial_sampler.rs`

```rust
use crate::sampler::Sampler;
use geographdb_prototype::spatial::octree::Octree;

/// Spatial bias applied to logits before sampling
pub struct SpatialBias {
    octree: Octree,
    knowledge: Vec<KnowledgeEntry>,
    temporal_window: Vec<(u64, f32)>, // (entry_id, time)
    current_time: f32,
}

pub struct KnowledgeEntry {
    id: u64,
    token_id: u32,
    embedding: Vec<f32>,
    position: Vec3,
    access_count: u64,
}

impl SpatialBias {
    /// Apply spatial bias to logits
    pub fn apply_to_logits(&self, logits: &mut [f32], token_embedding: &[f32]) {
        // Query spatial memory for related concepts
        let nearby = self.query_nearby(token_embedding, 100.0);

        // Boost logits for related tokens
        for entry in nearby {
            if (entry.token_id as usize) < logits.len() {
                logits[entry.token_id as usize] += 0.5; // configurable bias
            }
        }
    }

    fn query_nearby(&self, embedding: &[f32], radius: f32) -> Vec<&KnowledgeEntry> {
        // Map embedding to 3D position
        let pos = self.embedding_to_3d(embedding);

        // Query octree
        let nearby_nodes = self.octree.query_sphere(pos, radius);

        // Return knowledge entries
        nearby_nodes.iter()
            .filter_map(|n| self.knowledge.get(n.id as usize))
            .collect()
    }

    fn embedding_to_3d(&self, embedding: &[f32]) -> Vec3 {
        // Simple projection: use first 3 dimensions
        // In production: use PCA or learned projection
        Vec3::new(embedding[0], embedding[1], embedding[2])
    }
}

/// Wrapper around ROCmForge sampler with spatial bias
pub struct SpatialSampler {
    base: Sampler,
    spatial_bias: SpatialBias,
    config: SpatialConfig,
}

pub struct SpatialConfig {
    pub enable_bias: bool,
    pub bias_weight: f32,
    pub spatial_radius: f32,
}

impl SpatialSampler {
    pub fn sample(&mut self, logits: &mut [f32], token_embedding: &[f32]) -> u32 {
        // Apply spatial bias before sampling
        if self.config.enable_bias {
            self.spatial_bias.apply_to_logits(logits, token_embedding);
        }

        // Use base sampler
        self.base.sample(logits)
    }

    /// Add new knowledge to spatial memory
    pub fn learn(&mut self, token_id: u32, embedding: &[f32]) {
        let position = self.spatial_bias.embedding_to_3d(embedding);
        // Add to octree and knowledge store
    }
}
```

### 2. Token Embedding Extraction

**File:** `src/embedding_extractor.rs` (new)

```rust
/// Extract token embeddings from ROCmForge forward pass
pub struct EmbeddingExtractor {
    // Hook into the model to get per-token embeddings
    // Can be extracted from residual stream or token embeddings layer
}

impl EmbeddingExtractor {
    pub fn extract_token_embedding(&self, token_id: u32) -> Vec<f32> {
        // Get embedding from model's embedding layer
        // This is the input to the first transformer layer
    }

    pub fn extract_residual_stream(&self, layer: usize, token_id: u32) -> Vec<f32> {
        // Get residual stream at specific layer
        // Better semantic representation than embeddings
    }
}
```

### 3. CLI Integration

**File:** `src/bin/spatial_rocmforge.rs`

```rust
use rocmforge::engine::InferenceEngine;
use geographdb_prototype::spatial::SpatialMemory;

struct SpatialInferenceEngine {
    base: InferenceEngine,
    spatial_memory: SpatialMemory,
}

impl SpatialInferenceEngine {
    pub fn generate(&mut self, prompt: &str, max_tokens: usize) -> Result<String> {
        let mut tokens = self.base.tokenize(prompt)?;
        let mut output = String::new();

        for _ in 0..max_tokens {
            // Forward pass
            let logits = self.base.forward(&tokens)?;

            // Get embedding for last token
            let embedding = self.base.get_token_embedding(*tokens.last().unwrap())?;

            // Apply spatial bias
            let biased_logits = self.spatial_memory.apply_bias(&logits, &embedding);

            // Sample
            let next_token = self.base.sample(&biased_logits)?;
            output.push_str(&self.base.token_to_string(next_token));
            tokens.push(next_token);
        }

        Ok(output)
    }

    pub fn learn(&mut self, token: &str, related: Vec<String>) -> Result<()> {
        let token_id = self.base.tokenize(token)?[0];
        let embedding = self.base.get_token_embedding(token_id)?;
        self.spatial_memory.add_knowledge(token_id, embedding, related)?;
        Ok(())
    }
}
```

---

## Implementation Plan

### Phase 1: Extract Embeddings (1 week)

- [ ] Add embedding extraction to ROCmForge
- [ ] Expose token embeddings from embedding layer
- [ ] Expose residual stream from final layer
- [ ] Test embedding extraction

### Phase 2: Spatial Memory Module (1-2 weeks)

- [ ] Create `src/spatial/` module in ROCmForge
- [ ] Implement `SpatialMemory` with GeoGraphDB octree
- [ ] Implement token → 3D semantic mapper
- [ ] Add knowledge learning interface

### Phase 3: Sampler Integration (1 week)

- [ ] Extend `Sampler` with spatial bias
- [ ] Integrate with existing sampler
- [ ] Configurable bias weight and radius
- [ ] Add temporal window tracking

### Phase 4: CLI and Testing (1 week)

- [ ] Add `--spatial` flag to CLI
- [ ] Add `--learn` flag for knowledge injection
- [ ] Benchmark spatial vs non-spatial
- [ ] Quality evaluation

---

## File Structure

```
ROCmForge/
├── src/
│   ├── spatial/              # NEW MODULE
│   │   ├── mod.rs
│   │   ├── memory.rs         # SpatialMemory implementation
│   │   ├── mapper.rs         # Token → 3D semantic mapper
│   │   └── knowledge.rs      # KnowledgeEntry types
│   ├── sampler/
│   │   ├── spatial_sampler.rs # NEW: Extended sampler
│   │   └── ...
│   ├── embedding_extractor.rs # NEW: Extract embeddings
│   └── bin/
│       └── spatial_rocmforge.rs # NEW: CLI
├── Cargo.toml                # Add geographdb_prototype dependency
└── models/
    └── spatial_memory.db     # Spatial knowledge storage
```

---

## Dependencies

Add to `Cargo.toml`:

```toml
[dependencies]
# GeoGraphDB for spatial indexing
geographdb_prototype = { path = "../geometric_db_concept" }

# 3D math
glam = "0.25"

# For persistent spatial memory
sled = "0.34"  # or rocksdb
```

---

## Usage

### Generate with Spatial Memory

```bash
# Build spatial version
cargo build --release --bin spatial_rocmforge

# Generate with spatial bias enabled
spatial_rocmforge \
  --model ./models/phi-3-q5_k.gguf \
  --prompt "Explain geometric databases" \
  --enable-spatial \
  --spatial-radius 100.0 \
  --bias-weight 0.5 \
  --max-tokens 256
```

### Add Knowledge

```bash
# Add new knowledge to spatial memory
spatial_rocmforge \
  --model ./models/phi-3-q5_k.gguf \
  --learn "geometric_database:graph,spatial,database" \
  --learn "spatial_transformer:transformer,geometric_database"

# Knowledge persists to spatial_memory.db
```

### Evaluate

```bash
# Compare with and without spatial memory
spatial_rocmforge --model phi-3.gguf --prompt "..." --no-spatial
spatial_rocmforge --model phi-3.gguf --prompt "..." --enable-spatial
```

---

## Advantages Over llama.cpp FFI

| Aspect | llama.cpp FFI | ROCmForge Native |
|--------|---------------|------------------|
| Control | Limited (C++ code) | Full (your code) |
| Overhead | FFI boundary | None (pure Rust) |
| SIMD | Locked in | Optimized by you |
| Modification | Hard (PR upstream) | Easy (you own it) |
| Debugging | C++ + Rust | Rust only |
| Compilation | Two toolchains | One (cargo) |

---

## Next Steps

1. **Clone ROCmForge to geometric_db_concept** as sibling or submodule
2. **Add geographdb_prototype dependency** to ROCmForge
3. **Create `src/spatial/` module** with basic SpatialMemory
4. **Extract embeddings** from existing forward pass
5. **Wire up sampler** with spatial bias
6. **Test with small model** (Phi-3 Q5_K)

---

**Status: Plan Ready ✅**
**Next: Start Phase 1 (Extract Embeddings)**
