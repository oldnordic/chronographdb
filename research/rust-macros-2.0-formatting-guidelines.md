# Rust Macros 2.0 and Smart Formatting

## Overview

Rust Macros 2.0 (also known as Declarative Macros 2.0) represents a significant advancement in Rust's meta-programming capabilities. This document explores how Macros 2.0 differs from the original macro system and the implications for smart formatting tools.

## Key Changes in Macros 2.0

### 1. Syntax Change

**Macros 1.0:**
```rust
macro_rules! make_pair {
    ($x:expr, $y:expr) => {
        ($x, $y)
    };
}
```

**Macros 2.0:**
```rust
pub macro make_pair($x:expr, $y:expr) {
    ($x, $y)
}
```

### 2. Module System Integration

- Macros 2.0 are first-class items in the module system
- They can be imported like regular functions: `use crate::make_pair;`
- They respect visibility rules (pub, private)
- No more weird scoping behavior

### 3. Improved Hygiene

- Better handling of identifier capture
- More predictable scoping of variables
- Consistent hygiene model across declarative and procedural macros

### 4. Unified Token Model

- Both declarative and procedural macros now use the same underlying token system
- Better integration between different macro types
- Consistent behavior for tools

## Formatting Considerations for Macros 2.0

### 1. Syntax Recognition

A smart formatter needs to recognize the new macro syntax:
- `pub macro name(...)` pattern
- The function-like syntax without `!`
- The different parameter syntax compared to `macro_rules!`

### 2. Indentation and Structure

Macros 2.0 have function-like structure which affects formatting:

```rust
// Properly formatted macro 2.0
pub macro complex_macro(
    $arg1:expr,
    $arg2:ident,
    $arg3:block
) {
    {
        let temp = $arg1;
        $arg2::method(temp);
        $arg3
    }
}
```

### 3. Visibility and Scoping

Since Macros 2.0 respect module visibility:

```rust
// Public macro
pub macro public_helper($x:expr) {
    $x
}

// Private macro
macro private_helper($x:expr) {
    $x + 1
}
```

### 4. Import Handling

Macros 2.0 can be imported like regular items:

```rust
use my_crate::some_macro;
use my_crate::{macro1, macro2};
```

## Integration with Existing Tooling

### 1. rust-analyzer Support

Macros 2.0 provide much better IDE support:
- Proper syntax highlighting
- Better autocompletion
- Accurate navigation
- Improved error reporting

### 2. Formatting Tools

A smart formatter should:
- Recognize Macros 2.0 syntax
- Apply consistent formatting rules
- Handle import statements properly
- Maintain readability of complex macros

## Comparison: Before and After Formatting

### Macros 1.0 Formatting:
```rust
macro_rules! complex_macro {
    ($x:expr, $y:expr) => {{
        println!("Processing args");
        ($x, $y)
    }};
    ($x:expr) => {{
        println!("Single arg: {}", $x);
        $x
    }};
}
```

### Macros 2.0 Formatting:
```rust
pub macro complex_macro($x:expr, $y:expr) {
    {
        println!("Processing args");
        ($x, $y)
    }
}

pub macro complex_macro_single($x:expr) {
    {
        println!("Single arg: {}", $x);
        $x
    }
}
// Note: Macros 2.0 don't support pattern matching like macro_rules!,
// so multiple patterns must be separate macros
```

## Advanced Formatting Patterns

### 1. Multi-line Macro Definitions

```rust
pub macro complex_builder(
    $name:ident,
    $type:ty,
    $default:expr
) {
    pub struct $name {
        value: $type,
    }
    
    impl $name {
        pub fn new() -> Self {
            Self { value: $default }
        }
        
        pub fn get(&self) -> &$type {
            &self.value
        }
    }
}
```

### 2. Conditional Compilation in Macros

```rust
pub macro conditional_impl(
    $name:ident,
    $feature:literal
) {
    #[cfg(feature = $feature)]
    impl $name {
        pub fn conditional_method(&self) {
            println!("Available with feature: {}", $feature);
        }
    }
    
    #[cfg(not(feature = $feature))]
    impl $name {
        pub fn conditional_method(&self) {
            compile_error!("Feature {} is required", $feature);
        }
    }
}
```

## Best Practices for Macro 2.0 Formatting

### 1. Consistent Parameter Naming
- Use consistent parameter naming conventions
- Follow Rust naming conventions for macro parameters
- Group related parameters

### 2. Readable Body Structure
- Proper indentation within macro body
- Clear separation of logical components
- Appropriate spacing between elements

### 3. Documentation Integration
```rust
/// Creates a pair from two expressions
pub macro make_pair($x:expr, $y:expr) {
    ($x, $y)
}
```

## Performance and Safety Considerations

### 1. Compile-time Performance
- Macros 2.0 are compiled and cached more efficiently
- Better integration with incremental compilation
- Faster expansion in large codebases

### 2. Safety Improvements
- Better hygiene prevents variable capture issues
- More predictable expansion behavior
- Improved error reporting

## Impact on Ecosystem

### 1. Framework Development
- Better integration in frameworks like Serde, Bevy, etc.
- More predictable macro behavior
- Improved tooling support

### 2. DSL Creation
- Cleaner embedded domain-specific languages
- Better error reporting for DSL users
- More maintainable macro-based libraries

## Smart Formatter Implementation Guidelines

### 1. Recognition Patterns
- Pattern: `pub macro name(...) { ... }`
- Pattern: `macro name(...) { ... }` (private macros)
- Differentiate from function definitions

### 2. Formatting Rules
- Apply function formatting principles to macro bodies
- Preserve macro-specific syntax elements
- Maintain readability of token tree patterns

### 3. Import Handling
- Format macro imports like regular imports
- Handle macro-specific import patterns
- Maintain consistency with item imports

### 4. Error Recovery
- Better error recovery for malformed macro definitions
- Provide helpful formatting suggestions
- Maintain document structure even with macro errors

## Migration Considerations

For legacy `macro_rules!` macros, a smart formatter might provide:
- Guidance for migration to Macros 2.0
- Consistent formatting for both systems
- Clear identification of macro system used

## Conclusion

Rust Macros 2.0 represents a significant advancement in meta-programming with important implications for code formatting tools. A smart formatter should:

1. Recognize and properly format the new macro syntax
2. Apply consistent formatting rules that integrate with the module system
3. Maintain readability of complex macro definitions
4. Support the improved IDE tooling aspects
5. Handle both legacy and new macro systems appropriately
6. Provide guidance for macro best practices

The improved integration with Rust's module system, better hygiene, and unified token model make Macros 2.0 an important evolution that smart formatting tools must properly support to provide the best experience for Rust developers.