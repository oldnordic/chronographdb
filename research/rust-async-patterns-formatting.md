# Rust Async Patterns and Smart Formatting

## Overview

This document summarizes the key async patterns from the collected article and documentation, focusing on how these patterns should be recognized and properly formatted by a smart Rust formatter. The four key async patterns (structured concurrency with scopes, JoinSet for dynamic parallelism, actor-style workers with mpsc, and event streams with backpressure) require specific formatting approaches to maintain readability and performance characteristics.

## Pattern 1: Structured Concurrency with Scopes

### Concept
Group related async tasks and ensure coordinated cancellation when any task fails.

### Code Pattern
```rust
use tokio::task;
use tokio::sync::oneshot;

async fn fetch(id: u8) -> Result<String, &'static str> {
    if id == 2 { return Err("bad"); }
    Ok(format!("ok{}", id))
}

async fn run_group() -> Result<Vec<String>, &'static str> {
    let mut handles = Vec::new();
    let (tx, rx) = oneshot::channel::<()>();
    for i in 0..4 {
        let rx = rx.clone();
        let h = task::spawn(async move {
            // simple cooperative cancel
            tokio::select! {
                _ = rx => Err("cancelled"),
                r = fetch(i) => r
            }
        });
        handles.push(h);
    }
    // if any task fails, signal cancellation
    for h in handles {
        match h.await {
            Ok(Ok(v)) => println!("ok {}", v),
            _ => {
                let _ = tx.send(());
                return Err("group failed");
            }
        }
    }
    Ok(vec![])
}
```

### Formatting Considerations
- Proper indentation for nested async blocks
- Consistent formatting of `tokio::select!` macros
- Clear visual separation of cancellation logic
- Maintain readability of error propagation paths

## Pattern 2: JoinSet for Dynamic Parallelism

### Concept
Process many short-lived tasks with controlled concurrency without collecting all futures upfront.

### Code Pattern
```rust
use tokio::task::JoinSet;

async fn job(id: u32) -> u32 {
    // pretend work
    id * 2
}

async fn process_many(ids: Vec<u32>) -> Vec<u32> {
    let mut set = JoinSet::new();
    let mut out = Vec::new();
    for id in ids {
        set.spawn(job(id));
        if set.len() >= 64 {
            if let Some(res) = set.join_next().await {
                if let Ok(v) = res { out.push(v); }
            }
        }
    }
    while let Some(res) = set.join_next().await {
        if let Ok(v) = res { out.push(v); }
    }
    out
}
```

### Formatting Considerations
- Consistent indentation for JoinSet operations
- Clear formatting for conditional processing of results
- Maintain readability of concurrency limiting logic
- Proper formatting of `while let` patterns

## Pattern 3: Actor-Style Workers with MPSC

### Concept
Isolate state behind a single-threaded async worker using channels for command processing.

### Code Pattern
```rust
use tokio::sync::mpsc;

enum Cmd {
    Insert(String, u64),
    Get(String, tokio::sync::oneshot::Sender<Option<u64>>),
}

async fn actor(mut rx: mpsc::Receiver<Cmd>) {
    use std::collections::HashMap;
    let mut map = HashMap::new();
    while let Some(cmd) = rx.recv().await {
        match cmd {
            Cmd::Insert(k, v) => { map.insert(k, v); }
            Cmd::Get(k, tx) => {
                let _ = tx.send(map.get(&k).copied());
            }
        }
    }
}

async fn client(tx: mpsc::Sender<Cmd>) {
    let _ = tx.send(Cmd::Insert("x".to_string(), 1)).await;
}
```

### Formatting Considerations
- Clear formatting for command enums
- Consistent handling of channel message patterns
- Proper indentation for actor loop logic
- Maintain readability of command matching

## Pattern 4: Event Streams with Controlled Concurrency

### Concept
Apply backpressure using stream combinators with concurrency limits.

### Code Pattern
```rust
use futures::stream::{FuturesUnordered, StreamExt};

async fn process(item: u32) -> u32 {
    // pretend I/O
    item + 1
}

async fn stream_worker(mut src: impl tokio_stream::Stream<Item = u32> + Unpin) {
    let mut tasks = FuturesUnordered::new();
    while let Some(item) = src.next().await {
        tasks.push(process(item));
        if tasks.len() >= 32 {
            if let Some(res) = tasks.next().await {
                println!("done {}", res);
            }
        }
    }
    while let Some(res) = tasks.next().await {
        println!("done {}", res);
    }
}
```

