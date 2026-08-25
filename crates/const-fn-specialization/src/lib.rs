#![no_std]
#![feature(const_eval_select, core_intrinsics, const_trait_impl)]
#![expect(
    internal_features,
    reason = "`core_intrinsics` is needed for `const_eval_select`"
)]

//! Attribute macro implementing "const fn specialization" as described in
//! <https://internals.rust-lang.org/t/const-fn-specialization/24488/11>.
//!
//! The idea: write a `const fn` and a plain `fn` with the same name, signature and visibility,
//! and annotate both with `#[const_fn_specialization]`. The macro renames each of them to a
//! `#[doc(hidden)]` implementation function and generates a `const fn` with the original name
//! that dispatches to the `const fn` implementation when evaluated at compile time and to the
//! plain `fn` implementation when called at runtime, using
//! [`core::intrinsics::const_eval_select`] under the hood. This is useful when a
//! `const`-compatible implementation is meaningfully slower than what is possible with
//! runtime-only features (SIMD, intrinsics not available in `const` contexts, etc.).
//!
//! This is a nightly-only crate, but the use of nightly features is self-contained, which means
//! crates using `#[const_fn_specialization]` do not need to enable any nightly features themselves.
//!
//! # Example
//!
//! ```
//! use const_fn_specialization::const_fn_specialization;
//!
//! #[const_fn_specialization]
//! const fn add(a: u32, b: u32) -> u32 {
//!     // Implementation usable in `const` context.
//!     a + b
//! }
//!
//! #[const_fn_specialization]
//! fn add(a: u32, b: u32) -> u32 {
//!     // Implementation that may use anything not available in `const` context, such as SIMD.
//!     a + b
//! }
//!
//! // Evaluated at compile time using the `const fn` implementation above.
//! const SUM: u32 = add(1, 2);
//! assert_eq!(SUM, 3);
//! // Called at runtime using the plain `fn` implementation above.
//! assert_eq!(add(3, 4), 7);
//! ```
//!
//! Generic functions, lifetimes, references, `where` clauses and arbitrary parameter patterns are
//! all supported:
//!
//! ```
//! use const_fn_specialization::const_fn_specialization;
//!
//! #[const_fn_specialization]
//! const fn first<T: Copy>(items: &[T]) -> T {
//!     items[0]
//! }
//!
//! #[const_fn_specialization]
//! fn first<T: Copy>(items: &[T]) -> T {
//!     items[0]
//! }
//!
//! const FIRST: u32 = first(&[1, 2, 3]);
//! assert_eq!(FIRST, 1);
//! assert_eq!(first(&["a", "b"]), "a");
//! ```
//!
//! # `impl` blocks
//!
//! `#[const_fn_specialization]` can also be applied to a whole `impl` block. Pair up `const fn
//! foo(..)` with `fn foo(..)` *within the same block*, exactly like free functions; any other
//! method (or associated type/const) with no `const fn` counterpart is left untouched, so a block
//! can freely mix specialized and ordinary members and only the method(s) that actually benefit
//! from a runtime-specialized alternative need to be written twice:
//!
//! ```
//! use const_fn_specialization::const_fn_specialization;
//!
//! struct Point {
//!     x: u32,
//!     y: u32,
//! }
//!
//! #[const_fn_specialization]
//! impl Point {
//!     const fn sum(&self) -> u32 {
//!         self.x + self.y
//!     }
//!
//!     fn sum(&self) -> u32 {
//!         self.x + self.y
//!     }
//!
//!     // Not paired with a `const fn`, so left as an ordinary method.
//!     fn label(&self) -> &'static str {
//!         "point"
//!     }
//! }
//!
//! const SUM: u32 = Point { x: 1, y: 2 }.sum();
//! assert_eq!(SUM, 3);
//! assert_eq!(Point { x: 3, y: 4 }.sum(), 7);
//! assert_eq!(Point { x: 1, y: 1 }.label(), "point");
//! ```
//!
//! Trait impls work too, but have to be written as `const impl Trait for Type { .. }`: a trait impl
//! method can't be `const fn` individually, so the block is what makes the generated dispatcher
//! const. `const fn foo(..)` is still the pairing marker inside it - not valid Rust on its own, but
//! this macro sees the tokens before `rustc` does:
//!
//! ```
//! #![feature(const_trait_impl)]
//! use const_fn_specialization::const_fn_specialization;
//!
//! struct Point {
//!     x: u32,
//!     y: u32,
//! }
//!
//! const trait Summable {
//!     fn sum(&self) -> u32;
//!     fn label(&self) -> &'static str;
//! }
//!
//! #[const_fn_specialization]
//! const impl Summable for Point {
//!     const fn sum(&self) -> u32 {
//!         self.x + self.y
//!     }
//!
//!     fn sum(&self) -> u32 {
//!         self.x + self.y
//!     }
//!
//!     // Not paired, so left untouched - not renamed, hidden, or duplicated.
//!     fn label(&self) -> &'static str {
//!         "point"
//!     }
//! }
//!
//! const SUM: u32 = Point { x: 1, y: 2 }.sum();
//! assert_eq!(SUM, 3);
//! assert_eq!(Point { x: 3, y: 4 }.sum(), 7);
//! assert_eq!(Point { x: 1, y: 1 }.label(), "point");
//! ```
//!
//! Everything in a `const impl` block is const, so the unpaired methods there need to be
//! const-compatible on their own, as `label` is above. Associated types and constants pass through
//! unchanged. The hidden implementations are moved into a plain inherent `impl` block, since one of
//! them is deliberately not const and neither is a trait member.
//!
//! Inherent impls are the other way around: they stay plain `impl` blocks and the generated
//! dispatcher is a `const fn`, exactly like for a free function. `const impl` is not accepted
//! there.
//!
//! # Generic const-trait bounds
//!
//! A generic function, method, or `impl` block can be bounded by a const trait using the
//! `const Trait` syntax - inline (`impl<Reg: const Register> ..`, `fn foo<T: const Trait>(..)`) or
//! in a `where` clause (`impl<Reg> .. where Reg: const Register`) - on the impl's own generics, on
//! a method's/function's own generics, or both:
//!
//! ```
//! #![feature(const_trait_impl)]
//! use const_fn_specialization::const_fn_specialization;
//!
//! const trait Register {
//!     fn get(&self) -> u32;
//! }
//!
//! struct Reg(u32);
//!
//! const impl Register for Reg {
//!     fn get(&self) -> u32 {
//!         self.0
//!     }
//! }
//!
//! #[const_fn_specialization]
//! const fn get<T: const Register>(reg: &T) -> u32 {
//!     reg.get()
//! }
//!
//! #[const_fn_specialization]
//! fn get<T: const Register>(reg: &T) -> u32 {
//!     reg.get()
//! }
//!
//! const GET: u32 = get(&Reg(42));
//! assert_eq!(GET, 42);
//! assert_eq!(get(&Reg(7)), 7);
//! ```
//!
//! `[const] Trait` bounds are not supported and are rejected with a compile error wherever they
//! appear: [`core::intrinsics::const_eval_select`] needs the `const` branch to type-check as a
//! value on its own, which a bound that stays unresolved until the call site can't provide.
//!
//! # Limitations
//!
//! * Both annotated items must appear in the same module and share the same name, visibility,
//!   generics, parameter list and return type; the macro has no way to check this beyond what the
//!   compiler itself enforces once both expansions are in scope.
//! * Functions/methods with more than 12 parameters (`self` included, for methods) are not
//!   supported (matches the arity commonly supported by the standard library for tuples, e.g.
//!   [`Debug`](core::fmt::Debug)).
//! * `[const] Trait` bounds are not supported, use `const Trait` instead.

