//! Shared logic for building a call into a `__const_fn_specialization_dispatchN` helper (see
//! `const-fn-specialization`), reused by both free functions and `impl` methods.

use proc_macro2::TokenStream as TokenStream2;
use quote::{ToTokens, format_ident, quote};
use syn::punctuated::Punctuated;
use syn::token::Comma;
use syn::{Error, FnArg, GenericParam, Generics, Ident};

/// Matches the number of `__const_fn_specialization_dispatchN` helpers defined in
/// `const-fn-specialization`.
pub(crate) const MAX_ARITY: usize = 12;

/// The pieces needed to call a `__const_fn_specialization_dispatchN` helper for a function or
/// method with the given (`self` included, if any) `inputs` and (`fn`-local, not the enclosing
/// `impl` block's) `generics`.
pub(crate) struct DispatchCall {
    /// `__const_fn_specialization_dispatchN`, `N` being the total parameter count including
    /// `self`, if any.
    pub dispatch_fn_name: Ident,
    /// Parameter declarations for the dispatcher's own signature, one per non-receiver input,
    /// using synthetic names (a receiver, if present, is passed through as-is by the caller
    /// instead, since it can't be a plain `name: Type` parameter).
    pub dispatch_params: Vec<TokenStream2>,
    /// Values forwarded positionally to the dispatch helper: `self` for a receiver, the matching
    /// synthetic name from `dispatch_params` for everything else.
    pub call_args: Vec<TokenStream2>,
    /// `::<..>` turbofish for the function/method's own generic type/const parameters (lifetimes
    /// are excluded, since they're late-bound and can't be specified via turbofish - `E0794`).
    pub turbofish: TokenStream2,
}

/// Build a [`DispatchCall`] for a function/method with the given `inputs` and own `generics`.
///
/// `error_span` is used to point at the parameter list if there are too many parameters.
pub(crate) fn build_dispatch_call(
    inputs: &Punctuated<FnArg, Comma>,
    generics: &Generics,
    error_span: &impl ToTokens,
) -> syn::Result<DispatchCall> {
    if inputs.len() > MAX_ARITY {
        return Err(Error::new_spanned(
            error_span,
            format!(
                "`#[const_fn_specialization]` supports at most {MAX_ARITY} parameters \
                 (including `self`, if any)"
            ),
        ));
    }

    let mut dispatch_params = Vec::new();
    let mut call_args = Vec::new();
    for (index, input) in inputs.iter().enumerate() {
        match input {
            FnArg::Receiver(_) => {
                call_args.push(quote! { self });
            }
            FnArg::Typed(pat_type) => {
                let arg_name = format_ident!("__const_fn_specialization_arg{index}");
                let ty = &pat_type.ty;
                dispatch_params.push(quote! { #arg_name: #ty });
                call_args.push(quote! { #arg_name });
            }
        }
    }
    let dispatch_fn_name = format_ident!("__const_fn_specialization_dispatch{}", inputs.len());

    let turbofish_generics = Generics {
        params: generics
            .params
            .iter()
            .filter(|param| !matches!(param, GenericParam::Lifetime(_)))
            .cloned()
            .collect(),
        ..Generics::default()
    };
    let turbofish = turbofish_generics.split_for_impl().1.as_turbofish();

    Ok(DispatchCall {
        dispatch_fn_name,
        dispatch_params,
        call_args,
        turbofish: quote! { #turbofish },
    })
}
