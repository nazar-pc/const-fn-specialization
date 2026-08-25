use super::*;

fn expand_str(source: &str) -> syn::Result<String> {
    let tokens = syn::parse_str::<TokenStream2>(source).expect("test input must parse as tokens");
    expand_impl(TokenStream2::new(), tokens).map(|tokens| tokens.to_string())
}

#[test]
fn rejects_const_impl_for_inherent_impls() {
    let error = expand_str("const impl Foo { fn a() -> u32 { 0 } }").unwrap_err();
    assert!(
        error
            .to_string()
            .contains("does not support `const impl` for inherent impls")
    );
}

#[test]
fn rejects_plain_impl_for_trait_impls() {
    let error = expand_str("impl Trait for Foo { fn a(&self) -> u32 { 0 } }").unwrap_err();
    assert!(
        error
            .to_string()
            .contains("needs a trait impl to be written as `const impl`")
    );
}

#[test]
fn rejects_bracket_const_bound() {
    let error =
        expand_str("impl<Reg: [const] Register> Foo<Reg> { fn a() -> u32 { 0 } }").unwrap_err();
    assert!(
        error
            .to_string()
            .contains("`[const]` trait bounds are not supported")
    );
}

#[test]
fn inherent_pairs_locally_by_name() {
    let output = expand_str("impl Foo { const fn a() -> u32 { 0 } fn a() -> u32 { 1 } }").unwrap();
    assert!(output.contains("__const_fn_specialization_const_a"));
    assert!(output.contains("__const_fn_specialization_rt_a"));
    assert!(output.contains("__const_fn_specialization_dispatch0"));
    assert!(output.contains("const fn a"));
}

#[test]
fn inherent_passes_through_unpaired_methods() {
    let output = expand_str("impl Foo { fn only() -> u32 { 0 } }").unwrap();
    assert!(output.contains("fn only () -> u32"));
    assert!(!output.contains("dispatch"));
    assert!(!output.contains("doc (hidden)"));
}

#[test]
fn inherent_rejects_two_const_fns_with_same_name() {
    let error =
        expand_str("impl Foo { const fn a() -> u32 { 0 } const fn a() -> u32 { 1 } }").unwrap_err();
    assert!(error.to_string().contains("two `const fn` methods"));
}

#[test]
fn inherent_rejects_two_plain_fns_with_same_name() {
    let error = expand_str("impl Foo { fn a() -> u32 { 0 } fn a() -> u32 { 1 } }").unwrap_err();
    assert!(error.to_string().contains("two plain `fn` methods"));
}

#[test]
fn inherent_rejects_three_methods_with_same_name() {
    let error = expand_str(
        "impl Foo { const fn a() -> u32 { 0 } fn a() -> u32 { 1 } fn a() -> u32 { 2 } }",
    )
    .unwrap_err();
    assert!(error.to_string().contains("found 3 methods named `a`"));
}

#[test]
fn inherent_pairs_use_receiver_correctly() {
    let output =
        expand_str("impl Foo { const fn a(&self) -> u32 { 0 } fn a(&self) -> u32 { 1 } }").unwrap();
    // A single `&self` receiver routes to the arity-1 dispatch helper.
    assert!(output.contains("__const_fn_specialization_dispatch1"));
    assert!(output.contains("& self"));
}

#[test]
fn trait_impl_splits_hidden_implementations_into_their_own_block() {
    let output = expand_str(
        "const impl Trait for Foo { const fn a(&self) -> u32 { 0 } fn a(&self) -> u32 { 1 } }",
    )
    .unwrap();
    assert!(output.contains("__const_fn_specialization_const_impl_Trait_a"));
    assert!(output.contains("__const_fn_specialization_rt_impl_Trait_a"));
    assert!(output.contains("const impl Trait for Foo"));
    // The hidden implementations live in their own trait-free inherent impl.
    assert!(output.contains("impl Foo"));
}

#[test]
fn trait_impl_dispatcher_is_not_individually_const() {
    let output = expand_str(
        "const impl Trait for Foo { const fn a(&self) -> u32 { 0 } fn a(&self) -> u32 { 1 } }",
    )
    .unwrap();
    // Constness comes from the `const impl` block, the method itself must stay a plain `fn`.
    assert!(output.contains("fn a (& self ,)"));
    assert!(!output.contains("const fn a ("));
}

