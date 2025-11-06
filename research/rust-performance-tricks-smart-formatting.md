# Rust Performance Optimization and Smart Formatting
## 10 Rust Tricks Every Senior Engineer Knows (But Juniors Miss) - Applied to Formatting

## Overview

This document synthesizes the key concepts from the "10 Rust Tricks Every Senior Engineer Knows" article with official Rust documentation about performance optimization, focusing on how these performance patterns should be recognized and formatted by smart formatting tools. Understanding these patterns is essential for building formatting tools that recognize idiomatic high-performance Rust code and apply appropriate formatting rules.

## The Ten Performance Optimization Tricks and Their Formatting Implications

### 1. Pre-allocate: Avoid Repeated Reallocations

#### Performance Trick
```rust
// Bad: No pre-allocation
fn gather_slow(n: usize) -> Vec<u64> {
    let mut v = Vec::new();
    for i in 0..n {
        v.push(i as u64);
    }
    v
}

// Good: Pre-allocate with known size
fn gather_fast(n: usize) -> Vec<u64> {
    let mut v = Vec::with_capacity(n);
    for i in 0..n {
        v.push(i as u64);
    }
    v
}
```

#### Smart Formatting Considerations
- **Clear visual distinction** between pre-allocated and non-pre-allocated versions
- **Comment placement** to explain performance motivations
- **Consistent parameter naming** for capacity values
- **Proper indentation** for capacity-based initialization

```rust
// Smart formatter should recognize pre-allocation patterns:
fn process_batch(items: Vec<Item>) -> Vec<ProcessedItem> {
    // Pre-allocate with known size for performance
    let mut results = Vec::with_capacity(items.len());
    
    for item in items {
        results.push(process_item(item));
    }
    
    results
}
```

#### Formatting Guidelines for Pre-allocation
1. Place capacity comments on the same line as initialization when brief
2. Use separate comment lines for complex capacity calculations
3. Maintain consistent naming for capacity parameters (`capacity`, `n`, `len`, etc.)
4. Align with iterator patterns when processing known-size collections

### 2. Avoid Cloning: Move or Take Instead

#### Performance Trick
```rust
// Bad: Cloning in loops
struct Cache { key: String }
fn process_bad(mut c: Cache) -> String {
    c.key.clone() // Unnecessary clone
}

// Good: Move semantics with take()
struct Cache { key: Option<String> }
fn process_good(mut c: Cache) -> String {
    if let Some(k) = c.key.take() {  // Move instead of clone
        k
    } else {
        String::from("default")
    }
}
```

#### Smart Formatting Considerations
- **Visual distinction** between clone() and take() patterns
- **Clear indication** of ownership transfer
- **Consistent formatting** for Option handling
- **Proper indentation** for conditional moves

```rust
// Smart formatter should recognize move semantics patterns:
fn handle_cache_entry(mut cache: Cache) -> Result<String, Error> {
    // Move ownership instead of cloning for performance
    let key = cache.key
        .take()
        .ok_or(Error::MissingKey)?;
    
    process_key(key)
}
```

#### Formatting Guidelines for Move Semantics
1. Highlight `take()` calls with clear visual separation
2. Use consistent formatting for `Option::take()` patterns
3. Place comments near ownership transfer operations
4. Maintain readability of conditional move logic

### 3. Use Slices and References: Zero-Copy When Parsing

#### Performance Trick
```rust
// Bad: Owned strings in parsing
fn parse_fields_bad(s: &str) -> Vec<String> {
    s.split(',')
        .map(|part| part.to_string())  // Allocates new String
        .collect()
}

// Good: Zero-copy slices
fn parse_fields_good(s: &str) -> Vec<&str> {
    s.split(',')  // Zero-copy parsing
        .collect()
}
```

#### Smart Formatting Considerations
- **Clear visual indication** of zero-copy patterns
- **Consistent return type formatting** for slices vs owned strings
- **Proper spacing** around split operations
- **Appropriate line breaks** for iterator chains

