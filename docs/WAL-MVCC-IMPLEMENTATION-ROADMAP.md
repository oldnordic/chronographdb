# WAL-MVCC Integration Implementation Roadmap

**Date**: 2025-11-07
**Status**: Ready for Implementation
**Total Tasks**: 33 (IDs 38-70)
**Estimated Duration**: 30-40 days (6-8 weeks)

---

## Executive Summary

This roadmap provides a complete implementation plan for integrating the existing TransactionManager with the Write-Ahead Log (WAL) subsystem to achieve full ACID guarantees with crash recovery in GeoGraphDB.

**Documents Created:**
- ✅ **PRD**: `.taskmaster/docs/prd-wal-mvcc-integration.txt` (comprehensive requirements)
- ✅ **Tasks**: `.taskmaster/tasks/tasks.json` (33 tasks with 150+ subtasks)
- ✅ **Analysis**: `docs/WAL-MVCC-INTEGRATION-ANALYSIS.md` (gap analysis)
- ✅ **This Roadmap**: Implementation guide and status tracking

---

## Project Structure

### Phase 1: MVCC Coordinator Extension (Tasks 38-45)
**Duration**: 7-10 days
**Goal**: Extend all 5 MVCC coordinators to understand transaction boundaries and version visibility states.

| Task ID | Title | Hours | Subtasks | Dependencies |
|---------|-------|-------|----------|--------------|
| 38 | Extend Storage Format for Transaction Tracking | 12 | 5 | None |
| 39 | Implement MVCC API (Tuple-MVCC) | 16 | 5 | 38 |
| 40 | Implement MVCC API (A+D-MVCC) | 14 | 4 | 39 |
| 41 | Implement MVCC API (RCU-SI) | 16 | 4 | 40 |
| 42 | Implement MVCC API (LSTS-MVCC) | 12 | 4 | 41 |
| 43 | Implement MVCC API (sCRDT-MVCC) | 14 | 4 | 42 |
| 44 | Create MVCC Coordinator Trait | 8 | 3 | 43 |
| 45 | Unit Tests for MVCC Transaction Ops | 16 | 5 | 44 |
| **Total** | **Phase 1** | **108 hours** | **34 subtasks** | |

**Key Deliverables:**
- Extended NodeRec/EdgeRec with tx_id and visibility fields
- TransactionalMvcc trait implemented for all 5 modes
- Comprehensive unit test suite (25+ tests)

---

### Phase 2: TransactionManager-WAL Integration (Tasks 46-52)
**Duration**: 5-7 days
**Goal**: Wire TransactionManager to WAL for durable 2-phase commit protocol.

| Task ID | Title | Hours | Subtasks | Dependencies |
|---------|-------|-------|----------|--------------|
| 46 | Extend WAL Entry Schema | 10 | 4 | 45 |
| 47 | Implement 2-Phase Commit Protocol | 20 | 5 | 46 |
| 48 | Integrate Operations with WAL Logging | 12 | 4 | 47 |
| 49 | Implement Transaction Error Handling | 10 | 4 | 48 |
| 50 | Update Lock Ordering Policy | 6 | 3 | 49 |
| 51 | Implement Group Commit Optimization | 14 | 4 | 50 |
| 52 | Integration Tests for TxManager-WAL | 12 | 4 | 51 |
| **Total** | **Phase 2** | **84 hours** | **28 subtasks** | |

**Key Deliverables:**
- WAL schema with BEGIN_TX, COMMIT_TX, ABORT_TX entries
- 2-Phase Commit: fsync → publish atomicity
- Group commit optimization (10-100x throughput improvement)
- Updated lock ordering: TxManager → WAL → Manifest → MVCC

---

### Phase 3: ARIES Recovery Protocol (Tasks 53-59)
**Duration**: 8-10 days
**Goal**: Implement ARIES-style 3-phase recovery to reconstruct consistent database state from WAL.

| Task ID | Title | Hours | Subtasks | Dependencies |
|---------|-------|-------|----------|--------------|
| 53 | Implement Recovery Analysis Phase | 16 | 4 | 52 |
| 54 | Implement Recovery Redo Phase | 18 | 5 | 53 |
| 55 | Implement Recovery Undo Phase | 14 | 4 | 54 |
| 56 | Handle Edge Case - Crash During Fsync | 10 | 3 | 55 |
| 57 | Handle Edge Case - Crash After Fsync | 12 | 4 | 56 |
| 58 | Implement Checkpoint Integration | 10 | 3 | 57 |
| 59 | Recovery Protocol Integration Tests | 14 | 5 | 58 |
| **Total** | **Phase 3** | **94 hours** | **28 subtasks** | |

