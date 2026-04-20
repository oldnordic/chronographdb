# llama.cpp Plus GeoGraphDB Spatial Memory Integration

**Date:** 2026-02-28
**Status:** Design Phase
**Approach:** Option A - Spatial Memory Layer via FFI

---

## Overview

Use llama.cpp for optimized inference + GeoGraphDB as spatial knowledge base.

Key insight: Don't fight the kernels. llama.cpp already has optimized CPU/GPU code. We add spatial memory as a bias layer.

---

## Architecture

```
User Prompt
    │
    ▼
┌─────────────────┐     ┌─────────────────────────────────┐
│   llama.cpp     │────▶│   GeoGraphDB Spatial Memory     │
│   (inference)   │     │   - 3D semantic space           │
│                 │     │   - Token embeddings            │
└─────────────────┘     │   - Knowledge vectors           │
    │                   └─────────────────────────────────┘
    │                        │
    ▼                        ▼
Base logits           Spatial context bias
    │                        │
    └────────────┬───────────┘
                 ▼
          Biased logits output
```

---

## Implementation Plan

### Phase 1: Basic FFI (1-2 weeks)

Create llama_cpp_rs crate with:
- Model loading
- Tokenization
- Basic inference
- No spatial yet

### Phase 2: Spatial Memory (2-3 weeks)

- SpatialMemory struct using GeoGraphDB octree
- Token to 3D semantic mapper (hash-based first)
- Query nearby knowledge
- Compute logit bias

### Phase 3: Knowledge Learning (1-2 weeks)

- add_knowledge() function
- Persist to disk
- Load/save knowledge base

### Phase 4: Evaluation (1-2 weeks)

- Benchmark spatial vs non-spatial
- Measure quality
- Test knowledge expansion

---

## Key Components

### 1. SpatialMemory

Stores knowledge vectors in 3D semantic space using GeoGraphDB octree.

Functions:
- add_knowledge(token, embedding, related)
- query(embedding, radius) -> nearby knowledge
- compute_bias(token_id, vocab_size) -> bias vector
- update_temporal(active_ids) for 4th dimension

### 2. SemanticMapper

Maps token embeddings to 3D coordinates.

Options:
- Hash-based (deterministic, no training)
- Projection matrix (PCA or learned)
- Learned clustering

### 3. SpatialInferenceEngine

Main integration:
- Wraps llama.cpp context
- Manages spatial memory
- Applies logit bias per token
- Handles knowledge learning

---

## Usage

### Basic Generation

```bash
spatial_llama \
  --model ./models/llama-7b.gguf \
  --prompt "What is a geometric database?" \
  --max-tokens 256
```

### With Spatial Memory

```bash
spatial_llama \
  --model ./models/llama-7b.gguf \
  --prompt "Explain geometric databases" \
  --enable-spatial \
  --spatial-radius 100.0 \
  --bias-weight 0.5
```

### Adding Knowledge

```bash
spatial_llama \
  --model ./models/llama-7b.gguf \
  --learn "geometric_database:graph,spatial,database" \
  --learn "spatial_transformer:transformer,spatial"
```

---

## Expected Results

Performance:
- Small overhead from spatial queries (~10% slower)
- Offset by quality improvements
- Better fact accuracy
- Lower hallucination rate

Capabilities:
- Add facts without retraining
- Retrieve related concepts spatially
- Temporal context window
- Cross-domain knowledge linking

---

## Migration Path to Option B

Phase 2A: Add parameter sharding to llama.cpp backend
Phase 2B: Train native spatial model
Phase 2C: Full migration to native spatial inference

---

**Status: Design Complete**
**Next: Start Phase 1 (Basic FFI)**
