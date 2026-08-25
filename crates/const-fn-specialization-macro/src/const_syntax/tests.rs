use super::*;

fn split(source: &str) -> syn::Result<SplitImplTokens> {
    let tokens = syn::parse_str::<TokenStream2>(source).expect("test input must parse as tokens");
    split_impl_tokens(tokens)
}

#[test]
fn detects_const_and_unsafe() {
    let result = split("impl Foo {}").unwrap();
    assert!(!result.is_const);
    assert!(!result.is_unsafe);

    let result = split("const impl Foo {}").unwrap();
    assert!(result.is_const);
    assert!(!result.is_unsafe);

    let result = split("unsafe impl Foo {}").unwrap();
    assert!(!result.is_const);
    assert!(result.is_unsafe);

    let result = split("const unsafe impl Foo {}").unwrap();
    assert!(result.is_const);
    assert!(result.is_unsafe);
}

#[test]
fn rejects_non_impl_input() {
    let tokens = syn::parse_str::<TokenStream2>("fn foo() {}").unwrap();
    let error = split_impl_tokens(tokens).unwrap_err();
    assert!(error.to_string().contains("expected `impl`"));
}

#[test]
fn accepts_bare_const_bound_unchanged() {
    let result = split("impl<Reg: const Register> Foo<Reg> where Reg: const Other {}").unwrap();
    // Bare `const Trait` needs no special handling: it's just preserved, untouched, as part of
    // `rest`.
    let rest = result.rest.to_string();
    assert!(rest.contains("const Register"));
    assert!(rest.contains("const Other"));
}

#[test]
fn rejects_inline_bracket_const_bound() {
    let error = split("impl<Reg: [const] Register> Foo<Reg> {}").unwrap_err();
    assert!(
        error
            .to_string()
            .contains("`[const]` trait bounds are not supported")
    );
}

#[test]
fn rejects_where_clause_bracket_const_bound() {
    let error = split("impl<Reg> Foo<Reg> where Reg: [const] Register {}").unwrap_err();
    assert!(
        error
            .to_string()
            .contains("`[const]` trait bounds are not supported")
    );
}

#[test]
fn rejects_bracket_const_bound_on_a_method() {
    let error = split("impl Foo { fn a<T: [const] Trait>(x: &T) {} }").unwrap_err();
    assert!(
        error
            .to_string()
            .contains("`[const]` trait bounds are not supported")
    );
}

#[test]
fn rejects_bracket_const_bound_in_trait_impl() {
    let error = split("impl<Reg: [const] Register> Trait for Foo<Reg> {}").unwrap_err();
    assert!(
        error
            .to_string()
            .contains("`[const]` trait bounds are not supported")
    );
}
