# const-fn-specialization

[![Crates.io](https://img.shields.io/crates/v/const-fn-specialization.svg)](https://crates.io/crates/const-fn-specialization)
[![Docs](https://docs.rs/const-fn-specialization/badge.svg)](https://docs.rs/const-fn-specialization)

Attribute macro for writing a `const fn` together with a faster non-const specialization, as described in
[this internals thread](https://internals.rust-lang.org/t/const-fn-specialization/24488/11).

Write a `const fn` and a plain `fn` with the same name and signature, annotate both with `#[const_fn_specialization]`,
and the macro generates a `const fn` with the original name that dispatches to the `const fn` implementation when
evaluated at compile time and to the plain `fn` implementation when called at runtime. This is useful when a
`const`-compatible implementation is meaningfully slower than what is possible with runtime-only features (SIMD,
intrinsics not available in `const` contexts, etc.).

```rust
use const_fn_specialization::const_fn_specialization;

#[const_fn_specialization]
const fn add(a: u32, b: u32) -> u32 {
    // Implementation usable in `const` context
    a + b
}

#[const_fn_specialization]
fn add(a: u32, b: u32) -> u32 {
    // Implementation that may use anything not available in `const` context, such as SIMD
    a + b
}

// Evaluated at compile time using the `const fn` implementation above
const SUM: u32 = add(1, 2);
assert_eq!(SUM, 3);
// Called at runtime using the plain `fn` implementation above
assert_eq!(add(3, 4), 7);
```

The same works for whole `impl` blocks, both inherent and trait impls (with minor restrictions like not supporting
`[const]`), where only the methods that actually benefit from a runtime-specialized alternative need to be written
twice. See the documentation for details.

This is a nightly-only crate, but the use of nightly features is self-contained, which means crates using
`#[const_fn_specialization]` do not need to enable any nightly features themselves.
