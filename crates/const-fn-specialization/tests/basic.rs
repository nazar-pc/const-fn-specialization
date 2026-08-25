//! Integration tests for `#[const_fn_specialization]`.
//!
//! Each test pair uses a `const fn` implementation and a plain `fn` implementation that are
//! deliberately *not* equivalent (unlike how they are meant to be used in practice), so that which
//! one actually ran can be told apart: the `const fn` branch returns a value the plain `fn` branch
//! never returns, and the plain `fn` branch records a call in an atomic counter that the `const fn`
//! branch can't touch (mutable statics aren't accessible from `const` evaluation). This way a wrong
//! dispatch decision, rather than just producing a plausible-looking value, is caught for certain.

#![feature(const_trait_impl)]

use const_fn_specialization::const_fn_specialization;
use std::sync::atomic::{AtomicUsize, Ordering};

#[test]
fn dispatches_to_const_impl_in_const_context_and_runtime_impl_at_runtime() {
    static RUNTIME_CALLS: AtomicUsize = AtomicUsize::new(0);

    #[const_fn_specialization]
    const fn add(a: u32, b: u32) -> u32 {
        // Offset by `1_000_000` so this is unmistakably distinct from the runtime result below.
        1_000_000 + a + b
    }

    #[const_fn_specialization]
    fn add(a: u32, b: u32) -> u32 {
        RUNTIME_CALLS.fetch_add(1, Ordering::Relaxed);
        a + b
    }

    // Computed entirely at compile time; if the runtime branch had somehow run here, this
    // wouldn't compile in the first place (it touches an atomic), or would be off by 1_000_000.
    const ADD_CONST: u32 = add(1, 2);
    assert_eq!(ADD_CONST, 1_000_003);

    assert_eq!(RUNTIME_CALLS.load(Ordering::Relaxed), 0);
    assert_eq!(add(3, 4), 7);
    assert_eq!(RUNTIME_CALLS.load(Ordering::Relaxed), 1);
    assert_eq!(add(10, 20), 30);
    assert_eq!(RUNTIME_CALLS.load(Ordering::Relaxed), 2);
}

#[test]
fn supports_zero_parameters() {
    static RUNTIME_CALLS: AtomicUsize = AtomicUsize::new(0);

    #[const_fn_specialization]
    const fn marker() -> u32 {
        1
    }

    #[const_fn_specialization]
    fn marker() -> u32 {
        RUNTIME_CALLS.fetch_add(1, Ordering::Relaxed);
        2
    }

    const MARKER_CONST: u32 = marker();
    assert_eq!(MARKER_CONST, 1);

    assert_eq!(marker(), 2);
    assert_eq!(RUNTIME_CALLS.load(Ordering::Relaxed), 1);
}

#[test]
fn supports_many_parameters() {
    #[const_fn_specialization]
    const fn sum6(a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32) -> u32 {
        a0 + a1 + a2 + a3 + a4 + a5
    }

    #[const_fn_specialization]
    fn sum6(a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32) -> u32 {
        a0 + a1 + a2 + a3 + a4 + a5
    }

    const SUM6_CONST: u32 = sum6(1, 2, 3, 4, 5, 6);
    assert_eq!(SUM6_CONST, 21);
    assert_eq!(sum6(1, 1, 1, 1, 1, 1), 6);
}

#[test]
fn supports_generic_functions() {
    static RUNTIME_CALLS: AtomicUsize = AtomicUsize::new(0);

    #[const_fn_specialization]
    const fn identity<T>(value: T) -> T {
        value
    }

    #[const_fn_specialization]
    fn identity<T>(value: T) -> T {
        RUNTIME_CALLS.fetch_add(1, Ordering::Relaxed);
        value
    }

    const IDENTITY_CONST: u32 = identity(7);
    assert_eq!(IDENTITY_CONST, 7);
    assert_eq!(RUNTIME_CALLS.load(Ordering::Relaxed), 0);

    assert_eq!(identity(9_u32), 9);
    assert_eq!(identity("hello"), "hello");
    assert_eq!(RUNTIME_CALLS.load(Ordering::Relaxed), 2);
}

#[test]
#[expect(
    clippy::needless_lifetimes,
    reason = "Named lifetime is the point of this test, see E0794 in the git history"
)]
fn supports_references_lifetimes_and_where_clauses() {
    #[const_fn_specialization]
    const fn first<'a, T>(items: &'a [T]) -> &'a T
    where
        T: Copy,
    {
        &items[0]
    }

    #[const_fn_specialization]
    fn first<'a, T>(items: &'a [T]) -> &'a T
    where
        T: Copy,
    {
        &items[0]
    }

    const FIRST_CONST: u32 = *first(&[10, 20, 30]);
    assert_eq!(FIRST_CONST, 10);
    assert_eq!(*first(&["a", "b", "c"]), "a");
}

#[test]
fn preserves_visibility_across_module_boundaries() {
    #[expect(
        clippy::inline_modules,
        reason = "A nested module is what `pub(super)` is being tested against here"
    )]
    mod inner {
        use const_fn_specialization::const_fn_specialization;

        #[const_fn_specialization]
        pub(super) const fn double(x: u32) -> u32 {
            x * 2
        }

        #[const_fn_specialization]
        pub(super) fn double(x: u32) -> u32 {
            x * 2
        }
    }

    const DOUBLE_CONST: u32 = inner::double(21);
    assert_eq!(DOUBLE_CONST, 42);
    assert_eq!(inner::double(2), 4);
}

#[test]
fn preserves_doc_comments_and_other_attributes() {
    /// Adds one to the given number.
    #[const_fn_specialization]
    #[must_use]
    const fn increment(x: u32) -> u32 {
        x + 1
    }

    /// Adds one to the given number.
    #[const_fn_specialization]
    #[must_use]
    fn increment(x: u32) -> u32 {
        x + 1
    }

    const INCREMENT_CONST: u32 = increment(41);
    assert_eq!(INCREMENT_CONST, 42);
    assert_eq!(increment(1), 2);
}

/// A bare `const Trait` bound on a generic free function's own generics dispatches correctly,
/// same as it does for `impl` blocks (see `tests/impl_block.rs`).
#[test]
fn supports_const_trait_bound_on_own_generics() {
    static RUNTIME_CALLS: AtomicUsize = AtomicUsize::new(0);

    const trait Register {
        fn get(&self) -> u32;
    }

    struct Reg(u32);

    const impl Register for Reg {
        fn get(&self) -> u32 {
            self.0
        }
    }

    #[const_fn_specialization]
    const fn get<T>(reg: &T) -> u32
    where
        T: const Register,
    {
        1_000_000 + reg.get()
    }

    #[const_fn_specialization]
    fn get<T>(reg: &T) -> u32
    where
        T: const Register,
    {
        RUNTIME_CALLS.fetch_add(1, Ordering::Relaxed);
        reg.get()
    }

    const GET_CONST: u32 = get(&Reg(42));
    assert_eq!(GET_CONST, 1_000_042);

    assert_eq!(get(&Reg(7)), 7);
    assert_eq!(RUNTIME_CALLS.load(Ordering::Relaxed), 1);
}