```rust
// Smart formatter should recognize zero-copy patterns:
fn tokenize_input(buffer: &str) -> Vec<&str> {
    buffer
        .split_whitespace()
        .filter(|&token| !token.is_empty())
        .collect()
}
```

#### Formatting Guidelines for Zero-Copy
1. Use consistent formatting for slice-returning functions
2. Clearly distinguish `&str` from `String` in type signatures
3. Maintain readability of parsing chains
4. Place comments to explain zero-copy benefits

### 4. Use Iterator Adapters: Avoid Intermediate Collect in Hot Paths

#### Performance Trick
```rust
// Bad: Unnecessary intermediate collections
fn sum_even_bad(nums: &[u64]) -> u64 {
    let evens: Vec<u64> = nums
        .iter()
        .filter(|&&x| x % 2 == 0)
        .cloned()
        .collect();  // Unnecessary allocation
    
    evens.iter().sum()
}

// Good: Direct iterator consumption
fn sum_even_good(nums: &[u64]) -> u64 {
    nums.iter()
        .filter(|&&x| x % 2 == 0)
        .cloned()
        .sum()  // No intermediate allocation
}
```

#### Smart Formatting Considerations
- **Clear visual hierarchy** for iterator chains
- **Consistent indentation** for chained operations
- **Proper spacing** around adapter methods
- **Appropriate line breaks** for complex chains

```rust
// Smart formatter should recognize lazy evaluation patterns:
fn process_data_stream(data: &[Record]) -> Vec<Processed> {
    data
        .iter()
        .filter_map(|record| {
            validate_record(record)
                .map(|validated| process_validated(validated))
        })
        .collect()
}
```

#### Formatting Guidelines for Iterator Chains
1. Maintain consistent indentation for chained operations
2. Use appropriate line breaks for readability
3. Format closure parameters clearly in filter_map
4. Preserve visual flow of data transformation

### 5. Small Collections on the Stack: Use smallvec or arrayvec

#### Performance Trick
```rust
// Bad: Always heap-allocate
use std::collections::VecDeque;
fn build_small_bad() -> Vec<u32> {
    let mut v = Vec::new();
    v.extend([1, 2, 3]);  // Heap allocation for tiny data
    v
}

// Good: Stack allocation for small data
use smallvec::SmallVec;
fn build_small_good() -> SmallVec<[u32; 4]> {
    let mut v: SmallVec<[u32; 4]> = SmallVec::new();
    v.extend([1, 2, 3].iter().cloned());  // Stack allocation
    v
}
```

#### Smart Formatting Considerations
- **Clear type annotation** for stack-based collections
- **Consistent formatting** for capacity parameters
- **Proper indentation** for generic type parameters
- **Appropriate spacing** around extend operations

```rust
// Smart formatter should recognize stack allocation patterns:
use smallvec::SmallVec;

fn process_batch(items: &[Item]) -> SmallVec<[ProcessedItem; 8]> {
    let mut results: SmallVec<[ProcessedItem; 8]> = SmallVec::new();
    
    for item in items.iter().take(8) {
        results.push(process_item(item));
    }
    
    results
}
```

#### Formatting Guidelines for Stack Collections
1. Maintain consistent formatting for capacity type parameters
2. Use clear visual separation for stack-based initialization
3. Format generic parameters with proper spacing
4. Preserve readability of size constraints

### 6. Reserve for Channels: Use Bounded Channels for Backpressure

#### Performance Trick
```rust
// Bad: Unbounded channels causing memory growth
use std::sync::mpsc;
fn run_bad() {
    let (s, r) = mpsc::channel();  // Unbounded
    // Producer can overwhelm consumer, causing memory spikes
}

// Good: Bounded channels with backpressure
use crossbeam_channel::bounded;
fn run_good() {
    let (s, r) = bounded::<u64>(100);  // Bounded with capacity
    // Producer blocks when consumer lags
}
```