pub use const_fn_specialization_macro::const_fn_specialization;

/// Generates one `__const_fn_specialization_dispatchN` helper for a given arity.
///
/// Arguments are taken as a single tuple, exactly like [`core::intrinsics::const_eval_select`]
/// takes them, so every helper has the same three parameters regardless of arity. One helper per
/// arity is still needed because the `FnOnce(..)` bound on `f` has to spell the argument types out
/// individually and can't be written generically over a tuple.
///
/// Each helper picks `f` at compile time and `g` at runtime. `f` is constrained with `impl const
/// FnOnce(..) -> RET` (rather than a named, bounded generic type parameter) and `g` is a concrete
/// `fn(..) -> RET` pointer (rather than a named generic type parameter) deliberately: at the time
/// of writing, going through a *named* generic type parameter for either of them as the callee of
/// `const_eval_select` triggers an internal compiler error (two different ones, depending on the
/// exact shape), while this shape does not.
macro_rules! impl_dispatch {
    ($name:ident($($ty:ident),* $(,)?)) => {
        /// # Safety
        /// `f` and `g` must be semantically equivalent implementations of the same function, one
        /// of which happens to be usable in `const` context and the other one isn't. This isn't
        /// enforced by the compiler, only documented (same as for `const_eval_select` itself,
        /// which this function wraps and which is otherwise safe to call).
        #[doc(hidden)]
        #[expect(
            clippy::impl_trait_in_params,
            reason = "Named generic type parameter would trigger the compiler ICE described above"
        )]
        pub const unsafe fn $name<$($ty,)* RET>(
            args: ($($ty,)*),
            f: impl const FnOnce($($ty),*) -> RET,
            g: fn($($ty),*) -> RET,
        ) -> RET {
            core::intrinsics::const_eval_select(args, f, g)
        }
    };
}

impl_dispatch!(__const_fn_specialization_dispatch0());
impl_dispatch!(__const_fn_specialization_dispatch1(A0));
impl_dispatch!(__const_fn_specialization_dispatch2(A0, A1));
impl_dispatch!(__const_fn_specialization_dispatch3(A0, A1, A2));
impl_dispatch!(__const_fn_specialization_dispatch4(A0, A1, A2, A3));
impl_dispatch!(__const_fn_specialization_dispatch5(A0, A1, A2, A3, A4));
impl_dispatch!(__const_fn_specialization_dispatch6(A0, A1, A2, A3, A4, A5));
impl_dispatch!(__const_fn_specialization_dispatch7(
    A0, A1, A2, A3, A4, A5, A6
));
impl_dispatch!(__const_fn_specialization_dispatch8(
    A0, A1, A2, A3, A4, A5, A6, A7
));
impl_dispatch!(__const_fn_specialization_dispatch9(
    A0, A1, A2, A3, A4, A5, A6, A7, A8
));
impl_dispatch!(__const_fn_specialization_dispatch10(
    A0, A1, A2, A3, A4, A5, A6, A7, A8, A9
));
impl_dispatch!(__const_fn_specialization_dispatch11(
    A0, A1, A2, A3, A4, A5, A6, A7, A8, A9, A10
));
impl_dispatch!(__const_fn_specialization_dispatch12(
    A0, A1, A2, A3, A4, A5, A6, A7, A8, A9, A10, A11
));
