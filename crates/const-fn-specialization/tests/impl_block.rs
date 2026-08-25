//! Integration tests for `#[const_fn_specialization]` applied to `impl` blocks.
//!
//! Same discriminator technique as `tests/basic.rs`: the `const fn` branch returns a value the
//! plain `fn` branch never returns, and the plain `fn` branch records a call in an atomic counter
//! the `const fn` branch can't touch, so a wrong dispatch decision is caught for certain rather
//! than just producing a plausible-looking value.

#![feature(const_trait_impl)]

use const_fn_specialization::const_fn_specialization;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A single, plain inherent `impl` block with `const fn`/`fn` pairs.
#[test]
fn inherent_impl_dispatches_correctly() {
    static RUNTIME_CALLS: AtomicUsize = AtomicUsize::new(0);

    struct Point {
        x: u32,
        y: u32,
    }

    #[const_fn_specialization]
    impl Point {
        const fn sum(&self) -> u32 {
            1_000_000 + self.x + self.y
        }

        fn sum(&self) -> u32 {
            RUNTIME_CALLS.fetch_add(1, Ordering::Relaxed);
            self.x + self.y
        }

        // No `const fn` counterpart: passes through unchanged.
        fn label(&self) -> &'static str {
            "point"
        }
    }

    const P: Point = Point { x: 1, y: 2 };
    const SUM_CONST: u32 = P.sum();
    assert_eq!(SUM_CONST, 1_000_003);

    let p = Point { x: 3, y: 4 };
    assert_eq!(p.sum(), 7);
    assert_eq!(RUNTIME_CALLS.load(Ordering::Relaxed), 1);
    assert_eq!(p.label(), "point");
}

/// Inherent impls also support an owned `self` receiver and method-local generics.
#[test]
fn inherent_impl_supports_owned_self_and_method_generics() {
    static RUNTIME_CALLS: AtomicUsize = AtomicUsize::new(0);

    struct Meters(u32);

    #[const_fn_specialization]
    impl Meters {
        const fn into_cm(self) -> u32 {
            1_000_000 + self.0 * 100
        }

        fn into_cm(self) -> u32 {
            RUNTIME_CALLS.fetch_add(1, Ordering::Relaxed);
            self.0 * 100
        }

        const fn first<T>(items: &[T]) -> T
        where
            T: Copy,
        {
            items[0]
        }

        fn first<T>(items: &[T]) -> T
        where
            T: Copy,
        {
            items[0]
        }
    }

    const CM_CONST: u32 = Meters(3).into_cm();
    const FIRST_CONST: u32 = Meters::first(&[9, 8, 7]);

    assert_eq!(CM_CONST, 1_000_300);
    assert_eq!(Meters(5).into_cm(), 500);
    assert_eq!(RUNTIME_CALLS.load(Ordering::Relaxed), 1);

    assert_eq!(FIRST_CONST, 9);
    assert_eq!(Meters::first(&["a", "b"]), "a");
}

/// A trait impl: `&mut self`, multiple methods, and - crucially - only the method that actually
/// needs specialization (`sum`) is duplicated; `label` and `double_x` are written once each, in
/// the same block, and are left untouched.
#[test]
fn trait_impl_dispatches_correctly_without_duplicating_unspecialized_methods() {
    static RT_SUM: AtomicUsize = AtomicUsize::new(0);

    struct Point {
        x: u32,
        y: u32,
    }

    const trait Summable {
        fn sum(&self) -> u32;
        fn double_x(&mut self);
        fn label(&self) -> &'static str;
    }

    #[const_fn_specialization]
    const impl Summable for Point {
        const fn sum(&self) -> u32 {
            1_000_000 + self.x + self.y
        }

        fn sum(&self) -> u32 {
            RT_SUM.fetch_add(1, Ordering::Relaxed);
            self.x + self.y
        }

        // Written once, not paired with a `const fn`: still becomes usable from `const`
        // context (the whole dispatcher block is forced `const` because `sum` was paired),
        // but isn't renamed, hidden, or duplicated.
        fn double_x(&mut self) {
            self.x *= 2;
        }

        fn label(&self) -> &'static str {
            "point"
        }
    }

    const fn make_const_point() -> Point {
        let mut p = Point { x: 1, y: 2 };
        p.double_x();
        p
    }

    const P: Point = make_const_point();
    const SUM_CONST: u32 = P.sum();
    // x doubled from 1 to 2 in const context, then summed: 1_000_000 + 2 + 2.
    assert_eq!(SUM_CONST, 1_000_004);

    let mut p = Point { x: 3, y: 4 };
    p.double_x();
    assert_eq!(p.x, 6);
    assert_eq!(p.sum(), 10);
    assert_eq!(RT_SUM.load(Ordering::Relaxed), 1);
    assert_eq!(p.label(), "point");
}

