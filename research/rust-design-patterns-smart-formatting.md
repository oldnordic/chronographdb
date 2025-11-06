# Rust Design Patterns and Smart Formatting

## Overview

This document explores the key Rust design patterns identified in industry articles and official documentation, focusing on their implications for smart code formatting tools. Understanding these patterns is essential for building formatting tools that recognize idiomatic Rust code and apply appropriate formatting rules.

## Key Design Patterns from the Industry

### 1. Ownership-Based Singleton (OnceLock/Arc Pattern)

```rust
use std::sync::{OnceLock, Arc};
static CONFIG: OnceLock<Arc<AppConfig>> = OnceLock::new();
#[derive(Debug)]
struct AppConfig {
    db_url: String,
}
fn get_config() -> Arc<AppConfig> {
    CONFIG.get_or_init(|| Arc::new(AppConfig {
        db_url: "postgres://localhost".into(),
    }))
    .clone()
}
```

**Formatting Considerations:**
- Clear separation of static declaration and implementation
- Consistent indentation for closure expressions
- Proper alignment of struct field initialization
- Appropriate spacing around method chaining (`get_or_init().clone()`)

### 2. Builder Pattern for Complex Structs

```rust
struct Server {
    host: String,
    port: u16,
    ssl: bool,
}

struct ServerBuilder {
    host: String,
    port: u16,
    ssl: bool,
}
impl ServerBuilder {
    fn new() -> Self {
        Self {
            host: "127.0.0.1".into(),
            port: 8080,
            ssl: false,
        }
    }
    fn host(mut self, h: &str) -> Self {
        self.host = h.into();
        self
    }
    fn ssl(mut self, on: bool) -> Self {
        self.ssl = on;
        self
    }
    fn build(self) -> Server {
        Server {
            host: self.host,
            port: self.port,
            ssl: self.ssl,
        }
    }
}
```

**Formatting Considerations:**
- Consistent method chaining patterns
- Clear visual separation between builder methods and final build
- Proper indentation for fluent interfaces
- Alignment of similar method signatures

### 3. Command Pattern for Async Tasks

```rust
#[async_trait::async_trait]
trait Command {
    async fn execute(&self) -> Result<(), String>;
}
struct DownloadFile;
#[async_trait::async_trait]
impl Command for DownloadFile {
    async fn execute(&self) -> Result<(), String> {
        println!("Downloading...");
        Ok(())
    }
}
async fn run(commands: Vec<Box<dyn Command + Send + Sync>>) {
    for cmd in commands {
        cmd.execute().await.unwrap();
    }
}
```

**Formatting Considerations:**
- Consistent trait implementation formatting
- Proper async/await syntax alignment
- Clear visual hierarchy for async blocks
- Appropriate line breaks for complex type signatures

### 4. Strategy Pattern for Swappable Algorithms

```rust
trait SortStrategy {
    fn sort(&self, data: &mut [i32]);
}
struct QuickSort;
struct BubbleSort;
impl SortStrategy for QuickSort {
    fn sort(&self, data: &mut [i32]) {
        data.sort_unstable();
    }
}
impl SortStrategy for BubbleSort {
    fn sort(&self, data: &mut [i32]) {
        for i in 0..data.len() {
            for j in 0..data.len() - i - 1 {
                if data[j] > data[j + 1] {
                    data.swap(j, j + 1);
                }
            }
        }
    }
}
```

**Formatting Considerations:**
- Consistent trait implementation structure
- Clear separation of different strategy implementations
- Proper indentation for nested loops
- Alignment of similar method signatures across implementations

### 5. Smart Pointer Decorator (Rc/Arc/Mutex Pattern)

```rust
use std::sync::{Arc, Mutex};
struct Cache {
    count: u32,
}
fn main() {
    let cache = Arc::new(Mutex::new(Cache { count: 0 }));
    {
        let mut c = cache.lock().unwrap();
        c.count += 1;
    }
}
```

**Formatting Considerations:**
- Clear visual grouping of smart pointer nesting
- Appropriate spacing around complex type expressions
- Consistent block scoping for lock management
- Proper indentation for nested expressions

### 6. State Pattern for Finite Transitions

```rust
trait State {
    fn next(self: Box<Self>) -> Box<dyn State>;
}
struct Draft;
struct Published;
impl State for Draft {
    fn next(self: Box<Self>) -> Box<dyn State> {
        Box::new(Published)
    }
}
impl State for Published {
    fn next(self: Box<Self>) -> Box<dyn State> {
        self
    }
}
```

**Formatting Considerations:**
- Consistent trait object syntax formatting
- Clear visual representation of state transitions
- Proper indentation for boxed type expressions
- Appropriate line breaks for complex trait bounds

### 7. Observer Pattern with Channels

```rust
use tokio::sync::broadcast;
#[tokio::main]
async fn main() {
    let (tx, mut rx1) = broadcast::channel(10);
    let mut rx2 = tx.subscribe();
    tokio::spawn(async move {
        while let Ok(msg) = rx1.recv().await {
            println!("Listener 1: {msg}");
        }
    });
    tx.send("Update available!").unwrap();
    let _ = rx2.recv().await;
}
```

