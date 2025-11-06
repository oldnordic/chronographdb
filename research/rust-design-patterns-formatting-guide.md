# 10 Rust Design Patterns Every Developer Should Master and Their Formatting Implications

## Overview

This document explores the 10 essential Rust design patterns identified in industry articles, focusing on their implications for smart code formatting tools. Understanding these patterns is critical for building formatting tools that recognize idiomatic Rust code and apply appropriate formatting rules.

## Pattern 1: Newtype Pattern

### Code Example
```rust
struct UserId(i32);
struct ProductId(i32);

fn get_user(id: UserId) -> User {
    // Implementation
}

let user_id = UserId(42);
let product_id = ProductId(42);
```

### Formatting Considerations
- **Simple tuple structs**: Keep on single line when possible
- **Type safety emphasis**: Clear visual separation between similar types
- **Constructor formatting**: Consistent parameter handling
- **Usage patterns**: Clear distinction in variable naming

## Pattern 2: Builder Pattern

### Code Example
```rust
struct Server {
    host: String,
    port: u16,
    timeout: u64,
    max_connections: usize,
}

impl Server {
    fn builder() -> ServerBuilder {
        ServerBuilder::default()
    }
}

struct ServerBuilder {
    host: String,
    port: u16,
    timeout: u64,
    max_connections: usize,
}

impl ServerBuilder {
    fn host(mut self, host: String) -> Self {
        self.host = host;
        self
    }
    
    fn port(mut self, port: u16) -> Self {
        self.port = port;
        self
    }
    
    fn build(self) -> Server {
        Server {
            host: self.host,
            port: self.port,
            timeout: self.timeout,
            max_connections: self.max_connections,
        }
    }
}

impl Default for ServerBuilder {
    fn default() -> Self {
        ServerBuilder {
            host: String::from("localhost"),
            port: 8080,
            timeout: 30,
            max_connections: 100,
        }
    }
}

let server = Server::builder()
    .host(String::from("0.0.0.0"))
    .port(3000)
    .build();
```

### Formatting Considerations
- **Fluent interface**: Consistent method chaining indentation
- **Builder struct separation**: Clear visual distinction between main struct and builder
- **Default implementation**: Consistent field initialization formatting
- **Method signatures**: Uniform parameter handling across builder methods
- **Usage patterns**: Proper indentation for chained calls

## Pattern 3: Option and Result Pattern

### Code Example
```rust
fn find_user(id: i32) -> Option<User> {
    if id > 0 {
        Some(User { id, name: String::from("Alice") })
    } else {
        None
    }
}

match find_user(5) {
    Some(user) => println!("Found: {}", user.name),
    None => println!("User not found"),
}

fn parse_age(input: &str) -> Result<u32, String> {
    input.parse::<u32>()
        .map_err(|_| String::from("Invalid age"))
}

match parse_age("25") {
    Ok(age) => println!("Age: {}", age),
    Err(e) => println!("Error: {}", e),
}
```

### Formatting Considerations
- **Match expressions**: Consistent arm formatting
- **Pattern matching**: Clear visual hierarchy for Some/None and Ok/Err
- **Error handling chains**: Proper indentation for method chaining
- **Result combinators**: Consistent formatting for map_err, and_then, etc.

## Pattern 4: Strategy Pattern with Traits

### Code Example
```rust
trait PaymentProcessor {
    fn process(&self, amount: f64) -> Result<String, String>;
}

struct CreditCard;
struct PayPal;

impl PaymentProcessor for CreditCard {
    fn process(&self, amount: f64) -> Result<String, String> {
        Ok(format!("Charged ${} to card", amount))
    }
}

impl PaymentProcessor for PayPal {
    fn process(&self, amount: f64) -> Result<String, String> {
        Ok(format!("Paid ${} via PayPal", amount))
    }
}

fn checkout(processor: &dyn PaymentProcessor, amount: f64) {
    match processor.process(amount) {
        Ok(msg) => println!("{}", msg),
        Err(e) => println!("Payment failed: {}", e),
    }
}

checkout(&CreditCard, 99.99);
checkout(&PayPal, 49.99);
```