#### Smart Formatting Considerations
- **Clear visual indication** of bounded vs unbounded channels
- **Consistent capacity parameter formatting**
- **Proper spacing** around type parameters
- **Appropriate comments** for backpressure explanation

```rust
// Smart formatter should recognize bounded channel patterns:
use crossbeam_channel::bounded;

fn create_processing_pipeline(batch_size: usize) -> (Sender<Task>, Receiver<Task>) {
    // Bounded channel for backpressure control
    let (sender, receiver) = bounded::<Task>(batch_size);
    (sender, receiver)
}
```

#### Formatting Guidelines for Bounded Channels
1. Clearly distinguish bounded from unbounded channels
2. Use consistent formatting for capacity parameters
3. Place comments to explain backpressure benefits
4. Maintain readability of channel type parameters

### 7. Use Rayon for Data Parallelism

#### Performance Trick
```rust
// Bad: Serial processing wasting CPU cores
fn sum_serial(v: &Vec<u64>) -> u64 {
    v.iter()
        .map(|&x| x * 2)
        .sum()  // Single-threaded
}

// Good: Parallel processing with Rayon
use rayon::prelude::*;
fn sum_parallel(v: &Vec<u64>) -> u64 {
    v.par_iter()  // Parallel iterator
        .map(|&x| x * 2)
        .sum()
}
```

#### Smart Formatting Considerations
- **Clear visual distinction** between serial and parallel iterators
- **Consistent formatting** for parallel iterator chains
- **Proper indentation** for parallel operations
- **Appropriate comments** for parallel processing explanation

```rust
// Smart formatter should recognize parallel processing patterns:
use rayon::prelude::*;

fn process_large_dataset(data: &[Record]) -> Vec<Processed> {
    // Parallel processing for CPU-bound work
    data
        .par_iter()
        .map(|record| expensive_processing(record))
        .filter(|processed| processed.is_valid())
        .collect()
}
```

#### Formatting Guidelines for Parallel Processing
1. Maintain clear visual distinction of `par_iter()` vs `iter()`
2. Use consistent formatting for parallel iterator chains
3. Place performance comments near parallel operations
4. Preserve readability of parallel data flow

### 8. Remember Debug vs Release: Always Benchmark in Release Mode

#### Performance Trick
```bash
# Bad: Testing in debug mode
cargo run  # Debug mode - slow performance

# Good: Benchmarking in release mode
cargo run --release  # Release mode - optimized performance
```

#### Smart Formatting Considerations
- **Clear visual indication** of performance-critical sections
- **Consistent formatting** for release-mode comments
- **Proper spacing** around performance annotations
- **Appropriate benchmark documentation** in comments

```rust
// Smart formatter should recognize performance-critical sections:
/// Performance-critical function - benchmark in release mode
/// 
/// # Performance Notes
/// - Run with `cargo run --release` for accurate measurements
/// - Avoid allocations in hot paths
/// - Profile with `perf` or `cargo flamegraph`
fn hot_path_processing(data: &[u64]) -> u64 {
    // Implementation optimized for release builds
    data.iter().sum()
}
```

#### Formatting Guidelines for Performance Sections
1. Use clear visual indicators for performance-critical code
2. Maintain consistent formatting for benchmark instructions
3. Place performance comments in standardized locations
4. Preserve readability of optimization annotations

### 9. Reuse Buffers: Replace Per-Iteration Allocations

#### Performance Trick
```rust
// Bad: Allocate new buffer each iteration
fn process_all_bad(inputs: &[&str]) {
    for s in inputs {
        let buf = format!("Processed: {}", s);  // New allocation each time
        // manipulate buf
    }
}

// Good: Reuse buffer across iterations
fn process_all_good(inputs: &[&str]) {
    let mut buf = String::new();  // Reusable buffer
    for s in inputs {
        buf.clear();              // Clear instead of recreate
        buf.push_str("Processed: ");
        buf.push_str(s);
        // manipulate buf
    }
}
```