**Formatting Considerations:**
- Consistent async block formatting
- Clear visual separation of channel creation and usage
- Proper indentation for spawn blocks
- Appropriate line breaks for complex await expressions

### 8. Error Handling with Result and Pattern Matching

```rust
fn parse_port(s: &str) -> Result<u16, String> {
    s.parse::<u16>().map_err(|_| "Invalid port".to_string())
}
fn main() {
    match parse_port("8080") {
        Ok(port) => println!("Port: {port}"),
        Err(e) => eprintln!("{e}"),
    }
}
```

**Formatting Considerations:**
- Consistent match expression formatting
- Proper indentation for pattern arms
- Appropriate line breaks for error handling chains
- Clear visual hierarchy for Result type usage

### 9. RAII (Resource Acquisition Is Initialization)

```rust
fn main() {
    let file = std::fs::File::create("temp.txt").unwrap();
    // File closes automatically here
}
```

**Formatting Considerations:**
- Simple, clean formatting for resource management
- Appropriate comments placement
- Consistent indentation for automatic cleanup explanation

### 10. Actor Model for Safe Concurrency

```rust
use tokio::sync::mpsc;
struct Actor {
    rx: mpsc::Receiver<String>,
}
impl Actor {
    async fn run(mut self) {
        while let Some(msg) = self.rx.recv().await {
            println!("Got: {msg}");
        }
    }
}
#[tokio::main]
async fn main() {
    let (tx, rx) = mpsc::channel(32);
    tokio::spawn(Actor { rx }.run());
    tx.send("Ping".into()).await.unwrap();
}
```

**Formatting Considerations:**
- Consistent async method formatting
- Clear visual separation of actor definition and usage
- Proper indentation for async blocks
- Appropriate line breaks for message passing

## Smart Formatting Guidelines for Design Patterns

### 1. Pattern Recognition Engine

A smart formatter should recognize these common patterns:
- **Singleton patterns**: Static declarations with OnceLock/Arc
- **Builder patterns**: Fluent interfaces with method chaining
- **Strategy patterns**: Trait implementations with multiple concrete types
- **State patterns**: Boxed trait objects with transition methods
- **Observer patterns**: Broadcast/channel usage patterns
- **Command patterns**: Async trait implementations
- **Decorator patterns**: Nested smart pointer usage
- **Actor patterns**: Message-passing concurrency models

### 2. Consistency Rules

#### Method Chaining
```rust
// Consistent formatting for fluent interfaces
builder
    .method1(arg1)
    .method2(arg2)
    .method3(arg3)
    .build()
```

#### Trait Implementations
```rust
// Consistent formatting for trait impl blocks
impl TraitName for ConcreteType {
    fn method_name(&self, param: Type) -> ReturnType {
        // Implementation
    }
}
```

#### Async Patterns
```rust
// Consistent async formatting
async fn function_name() -> Result<Type, Error> {
    // Implementation with proper await formatting
    some_future().await?;
    Ok(result)
}
```

### 3. Visual Hierarchy

#### Nested Smart Pointers
```rust
// Clear visual hierarchy for complex types
let shared_resource = Arc::new(
    Mutex::new(
        RwLock::new(Resource::new())
    )
);
```

#### Complex Generic Types
```rust
// Proper formatting for complex generic bounds
fn complex_function<T>(
    param: T
) -> Result<
    impl Future<Output = ReturnType> + Send + 'static,
    ErrorType
>
where
    T: TraitBound + Send + 'static,
{
    // Implementation
}
```

### 4. Comment and Documentation Integration

```rust
/// Brief description of the pattern
/// 
/// # Example
/// ```
/// // Example usage
/// ```
/// 
/// # Trade-offs
/// - Pro: Benefit 1
/// - Con: Trade-off 1
struct PatternExample {
    field: Type,
}

impl PatternExample {
    /// Creates a new instance
    pub fn new() -> Self {
        Self { field: Type::default() }
    }
    
    /// Executes the pattern logic
    pub fn execute(&self) -> Result<Output, Error> {
        // Implementation with clear comments
        Ok(Output::default())
    }
}
```

## Integration with Existing Tools

### 1. rust-analyzer Integration

A smart formatter should:
- Recognize patterns identified by rust-analyzer
- Apply consistent formatting based on semantic analysis
- Maintain compatibility with IDE tooling expectations

### 2. Cargo Integration

The formatter should:
- Work seamlessly with `cargo fmt`
- Respect existing project formatting configurations
- Provide pattern-specific overrides when beneficial

### 3. Error Recovery

When encountering malformed code:
- Maintain document structure
- Provide helpful error messages
- Preserve user's intent while applying corrections

## Conclusion

Understanding Rust design patterns is crucial for building intelligent formatting tools that:
1. Recognize idiomatic code structures
2. Apply appropriate formatting based on pattern semantics
3. Maintain readability of complex patterns
4. Support both beginner and expert Rust developers
5. Integrate smoothly with existing tooling ecosystems

The patterns discussed (singleton, builder, command, strategy, decorator, state, observer, error handling, RAII, and actor) each have specific formatting requirements that a smart formatter should understand and handle appropriately to maintain code clarity and consistency.