### Formatting Considerations
- Consistent formatting for stream processing
- Clear separation of stream logic from processing
- Maintain readability of bounded concurrency patterns
- Proper formatting of `FuturesUnordered` operations

## Performance and Resource Management Formatting

### Bounded Resource Declaration
```rust
// Clear resource bounds
let (sender, receiver) = mpsc::channel::<Data>(/* capacity */ 100);
```

### Backpressure Implementation
```rust
// Explicit backpressure points
let _ = db_tx.send(merged).await;
```

### Concurrency Limits
```rust
// Visible concurrency controls
if set.len() >= 64 { /* processing logic */ }
```

## API Aggregator Example - Complete Pattern

### Before: Sequential Processing
```rust
async fn handle(req: Req) -> Result<Resp, Error> {
    let a = call_a(req.id).await?;
    let b = call_b(req.id).await?;
    let c = call_c(req.id).await?;
    let merged = merge(a,b,c);
    db_write(merged).await?;
    Ok(Resp::ok())
}
```

### After: Concurrent + JoinSet + Bounded Channels
```rust
use tokio::task::JoinSet;
use tokio::sync::mpsc;

async fn handle(req: Req, db_tx: mpsc::Sender<Data>) -> Result<Resp, Error> {
    let mut set = JoinSet::new();
    set.spawn(call_a(req.id));
    set.spawn(call_b(req.id));
    set.spawn(call_c(req.id));
    let mut parts = Vec::new();
    while let Some(r) = set.join_next().await {
        parts.push(r?);
    }
    let merged = merge_parts(parts);
    let _ = db_tx.send(merged).await;
    Ok(Resp::ok())
}
```

## Smart Formatter Features for Async Patterns

### 1. Pattern Recognition
A smart formatter should recognize and properly format:
- JoinSet usage patterns
- Structured concurrency with cancellation tokens
- Actor loops with channel receives
- Stream processing with bounded concurrency

### 2. Performance-Aware Formatting
- Highlight resource bounds and limits
- Maintain readability of performance-critical sections
- Format async error handling clearly
- Properly format timeout and cancellation logic

### 3. Async-Specific Linting
- Warn about unbounded channel usage
- Highlight potential deadlock scenarios
- Flag missing cancellation points
- Identify inefficient async patterns

### 4. Visual Indentation for Async Flow
- Consistent indentation for nested futures
- Clear visual separation of concurrent tasks
- Maintain readability of error propagation
- Format cancellation and timeout logic clearly

## Integration with Async Ecosystem

### Tokio Integration
- Recognize tokio::spawn patterns
- Format JoinSet operations consistently
- Handle mpsc channel patterns properly
- Format select! macros optimally

### Futures Integration
- Format FuturesUnordered operations
- Handle StreamExt methods properly
- Format combinators consistently

## Architecture Diagrams for Formatting

### 1. Structured Concurrency
```
Parent
  |
  +-- Task A
  |
  +-- Task B  <-- if B fails -> Parent signals cancel
  |
  +-- Task C
```

### 2. JoinSet Dynamic Fan-out
```
Input IDs --> [Spawner] --> JoinSet (in-flight cap 64)
                         |
                 Completed tasks -> Collector
```

### 3. Actor Worker
```
Clients --> mpsc channel --> Actor (single owner of state)
                             |
                          HashMap
```

### 4. Stream + Backpressure
```
Sources ---> Merged Stream -> Windowed concurrency (N=32) -> Worker pool -> Sink
```

## References from Collected Documents

The collected documents include:
- Article on 4 practical async patterns
- Async book chapters on streams and multiple futures
- Async book sections on join operations and selection
- Tokio implementation of JoinSet
- Tokio MPSC implementation
- Tokio task module documentation

## Conclusion

These async patterns represent important idioms in modern Rust async programming. A smart formatter should:

1. Recognize these patterns and apply consistent formatting
2. Maintain readability of concurrent and parallel code
3. Highlight resource management and bounds
4. Format error handling and cancellation clearly
5. Support the performance characteristics of each pattern
6. Integrate with async-specific linting and analysis

The patterns described provide clean, performant solutions to common async challenges while maintaining code clarity. Proper formatting helps developers understand and maintain these patterns effectively.