#[test]
fn trait_impl_without_any_pair_is_emitted_as_written() {
    let output = expand_str("const impl Trait for Foo { fn a(&self) -> u32 { 0 } }").unwrap();
    assert!(!output.contains("dispatch"));
    assert!(output.contains("const impl Trait for Foo"));
}

#[test]
fn trait_impl_only_specializes_the_paired_method() {
    let output = expand_str(
        "const impl Trait for Foo { \
             const fn a(&self) -> u32 { 0 } \
             fn a(&self) -> u32 { 1 } \
             fn b(&self) -> u32 { 2 } \
         }",
    )
    .unwrap();
    // `b` is untouched: not renamed, no hidden counterpart, stays a normal trait method.
    assert!(output.contains("fn b (& self) -> u32"));
    assert!(!output.contains("__const_fn_specialization_const_impl_Trait_b"));
    assert!(!output.contains("__const_fn_specialization_rt_impl_Trait_b"));
    assert!(output.contains("const impl Trait for Foo"));
}

#[test]
fn trait_impl_passes_through_associated_items() {
    let output = expand_str(
        "const impl Trait for Foo { \
             type Output = u32; \
             const N: u32 = 1; \
             const fn a(&self) -> u32 { 0 } \
             fn a(&self) -> u32 { 1 } \
         }",
    )
    .unwrap();
    assert!(output.contains("type Output = u32"));
    assert!(output.contains("const N : u32 = 1"));
}

#[test]
fn unsafe_trait_impl_keeps_hidden_block_plain() {
    let output = expand_str(
        "const unsafe impl Trait for Foo { const fn a(&self) -> u32 { 0 } fn a(&self) -> u32 { 1 } }",
    )
    .unwrap();
    // Inherent impls can't be `unsafe`, only the trait impl carries the keyword.
    assert!(output.contains("const unsafe impl Trait for Foo"));
    assert!(!output.contains("unsafe impl Foo"));
}

#[test]
fn inline_const_bound_on_impl_is_preserved_unchanged() {
    let output = expand_str(
        "impl<Reg: const Register> Foo<Reg> { \
             const fn a(reg: &Reg) -> u32 { reg.get() } \
             fn a(reg: &Reg) -> u32 { reg.get() } \
         }",
    )
    .unwrap();
    // Reproduced as-is on both the hidden implementations and the dispatcher, no relocation.
    assert!(output.contains("const Register"));
    assert!(output.contains("__const_fn_specialization_const_a"));
}

#[test]
fn where_clause_const_bound_on_impl_is_preserved_unchanged() {
    let output = expand_str(
        "impl<Reg> Foo<Reg> where Reg: const Register { \
             const fn a(reg: &Reg) -> u32 { reg.get() } \
             fn a(reg: &Reg) -> u32 { reg.get() } \
         }",
    )
    .unwrap();
    assert!(output.contains("const Register"));
}

#[test]
fn const_bound_on_a_method_own_generics_is_preserved_unchanged() {
    let output = expand_str(
        "impl Foo { \
             const fn a<T: const Register>(x: &T) -> u32 { x.get() } \
             fn a<T: const Register>(x: &T) -> u32 { x.get() } \
         }",
    )
    .unwrap();
    assert!(output.contains("const Register"));
    // All three (hidden const, hidden rt, and the dispatcher, built from the plain `fn`'s own
    // generics) carry the bound here, since the test input wrote it on both `a` overloads; only
    // the const-side one is strictly required for `const_eval_select` dispatch to type-check.
    assert_eq!(output.matches("const Register").count(), 3);
}

#[test]
fn trait_impl_const_bound_on_impl_is_preserved_on_both_blocks() {
    let output = expand_str(
        "const impl<Reg: const Register> Trait for Foo<Reg> { \
             const fn a(&self) -> u32 { 0 } \
             fn a(&self) -> u32 { 1 } \
         }",
    )
    .unwrap();
    // Both the hidden inherent impl and the dispatcher's trait impl need the bound.
    assert_eq!(output.matches("const Register").count(), 2);
    assert!(output.contains("__const_fn_specialization_const_impl_Trait_a"));
}
