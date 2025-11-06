# Linux Kernel Rust Coding Guidelines

This document contains the official Rust coding guidelines for the Linux kernel, as referenced from the recent discussion about Rust formatting in kernel code.

## Introduction

The Linux kernel has begun incorporating Rust code for new kernel modules and drivers. To ensure consistency and quality, specific guidelines have been established for Rust code in the kernel.

## Key Guidelines

From the available documentation, the Linux kernel Rust coding guidelines emphasize:

1. Safety and security as primary concerns
2. Integration with kernel APIs and idioms
3. Performance considerations
4. Compatibility with kernel build system
5. Proper error handling using kernel conventions

## Formatting Considerations

Based on Linus Torvalds' critique mentioned in the earlier article, there are specific concerns about:
- Use statement formatting (prefer explicit lists over compact forms for maintainability)
- Consistent indentation and structure
- Long-term maintainability over automated formatting rules

## Integration Requirements

Rust code in the Linux kernel must:
- Follow kernel-specific patterns and conventions
- Interface properly with C code through FFI
- Use kernel-provided data structures and APIs
- Follow kernel error handling patterns
- Comply with kernel licensing requirements

## Tooling

The kernel uses specific tooling for Rust development, including:
- Custom compilation setup integrated with kernel build system
- Kernel-specific lints and checks
- Testing infrastructure aligned with kernel testing practices

Note: The full detailed guidelines would be available in the kernel documentation at Documentation/rust/coding-guidelines.rst.