### Formatting Considerations
- **Trait definitions**: Consistent method signature formatting
- **Trait implementations**: Uniform structure across different types
- **Dynamic dispatch**: Clear formatting for `&dyn Trait` parameters
- **Polymorphic usage**: Consistent method call formatting

## Pattern 5: RAII Pattern

### Code Example
```rust
use std::fs::File;
use std::io::Write;

fn write_log(message: &str) {
    let mut file = File::create("log.txt").unwrap();
    file.write_all(message.as_bytes()).unwrap();
}
// When file goes out of scope, it closes automatically
```

### Formatting Considerations
- **Resource acquisition**: Clear visual indication of resource creation
- **Scope management**: Proper indentation for resource usage blocks
- **Automatic cleanup**: Comments placement for RAII behavior explanation

## Pattern 6: State Pattern with Enums

### Code Example
```rust
enum ConnectionState {
    Disconnected,
    Connecting,
    Connected { session_id: String },
    Failed { error: String },
}

struct Connection {
    state: ConnectionState,
}

impl Connection {
    fn new() -> Self {
        Connection {
            state: ConnectionState::Disconnected,
        }
    }
    
    fn connect(&mut self, session: String) {
        self.state = ConnectionState::Connected { session_id: session };
    }
    
    fn status(&self) -> &str {
        match &self.state {
            ConnectionState::Disconnected => "Not connected",
            ConnectionState::Connecting => "Connecting...",
            ConnectionState::Connected { session_id } => "Connected",
            ConnectionState::Failed { error } => "Failed",
        }
    }
}
```

### Formatting Considerations
- **Enum variants**: Consistent formatting for unit and tuple variants
- **Pattern matching**: Clear visual hierarchy for match arms
- **State transitions**: Proper indentation for state mutation methods
- **Field access**: Consistent formatting for destructuring pattern matches

## Pattern 7: Iterator Pattern

### Code Example
```rust
struct Counter {
    count: u32,
    max: u32,
}

impl Counter {
    fn new(max: u32) -> Self {
        Counter { count: 0, max }
    }
}

impl Iterator for Counter {
    type Item = u32;
    
    fn next(&mut self) -> Option<Self::Item> {
        if self.count < self.max {
            self.count += 1;
            Some(self.count)
        } else {
            None
        }
    }
}

let counter = Counter::new(3);
for num in counter {
    println!("{}", num);
}
```

### Formatting Considerations
- **Iterator trait implementation**: Consistent associated type formatting
- **Next method**: Clear visual indication of termination condition
- **Usage patterns**: Proper formatting for for loops and iterator consumption
- **Associated types**: Consistent type definition formatting

## Pattern 8: Extension Traits

### Code Example
```rust
trait StringHelpers {
    fn truncate(&self, len: usize) -> String;
}

impl StringHelpers for String {
    fn truncate(&self, len: usize) -> String {
        if self.len() > len {
            format!("{}...", &self[..len])
        } else {
            self.clone()
        }
    }
}

let long_text = String::from("This is a very long string");
println!("{}", long_text.truncate(10));
```

### Formatting Considerations
- **Trait definitions**: Consistent method signature formatting
- **Blanket implementations**: Clear visual indication of trait implementation blocks
- **Method naming**: Consistent extension method naming conventions
- **Usage patterns**: Proper method call formatting

## Pattern 9: Visitor Pattern with Trait Objects

