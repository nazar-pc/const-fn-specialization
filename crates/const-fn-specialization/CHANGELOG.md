# 0.1.0

Initial release.

Features:

* `#[const_fn_specialization]` attribute macro that pairs a `const fn` with a plain `fn` of the same name and signature
  and generates a `const fn` dispatching between them via `core::intrinsics::const_eval_select`
* Support for free functions, inherent `impl` blocks and trait `const impl` blocks, where only the methods that need a
  runtime-specialized alternative have to be written twice
* Support for generics bounded by const traits with `const Trait` syntax, on the `impl`'s own generics as well as on a
  method's/function's own generics (`[const]` is not supported)
* Per-arity `#[doc(hidden)]` dispatch helpers (up to 12 parameters) that keep all nightly features contained in this
  crate, so downstream crates do not need to enable any