**Key Deliverables:**
- 3-phase ARIES recovery (Analysis/Redo/Undo)
- Edge case handling (crash during fsync, after fsync, etc.)
- Checkpoint integration for incremental recovery
- Recovery idempotency validation

---

### Phase 4: Testing, Verification & Performance (Tasks 60-70)
**Duration**: 10-12 days
**Goal**: Comprehensive validation of correctness, crash safety, and performance.

| Task ID | Title | Hours | Subtasks | Dependencies |
|---------|-------|-------|----------|--------------|
| 60 | Crash Recovery Tests - Timing Scenarios | 20 | 7 | 59 |
| 61 | Crash Recovery Tests - Concurrent Scenarios | 14 | 3 | 60 |
| 62 | Crash Recovery Data Integrity Tests | 12 | 4 | 61 |
| 63 | Crash Recovery Edge Case Tests | 12 | 4 | 62 |
| 64 | Kani Formal Verification Proofs | 16 | 4 | 63 |
| 65 | Loom Concurrency Verification Tests | 16 | 4 | 64 |
| 66 | Performance Baseline & WAL Overhead | 12 | 4 | 65 |
| 67 | Recovery Performance Benchmarks | 10 | 4 | 66 |
| 68 | Integration with Existing Test Suites | 12 | 4 | 67 |
| 69 | Comprehensive Documentation | 16 | 5 | 68 |
| 70 | Final Validation & Production Sign-Off | 8 | 4 | 69 |
| **Total** | **Phase 4** | **148 hours** | **47 subtasks** | |

**Key Deliverables:**
- 15+ crash recovery scenarios validated
- Kani proofs for atomicity invariants
- Loom tests for concurrency correctness
- Performance validation (WAL overhead <10%)
- Complete documentation suite
- Production readiness sign-off

---

## Summary Statistics

### Total Effort
- **Tasks**: 33
- **Subtasks**: 137
- **Estimated Hours**: 434 hours
- **Estimated Duration**: 30-40 working days (6-8 weeks)

### Phase Breakdown
| Phase | Tasks | Hours | Percentage |
|-------|-------|-------|------------|
| Phase 1: MVCC Extension | 8 | 108 | 25% |
| Phase 2: WAL Integration | 7 | 84 | 19% |
| Phase 3: Recovery Protocol | 7 | 94 | 22% |
| Phase 4: Testing & Verification | 11 | 148 | 34% |

### Priority Distribution
- **Critical**: 8 tasks (Phase 1, 2, 3 foundations)
- **High**: 11 tasks (testing, verification, integration)
- **Medium**: 14 tasks (optimization, performance, documentation)

---

## Critical Path

The critical path through the project is:

```
Task 38 (Storage Format)
  → Task 39 (Tuple-MVCC)
  → Task 46 (WAL Schema)
  → Task 47 (2PC)
  → Task 53 (Recovery Analysis)
  → Task 54 (Recovery Redo)
  → Task 60 (Crash Tests)
  → Task 64 (Kani Proofs)
  → Task 70 (Production Sign-Off)
```

**Critical Path Duration**: ~28 days (minimum with no parallelization)

---

## Acceptance Criteria

### Functional Requirements ✅
- [ ] All 5 MVCC modes support transaction semantics
- [ ] 2-Phase Commit with fsync durability point implemented
- [ ] ARIES-style 3-phase crash recovery implemented
- [ ] Uncommitted versions invisible to concurrent readers
- [ ] Committed transactions survive any crash
- [ ] Uncommitted transactions rolled back after crash

### Quality Requirements ✅
- [ ] 15+ crash recovery scenarios pass
- [ ] Kani proofs verify atomicity invariants
- [ ] Loom tests pass with all interleavings
- [ ] All existing tests continue to pass
- [ ] Zero data loss for committed transactions
- [ ] Zero phantom reads from aborted transactions

### Performance Requirements ✅
- [ ] WAL overhead <10% (with group commit)
- [ ] Group commit achieves 10x+ throughput improvement
- [ ] Recovery time <1s per 10,000 WAL entries
- [ ] Memory overhead <30% (NodeRec expansion acceptable)

### Documentation Requirements ✅
- [ ] LOCK-ORDERING-POLICY.md updated with Transaction→WAL hierarchy
- [ ] WAL-MVCC-TRANSACTION-ARCHITECTURE.md created
- [ ] CRASH-RECOVERY-PROTOCOL.md created with 3-phase details
- [ ] 03-Storage-Engine-Architecture.md updated
- [ ] 24-USER-MANUAL.md updated with transaction examples

---

## Implementation Guidelines

### TDD Approach
For all phases, follow Test-Driven Development:
1. **RED**: Write failing test for acceptance criteria
2. **GREEN**: Implement minimal code to pass test
3. **REFACTOR**: Improve code quality while keeping tests green

