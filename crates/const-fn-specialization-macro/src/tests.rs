use super::*;

fn expand_str(source: &str) -> syn::Result<String> {
    expand_with_attr_str("", source)
}

fn expand_with_attr_str(attr: &str, source: &str) -> syn::Result<String> {
    let attr = syn::parse_str::<TokenStream2>(attr).expect("test attr must parse as tokens");
    let item_fn = syn::parse_str::<ItemFn>(source).expect("test input must parse as a `fn`");
    expand_fn(attr, item_fn).map(|tokens| tokens.to_string())
}

#[test]
fn rejects_non_empty_attribute_arguments() {
    let error = expand_with_attr_str("foo", "fn add(a: u32, b: u32) -> u32 { a + b }").unwrap_err();
    assert!(error.to_string().contains("does not take any arguments"));
}

#[test]
fn const_only_is_just_renamed_and_hidden() {
    let output = expand_str("const fn add(a: u32, b: u32) -> u32 { a + b }").unwrap();
    assert!(output.contains("__const_fn_specialization_const_add"));
    assert!(output.contains("doc (hidden)"));
    // A lone `const fn` doesn't need a dispatcher, since there's nothing to dispatch between.
    assert!(!output.contains("dispatch"));
}

#[test]
fn runtime_generates_hidden_impl_and_dispatcher() {
    let output = expand_str("fn add(a: u32, b: u32) -> u32 { a + b }").unwrap();
    assert!(output.contains("__const_fn_specialization_rt_add"));
    assert!(output.contains("__const_fn_specialization_const_add"));
    // Two parameters route to the arity-2 dispatch helper.
    assert!(output.contains("__const_fn_specialization_dispatch2"));
    assert!(output.contains("const fn add"));
    assert!(output.contains("doc (hidden)"));
}

#[test]
fn zero_parameters_use_dispatch0() {
    let output = expand_str("fn marker() -> u32 { 0 }").unwrap();
    assert!(output.contains("__const_fn_specialization_dispatch0"));
}

#[test]
fn preserves_visibility() {
    let output = expand_str("pub(crate) fn add(a: u32, b: u32) -> u32 { a + b }").unwrap();
    assert!(output.contains("pub (crate) const fn add"));
}

#[test]
fn rejects_receiver() {
    let error = expand_str("fn method(&self) -> u32 { 0 }").unwrap_err();
    assert!(error.to_string().contains("free functions"));
}

#[test]
fn rejects_too_many_parameters() {
    let params = (0..=dispatch::MAX_ARITY)
        .map(|i| format!("a{i}: u8"))
        .collect::<Vec<_>>()
        .join(", ");
    let source = format!("fn many({params}) -> u8 {{ 0 }}");
    let error = expand_str(&source).unwrap_err();
    assert!(error.to_string().contains("at most 12 parameters"));
}

#[test]
fn rejects_bracket_const_bound() {
    let attr = TokenStream2::new();
    let item =
        syn::parse_str::<TokenStream2>("fn get<T: [const] Register>(reg: &T) -> u32 { reg.get() }")
            .expect("test input must parse as tokens");
    let error = expand(attr, item).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("`[const]` trait bounds are not supported")
    );
}

#[test]
fn accepts_max_arity() {
    let params = (0..dispatch::MAX_ARITY)
        .map(|i| format!("a{i}: u8"))
        .collect::<Vec<_>>()
        .join(", ");
    let source = format!("fn many({params}) -> u8 {{ 0 }}");
    let output = expand_str(&source).unwrap();
    assert!(output.contains("__const_fn_specialization_dispatch12"));
}