#### Smart Formatting Considerations
- **Clear visual indication** of buffer reuse patterns
- **Consistent formatting** for buffer initialization
- **Proper spacing** around buffer operations
- **Appropriate comments** for reuse explanation

```rust
// Smart formatter should recognize buffer reuse patterns:
fn process_messages(messages: &[Message]) -> Vec<String> {
    // Reusable buffer to avoid per-iteration allocations
    let mut output_buffer = String::new();
    
    messages
        .iter()
        .map(|message| {
            output_buffer.clear();
            format_message(message, &mut output_buffer);
            output_buffer.clone()
        })
        .collect()
}
```

#### Formatting Guidelines for Buffer Reuse
1. Clearly distinguish buffer initialization from usage
2. Use consistent formatting for buffer clear operations
3. Place comments to explain reuse benefits
4. Maintain readability of buffer manipulation logic

### 10. Learn Where Unsafe Pays: Keep It Safe with Proper Boundaries

#### Performance Trick
```rust
// Bad: Bounds checks in hot loops
fn add_pairs_bad(a: &mut [u64]) {
    for i in 0..a.len() - 1 {
        a[i] = a[i] + a[i + 1];  // Bounds checks on each access
    }
}

// Good: Unsafe for performance with proper safety
fn add_pairs_good(a: &mut [u64]) {
    let n = a.len();
    let mut i = 0;
    unsafe {
        while i + 1 < n {
            let p = a.get_unchecked_mut(i);      // No bounds checks
            let q = a.get_unchecked_mut(i + 1);
            *p = *p + *q;
            i += 2;
        }
    }
}
```

#### Smart Formatting Considerations
- **Clear visual indication** of unsafe blocks
- **Consistent formatting** for unsafe operations
- **Proper spacing** around unsafe code sections
- **Appropriate comments** for safety explanations

```rust
// Smart formatter should recognize unsafe performance patterns:
fn fast_copy(src: &[u8], dst: &mut [u8]) {
    assert_eq!(src.len(), dst.len());
    
    // SAFETY: Bounds checked above, lengths are equal
    unsafe {
        ptr::copy_nonoverlapping(
            src.as_ptr(),
            dst.as_mut_ptr(),
            src.len()
        );
    }
}
```

#### Formatting Guidelines for Unsafe Code
1. Maintain clear visual separation of unsafe blocks
2. Use consistent formatting for safety comments
3. Place assertions before unsafe operations
4. Preserve readability of safety invariants

## Smart Formatting Guidelines for Performance Patterns

### Pattern Recognition Engine

A smart formatter should recognize these common performance optimization patterns:
1. **Pre-allocation patterns**: `Vec::with_capacity`, `String::with_capacity`
2. **Move semantics patterns**: `Option::take()`, `mem::take()`, `mem::replace()`
3. **Zero-copy patterns**: `&str` slices, `&[T]` references
4. **Lazy evaluation patterns**: Iterator chains without intermediate collects
5. **Stack allocation patterns**: `SmallVec`, `ArrayVec`, fixed-size arrays
6. **Backpressure patterns**: `bounded` channels, capacity limits
7. **Parallel processing patterns**: `par_iter()`, `rayon` usage
8. **Release-mode patterns**: Performance annotations, benchmark comments
9. **Buffer reuse patterns**: `clear()` operations, reusable allocations
10. **Unsafe performance patterns**: `unsafe` blocks with safety comments

### Consistency Rules

#### Pre-allocation Formatting
```rust
// Consistent formatting for capacity-based initialization
let mut buffer = Vec::with_capacity(expected_size);
let mut string_buffer = String::with_capacity(1024);
let mut hash_map = HashMap::with_capacity(items.len());
```

