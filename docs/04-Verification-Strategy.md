# GeoGraphDB: Verification Strategy

To ensure the correctness and robustness of GeoGraphDB, a multi-pronged verification strategy will be employed, leveraging formal methods, model checking, and specification-based testing. This approach allows us to prove high-level mathematical properties, check for low-level implementation bugs, and define clear, enforceable contracts for our code.

---

### A. Lean — Theorem Proving

**Tool:** [Lean](https://leanprover.github.io/) is an interactive theorem prover used for verifying mathematical proofs.

**Purpose:** To prove the correctness of the core mathematical assumptions and algorithms.

**Verification Targets:**

1.  **Admissibility of G3-A* Heuristic:**
    - **Theorem:** Prove that the geometric heuristic `h(x) = α * ||p(x) - p(t)||²` is admissible (i.e., never overestimates the true cost) when `α ≤ 1` and all edge weights are non-negative.
    - **Proof:** This will rely on the triangle inequality.
    - **Impact:** Guarantees that the G3-A* algorithm returns a provably optimal path according to the defined cost function.

2.  **Soundness of Octree Pruning:**
    - **Lemma:** Prove that if a query sphere `B(q, R)` does not intersect an Octree cell's bounding box, then no node within that cell can be inside the sphere.
    - **Proof:** Based on simple geometric exclusion criteria (`||c - q||₂ - r > R`).
    - **Impact:** Guarantees that the OAKN algorithm is complete (i.e., it never misses a valid node) by proving its pruning logic is sound.

3.  **Submodularity of SSRS-3D Objective:**
    - **Theorem:** Prove that the objective function `F(S)` used for graph summarization is a monotone submodular set function.
    - **Impact:** Guarantees that the simple greedy selection algorithm provides a `(1 - 1/e)`-approximation of the optimal solution, giving us strong theoretical bounds on the quality of our graph summaries.

**Artifacts:** A set of `.lean` files containing the formal theorems and their proofs, which can be checked by the Lean compiler.

---

### B. Kani — Rust Model Checking

**Tool:** [Kani](https://github.com/model-checking/kani) is a bit-precise model checker for Rust.

**Purpose:** To find low-level bugs in the Rust implementation, such as panics, arithmetic overflows, and assertion failures.

**Verification Targets:**

1.  **Arithmetic Safety:**
    - **Harness:** Write Kani harnesses that generate arbitrary but bounded floating-point coordinates and assert that distance calculations do not result in `NaN` or overflows.
    - **Property:** Check for l2-norm monotonicity for collinear points.

2.  **G3-A* Invariants:**
    - **Harness:** On small, bounded graphs (e.g., ≤ 32 nodes), assert that key A* invariants hold during execution:
        - The `g`-value (cost from start) for a node never decreases after it has been popped from the priority queue.
        - The algorithm terminates with a valid path if one exists.

3.  **Octree Range Search Correctness:**
    - **Harness:** With a stubbed Octree, assert that pruned cells are truly outside the query sphere and that no node inside the query radius is missed.

**Artifacts:** A suite of `#[kani::proof]` functions integrated into the codebase. These proofs will be run on CI for every change to catch regressions.

---

### C. Dafny — Specification and Refinement

**Tool:** [Dafny](https://dafny.org/) is a programming language with a built-in specification and verification system.

**Purpose:** To write high-level behavioral specifications and prove that the Rust code refines (correctly implements) them.

**Verification Targets:**

1.  **Path Specification:**
    - **Postcondition:** Define a formal postcondition for the `g3_a_star` function stating that "the returned path is a valid walk from `s` to `t`, and its cost is minimal among all possible paths."

2.  **Octree Specification:**
    - **Postcondition:** Define a contract for the `NEAR` operator: "the query returns all nodes within radius `R` and no nodes outside of it."

3.  **Refinement Mapping:**
    - **Mapping:** Formally map the abstract mathematical cost function `C(e)` to the concrete Rust implementation, including floating-point arithmetic.

**Artifacts:** A set of `.dfy` files containing the formal contracts. These specifications serve as both documentation and a verifiable guarantee of correctness.