### Code Example
```rust
trait Visitor {
    fn visit_number(&self, n: i32);
    fn visit_text(&self, s: &str);
}

struct PrintVisitor;

impl Visitor for PrintVisitor {
    fn visit_number(&self, n: i32) {
        println!("Number: {}", n);
    }
    
    fn visit_text(&self, s: &str) {
        println!("Text: {}", s);
    }
}

trait Visitable {
    fn accept(&self, visitor: &dyn Visitor);
}

enum Data {
    Number(i32),
    Text(String),
}

impl Visitable for Data {
    fn accept(&self, visitor: &dyn Visitor) {
        match self {
            Data::Number(n) => visitor.visit_number(*n),
            Data::Text(s) => visitor.visit_text(s),
        }
    }
}
```

### Formatting Considerations
- **Visitor traits**: Consistent method signature formatting for visit methods
- **Accept methods**: Clear visual indication of double dispatch pattern
- **Trait objects**: Proper formatting for `&dyn Trait` parameters
- **Match expressions**: Consistent arm formatting for variant dispatch

## Pattern 10: Smart Pointer Patterns

### Code Example
```rust
use std::rc::Rc;

struct Node {
    value: i32,
    next: Option<Box<Node>>,
}

fn create_list() -> Node {
    Node {
        value: 1,
        next: Some(Box::new(Node {
            value: 2,
            next: None,
        })),
    }
}

// For shared ownership:
use std::rc::Rc;

struct SharedData {
    value: String,
}

let data = Rc::new(SharedData {
    value: String::from("shared"),
});

let reference1 = Rc::clone(&data);
let reference2 = Rc::clone(&data);
```

### Formatting Considerations
- **Nested smart pointers**: Clear visual hierarchy for complex type expressions
- **Box construction**: Proper indentation for nested Box constructions
- **Reference counting**: Consistent formatting for Rc::clone calls
- **Memory management**: Clear visual indication of ownership semantics

## Smart Formatting Guidelines for Design Patterns

### Pattern Recognition Engine

A smart formatter should recognize these common patterns:
1. **Newtype patterns**: Tuple structs with single fields
2. **Builder patterns**: Fluent interfaces with method chaining
3. **Option/Result patterns**: Match expressions with Some/None and Ok/Err
4. **Strategy patterns**: Trait implementations with dynamic dispatch
5. **RAII patterns**: Resource acquisition with automatic cleanup
6. **State patterns**: Enum-based state machines with pattern matching
7. **Iterator patterns**: Iterator trait implementations
8. **Extension traits**: Traits implemented for foreign types
9. **Visitor patterns**: Double dispatch with trait objects
10. **Smart pointer patterns**: Box, Rc, Arc usage patterns

### Consistency Rules

#### Method Chaining (Builder Pattern)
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
// Consistent trait implementation formatting
impl TraitName for ConcreteType {
    fn method_name(&self, param: Type) -> ReturnType {
        // Implementation
    }
}
```

#### Match Expressions
```rust
// Consistent match expression formatting
match value {
    Some(pattern) => {
        // Handling
    }
    None => {
        // Handling
    }
}
```

#### Nested Smart Pointers
```rust
// Clear visual hierarchy for complex types
let shared_resource = Arc::new(
    Mutex::new(
        RwLock::new(Resource::new())
    )
);
```

### Visual Hierarchy Guidelines

1. **Indentation Levels**: Consistent 4-space indentation for nested structures
2. **Line Length**: Appropriate line breaks for complex expressions
3. **Whitespace**: Consistent spacing around operators and punctuation
4. **Comments**: Proper placement and formatting for explanatory comments

## Integration with Existing Tools

### rust-analyzer Integration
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

## Conclusion

Mastering these 10 Rust design patterns is essential for professional Rust development. A smart formatter that understands these patterns can:

1. Recognize idiomatic code structures
2. Apply appropriate formatting based on pattern semantics
3. Maintain readability of complex patterns
4. Support both beginner and expert Rust developers
5. Integrate smoothly with existing tooling ecosystems

The patterns discussed (Newtype, Builder, Option/Result, Strategy, RAII, State, Iterator, Extension Traits, Visitor, and Smart Pointers) each have specific formatting requirements that a smart formatter should understand and handle appropriately to maintain code clarity and consistency.