#### Move Semantics Formatting
```rust
// Consistent formatting for ownership transfer
let owned_data = cache.data.take().ok_or(Error::EmptyCache)?;
let moved_value = std::mem::take(&mut self.buffer);
```

#### Zero-Copy Formatting
```rust
// Consistent formatting for slice operations
fn parse_csv_line(line: &str) -> Vec<&str> {
    line.split(',').collect()
}
```

#### Iterator Chain Formatting
```rust
// Consistent formatting for lazy evaluation
let results: Vec<_> = data
    .iter()
    .filter_map(|item| process_item(item))
    .map(|processed| transform(processed))
    .collect();
```

#### Stack Allocation Formatting
```rust
// Consistent formatting for stack-based collections
use smallvec::SmallVec;
let mut stack_vec: SmallVec<[ItemType; 8]> = SmallVec::new();
```

#### Bounded Channel Formatting
```rust
// Consistent formatting for backpressure channels
use crossbeam_channel::bounded;
let (sender, receiver) = bounded::<MessageType>(buffer_size);
```

#### Parallel Processing Formatting
```rust
// Consistent formatting for parallel operations
use rayon::prelude::*;
let results: Vec<_> = data
    .par_iter()
    .map(|item| expensive_operation(item))
    .collect();
```

#### Buffer Reuse Formatting
```rust
// Consistent formatting for buffer reuse patterns
let mut reusable_buffer = String::new();
for item in items {
    reusable_buffer.clear();
    format_item(item, &mut reusable_buffer);
}
```

#### Unsafe Code Formatting
```rust
// Consistent formatting for unsafe performance optimizations
// SAFETY: Bounds checked above
unsafe {
    ptr::write_unaligned(output_ptr, value);
}
```

### Visual Hierarchy Guidelines

1. **Indentation Levels**: Consistent 4-space indentation for nested structures
2. **Line Length**: Appropriate line breaks for complex expressions
3. **Whitespace**: Consistent spacing around operators and punctuation
4. **Comments**: Proper placement and formatting for performance explanations

## Integration with Existing Tools

### rustfmt Integration
- Recognize patterns identified by semantic analysis
- Apply consistent formatting based on pattern semantics
- Maintain compatibility with IDE tooling expectations

### Cargo Integration
- Work seamlessly with `cargo fmt`
- Respect existing project formatting configurations
- Provide pattern-specific overrides when beneficial

### Error Recovery
- Maintain document structure when encountering malformed code
- Provide helpful error messages
- Preserve user's intent while applying corrections

## Performance Profiling and Measurement Integration

### Benchmark Comments
```rust
/// Performance-critical section
/// 
/// # Benchmarks
/// - Before: 4.2µs average latency
/// - After: 1.7µs average latency (~2.5x improvement)
/// - Memory: 0 allocations in hot path
fn optimized_hot_path() {
    // Implementation
}
```

### Flamegraph Integration
```rust
// Flamegraph annotation for profiling
#[cfg_attr(feature = "profiling", flame)]
fn cpu_intensive_function(data: &[u64]) -> u64 {
    data.iter().sum()
}
```

## Conclusion

Understanding these 10 performance optimization tricks is crucial for building intelligent formatting tools that:
1. Recognize idiomatic high-performance code patterns
2. Apply appropriate formatting based on performance semantics
3. Maintain readability of optimized code
4. Support both beginner and expert Rust developers
5. Integrate smoothly with existing tooling ecosystems

The tricks discussed (pre-allocation, avoiding clones, zero-copy parsing, iterator adapters, stack collections, bounded channels, parallel processing, release mode awareness, buffer reuse, and unsafe performance) each have specific formatting requirements that a smart formatter should understand and handle appropriately to maintain code clarity and consistency while preserving the performance benefits they provide.

By recognizing these patterns and applying appropriate formatting rules, smart formatters can help developers write code that is both performant and readable, leveraging Rust's safety and speed while maintaining professional code quality standards.