# GeoGraphDB — RCU-SI (Read-Copy-Update Snapshot Isolation) PRD (v1)

## 1. Introduction/Overview

The GeoGraphDB system needs the RCU-SI (Read-Copy-Update Snapshot Isolation) mode as part of its five-MVCC architecture. This PRD outlines the implementation of RCU-SI, a generation-based octree copy approach where writers build new subtrees off-path, then publish a single atomic pointer swap guarded by a global epoch barrier. Readers pin a generation and never block.

## 2. Goals

✅ Implement RCU-SI with generation-based octree copies  
✅ Enable writers to build new subtrees off-path and publish via atomic pointer swap  
✅ Provide readers that pin generation and never block  
✅ Support read-heavy zones, large static tiles, precomputed navigation meshes  
✅ Enable extreme read throughput with simple reader code  
✅ Ensure simpler alternative to A+D for parts that don't churn as much  
✅ Enable coexistence with A+D: hot voxels use A+D; cold tiles use RCU-SI  
✅ Support verification with Loom (swap vs. read pinning), Lean (monotone generation visibility), Kani (epoch arithmetic), Dafny (quiescent state protocol)  

## 3. User Stories

| Story |
|-------|
| As a GeoGraphDB developer, I need RCU-SI so I can have extreme read throughput with simple reader code. |
| As a GeoGraphDB system, I need generation-based octree copies so writers build new subtrees off-path. |
| As a GeoGraphDB client, I need atomic pointer swap guarded by global epoch barrier so readers never block. |
| As a GeoGraphDB maintainer, I need readers that pin generation so they remain consistent. |
| As a GeoGraphDB system, I need simpler alternative to A+D for parts that don't churn as much. |
| As a GeoGraphDB developer, I need coexistence with A+D: hot voxels use A+D; cold tiles use RCU-SI. |
| As a GeoGraphDB system, I need verification hooks so I can prove correctness with Loom, Lean, Kani, and Dafny. |

## 4. Functional Requirements

1. The system must implement generation-based octree copies with off-path subtree building.
2. The system must enable writers to build new subtrees off-path, then publish via atomic pointer swap.
3. The system must provide readers that pin a generation and never block.
4. The system must support read-heavy zones, large static tiles, and precomputed navigation meshes.
5. The system must enable extreme read throughput with simple reader code.
6. The system must provide simpler alternative to A+D for parts that don't churn as much.
7. The system must enable coexistence with A+D: hot voxels use A+D; cold tiles use RCU-SI.
8. The system must support verification with Loom (swap vs. read pinning), Lean (monotone generation visibility), Kani (epoch arithmetic), Dafny (quiescent state protocol).
9. The system must provide APIs for generation creation, atomic swap, and reader pinning.
10. The system must maintain compatibility with existing spatial algorithms.

## 5. Non-Goals (Out of Scope)

❌ Full spatial index versioning (covered by Tuple-MVCC and A+D-MVCC)  
❌ Anchor+Delta versioning (covered by A+D-MVCC)  
❌ Log-structured temporal slices (covered by LSTS)  
❌ Spatial CRDTs with fenced merges (covered by sCRDT-MVCC)  
❌ Distributed MVCC across multiple nodes  
❌ Advanced conflict resolution beyond basic visibility  

## 6. Design Considerations

The RCU-SI implementation will use generation-based copying with these key components:

**Generation-Based Copying**:
- Each subtree has a gen_id
- Transaction creates new subtree (copy-on-write) with gen_id'
- Publish via atomic swap + epoch advance
- Fine for moderate write rates; deltas are consolidated before publish

**Off-Path Building**:
- Writers build new subtrees off-path without blocking readers
- Consolidate deltas before publish to minimize overhead
- Atomic pointer swap ensures consistent view for all readers

**Reader Pinning**:
- Readers pin a generation to ensure consistency
- Never block during pinning operations
- Simple code path for maximum throughput

**Global Epoch Barrier**:
- Guard atomic pointer swaps with global epoch barrier
- Ensure monotonic generation visibility
- Quiescent state protocol for garbage collection

**Mode Coexistence**:
- Hot voxels use A+D-MVCC for precise snapshot geometry
- Cold tiles use RCU-SI for blazing reads
- Placement policy determines which mode to use

## 7. Technical Considerations

- Generation format with unique identifiers for subtrees
- Off-path subtree building with copy-on-write semantics
- Atomic pointer swap with global epoch barrier
- Reader pinning with generation consistency
- Quiescent state protocol for garbage collection
- Integration with existing octree implementation
- Memory mapping compatibility with generation-based copies
- Thread safety for concurrent readers and writers
- Garbage collection of obsolete generations
- Verification integration with Loom, Lean, Kani, and Dafny

## 8. Success Metrics

- ✅ Generation-based octree copies with off-path subtree building implemented
- ✅ Writers build new subtrees off-path and publish via atomic pointer swap
- ✅ Readers pin generation and never block
- ✅ Support for read-heavy zones, large static tiles, precomputed navigation meshes
- ✅ Extreme read throughput with simple reader code
- ✅ Simpler alternative to A+D for parts that don't churn as much
- ✅ Coexistence with A+D: hot voxels use A+D; cold tiles use RCU-SI
- ✅ Verification hooks implemented for Loom, Lean, Kani, and Dafny
- ✅ APIs for generation creation, atomic swap, and reader pinning
- ✅ Compatibility with existing spatial algorithms maintained

## 9. Open Questions

- How to efficiently manage generation identifiers for subtrees?
- What is the optimal consolidation strategy for deltas before publish?
- How to implement atomic pointer swap with global epoch barrier?
- What is the best reader pinning mechanism for generation consistency?
- How to handle quiescent state protocol for garbage collection?
- What placement policy determines hot vs. cold tile classification?
- How to integrate verification hooks with existing testing infrastructure?
- What is the performance impact of generation-based copying?