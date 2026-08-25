//! Implements the `#[const_fn_specialization]` attribute macro, see `const-fn-specialization`
//! crate for public documentation and usage.

mod const_syntax;
mod dispatch;
mod impl_item;
#[cfg(test)]
mod tests;

use crate::dispatch::build_dispatch_call;
use proc_macro::TokenStream;
use proc_macro2::{TokenStream as TokenStream2, TokenTree};
use quote::{format_ident, quote};
use syn::{Error, ItemFn};

/// See `const-fn-specialization` crate for documentation.
#[proc_macro_attribute]
pub fn const_fn_specialization(attr: TokenStream, item: TokenStream) -> TokenStream {
    expand(TokenStream2::from(attr), TokenStream2::from(item))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

fn expand(attr: TokenStream2, item: TokenStream2) -> syn::Result<TokenStream2> {
    if starts_with_impl(item.clone()) {
        impl_item::expand_impl(attr, item)
    } else {
        const_syntax::reject_bracket_const_syntax(&item)?;
        let item_fn = syn::parse2::<ItemFn>(item)?;
        expand_fn(attr, item_fn)
    }
}

/// Whether `item`'s tokens start with `impl`, optionally preceded by `const`/`unsafe`.
fn starts_with_impl(item: TokenStream2) -> bool {
    let mut tokens = item.into_iter();
    for _ in 0..2 {
        match tokens.next() {
            Some(TokenTree::Ident(ident)) if ident == "impl" => return true,
            Some(TokenTree::Ident(ident)) if ident == "const" || ident == "unsafe" => {}
            _ => return false,
        }
    }
    matches!(tokens.next(), Some(TokenTree::Ident(ident)) if ident == "impl")
}

fn expand_fn(attr: TokenStream2, mut item_fn: ItemFn) -> syn::Result<TokenStream2> {
    if !attr.is_empty() {
        return Err(Error::new_spanned(
            attr,
            "`#[const_fn_specialization]` does not take any arguments",
        ));
    }

    if item_fn.sig.receiver().is_some() {
        return Err(Error::new_spanned(
            &item_fn.sig,
            "`#[const_fn_specialization]` only supports free functions, not methods; apply it to \
             the whole `impl` block for methods instead",
        ));
    }

    let name = item_fn.sig.ident.clone();
    let is_const = item_fn.sig.constness.is_some();

    if is_const {
        item_fn.sig.ident = format_ident!("__const_fn_specialization_const_{name}");
        item_fn.attrs.push(syn::parse_quote!(#[doc(hidden)]));
        return Ok(quote! { #item_fn });
    }

    let original_attrs = item_fn.attrs.clone();
    let vis = item_fn.vis.clone();
    let generics = item_fn.sig.generics.clone();
    let (impl_generics, _ty_generics, where_clause) = generics.split_for_impl();
    let return_type = item_fn.sig.output.clone();

    let dispatch = build_dispatch_call(&item_fn.sig.inputs, &generics, &item_fn.sig.inputs)?;
    let dispatch_fn_name = &dispatch.dispatch_fn_name;
    let dispatch_params = &dispatch.dispatch_params;
    let call_args = &dispatch.call_args;
    let turbofish = &dispatch.turbofish;

    let const_impl_name = format_ident!("__const_fn_specialization_const_{name}");
    let rt_impl_name = format_ident!("__const_fn_specialization_rt_{name}");
    let const_impl_path = quote! { #const_impl_name #turbofish };
    let rt_impl_path = quote! { #rt_impl_name #turbofish };

    item_fn.sig.ident = rt_impl_name;
    item_fn.attrs.push(syn::parse_quote!(#[doc(hidden)]));

    Ok(quote! {
        #item_fn

        #(#original_attrs)*
        #vis const fn #name #impl_generics ( #(#dispatch_params),* ) #return_type #where_clause {
            // SAFETY: both branches are meant to be semantically equivalent implementations of
            // the same function, one of which happens to be usable in `const` context and the
            // other one isn't; this is a documented, but unenforceable, contract of
            // `const_eval_select` itself, which `__const_fn_specialization_dispatchN` wraps.
            unsafe {
                ::const_fn_specialization::#dispatch_fn_name(
                    ( #(#call_args,)* ),
                    #const_impl_path,
                    #rt_impl_path,
                )
            }
        }
    })
}