/// A trait impl with no `const fn`/`fn` pair at all is emitted exactly as written.
#[test]
fn trait_impl_without_any_pair_is_unaffected() {
    struct Point(u32);

    const trait Greeter {
        fn greet(&self) -> u32;
    }

    #[const_fn_specialization]
    const impl Greeter for Point {
        fn greet(&self) -> u32 {
            self.0
        }
    }

    const GREET: u32 = Point(7).greet();
    assert_eq!(GREET, 7);
    assert_eq!(Point(7).greet(), 7);
}

/// Associated types and constants in a trait impl pass through unchanged.
#[test]
fn trait_impl_preserves_associated_items() {
    struct Meters(u32);

    const trait Converter {
        type Output;
        const SCALE: u32;

        fn convert(&self) -> Self::Output;
    }

    #[const_fn_specialization]
    const impl Converter for Meters {
        type Output = u32;
        const SCALE: u32 = 100;

        const fn convert(&self) -> u32 {
            self.0 * Self::SCALE
        }

        fn convert(&self) -> u32 {
            self.0 * Self::SCALE
        }
    }

    const CM: u32 = Meters(3).convert();
    assert_eq!(CM, 300);
    assert_eq!(Meters(5).convert(), 500);
    assert_eq!(<Meters as Converter>::SCALE, 100);
}

/// A bare `const Trait` bound on the impl's own generics dispatches correctly, for both the
/// inherent impl's hidden implementations and the forced `const impl` dispatcher.
#[test]
fn inherent_impl_with_const_bound_on_impl_generics_dispatches_correctly() {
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

    struct Wrapper<T>(T);

    #[const_fn_specialization]
    impl<T: const Register> Wrapper<T> {
        const fn get(&self) -> u32 {
            1_000_000 + self.0.get()
        }

        fn get(&self) -> u32 {
            RUNTIME_CALLS.fetch_add(1, Ordering::Relaxed);
            self.0.get()
        }
    }

    const W: Wrapper<Reg> = Wrapper(Reg(42));
    const GET_CONST: u32 = W.get();
    assert_eq!(GET_CONST, 1_000_042);

    assert_eq!(Wrapper(Reg(7)).get(), 7);
    assert_eq!(RUNTIME_CALLS.load(Ordering::Relaxed), 1);
}

/// Same, but the `const Trait` bound is on a method's own generics rather than the impl's.
#[test]
fn inherent_impl_with_const_bound_on_method_generics_dispatches_correctly() {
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

    struct Getter;

    #[const_fn_specialization]
    impl Getter {
        const fn get<T>(reg: &T) -> u32
        where
            T: const Register,
        {
            1_000_000 + reg.get()
        }

        fn get<T>(reg: &T) -> u32
        where
            T: const Register,
        {
            RUNTIME_CALLS.fetch_add(1, Ordering::Relaxed);
            reg.get()
        }
    }

    const GET_CONST: u32 = Getter::get(&Reg(42));
    assert_eq!(GET_CONST, 1_000_042);

    assert_eq!(Getter::get(&Reg(7)), 7);
    assert_eq!(RUNTIME_CALLS.load(Ordering::Relaxed), 1);
}

/// A bare `const Trait` bound on a trait impl's own generics also dispatches correctly.
#[test]
fn trait_impl_with_const_bound_on_impl_generics_dispatches_correctly() {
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

    const trait Summable {
        fn sum(&self) -> u32;
    }

    struct Wrapper<T>(T);

    #[const_fn_specialization]
    const impl<T: const Register> Summable for Wrapper<T> {
        const fn sum(&self) -> u32 {
            1_000_000 + self.0.get()
        }

        fn sum(&self) -> u32 {
            RUNTIME_CALLS.fetch_add(1, Ordering::Relaxed);
            self.0.get()
        }
    }

    const W: Wrapper<Reg> = Wrapper(Reg(42));
    const SUM_CONST: u32 = W.sum();
    assert_eq!(SUM_CONST, 1_000_042);

    assert_eq!(Wrapper(Reg(7)).sum(), 7);
    assert_eq!(RUNTIME_CALLS.load(Ordering::Relaxed), 1);
}

// `[const]` is rejected outright by the macro rather than being passed through to `rustc`, with a
// clear pointer to the `const Trait` alternative that works. This is covered by unit tests in the
// macro crate (`const_syntax::tests::rejects_*`, `impl_item::tests::rejects_bracket_const_bound`)
// that check the rejection directly, rather than as a compile-fail test here: the macro crate's
// `TokenStream`-in-`TokenStream`-out signature isn't callable outside of an actual proc-macro
// invocation.