### Quality Standards
- ❌ No `unimplemented!()` or `todo!()` macros
- ❌ No placeholder implementations
- ❌ No mock/stub code
- ✅ All code must be production-quality
- ✅ All tests must pass before moving to next task
- ✅ All subtasks must be completed before marking task done

### Lock Ordering Policy
**Strict enforcement**: `TxManager → WAL → Manifest → MVCC → Stores → Spatial`
- Add debug assertions for violations
- Document in code with comments
- Update LOCK-ORDERING-POLICY.md

### Error Handling
- Use typed errors (TransactionError enum)
- Never use unwrap() in production code
- Provide context with anyhow::Context
- Clean abort on any failure in commit path

---

## Risk Mitigation

### High-Risk Areas
1. **MVCC Mode Complexity** (5 different implementations)
   - Mitigation: Implement Tuple-MVCC first (simplest), then apply pattern
   - Test each mode independently before integration

2. **Recovery Edge Cases** (crash timing, partial entries)
   - Mitigation: Write crash tests BEFORE implementing recovery
   - Use Kani proofs for critical invariants

3. **Performance Regression** (WAL overhead)
   - Mitigation: Measure baseline early
   - Implement group commit optimization in Phase 2

4. **Lock Ordering Violations** (deadlocks)
   - Mitigation: Debug assertions + comprehensive testing
   - Leverage existing recursive lock regression tests

---

## Task-Master Integration

### Viewing Tasks
```bash
# Get all WAL-MVCC tasks
task-master get-tasks --status pending --tag wal-mvcc

# Get next task to work on
task-master next-task

# Get specific task details
task-master get-task 38
```

### Updating Task Status
```bash
# Mark task as in-progress
task-master set-task-status 38 in-progress

# Mark task as done
task-master set-task-status 38 done

# Update subtask status
task-master set-task-status 38.1 done
```

### Expanding Tasks
```bash
# Expand task into more subtasks
task-master expand-task 38 --num 5 --prompt "Need more detail on storage migration"
```

---

## Related Documentation

### Prerequisites
- [WAL-MVCC-INTEGRATION-ANALYSIS.md](./WAL-MVCC-INTEGRATION-ANALYSIS.md) - Gap analysis
- [WEEK1-TRANSACTION-IMPLEMENTATION.md](./WEEK1-TRANSACTION-IMPLEMENTATION.md) - Existing TransactionManager
- [ADR-001-3D-Native-Graph-Engine.md](./ADR-001-3D-Native-Graph-Engine.md) - Design intent

### Implementation References
- PostgreSQL MVCC: Tuple headers with xid, clog for tx status
- MySQL InnoDB: Redo log (WAL) + Undo log (MVCC)
- ARIES Recovery Protocol: Mohan et al., 1992

### Project Context
- [SESSION-6-FINAL-SUCCESS.md](./SESSION-6-FINAL-SUCCESS.md) - Recent work (7 deadlock bugs fixed)
- [LOCK-ORDERING-POLICY.md](./LOCK-ORDERING-POLICY.md) - Existing lock hierarchy
- [IMPROVEMENT-ROADMAP-V05.md](./IMPROVEMENT-ROADMAP-V05.md) - Other improvements

---

## Next Steps

### Immediate Actions
1. ✅ Review this roadmap and PRD
2. ⏳ **Start Task 38** (Extend Storage Format)
3. ⏳ Set up TDD test scaffolds for Phase 1
4. ⏳ Create feature branch: `feature/wal-mvcc-integration`

### Weekly Milestones
- **Week 1-2**: Complete Phase 1 (MVCC Extension)
- **Week 3**: Complete Phase 2 (WAL Integration)
- **Week 4-5**: Complete Phase 3 (Recovery Protocol)
- **Week 6-8**: Complete Phase 4 (Testing & Verification)

### Success Indicators
- All tasks marked "done" in task-master
- All acceptance criteria validated
- Production readiness sign-off completed
- Task 33 (Crash Recovery Testing) unblocked
- Task 37 (Production Readiness Checklist) unblocked

---

## Conclusion

This implementation roadmap provides a systematic, test-driven approach to integrating WAL with MVCC for full ACID compliance in GeoGraphDB. The 33 tasks with 137 subtasks ensure nothing is overlooked, and the 4-phase structure provides clear milestones and dependencies.

**Quality Philosophy**: Do it once, do it right. No shortcuts, no placeholders, no mocks—only production-grade code with comprehensive testing and formal verification.

---

**Document Version**: 1.0
**Date**: 2025-11-07
**Author**: Claude Code (Session 7)
**Status**: ✅ Ready for Implementation
