//! Handles `#[const_fn_specialization]` applied to a whole `impl` block.
//!
//! `const fn foo(..)` is paired up with `fn foo(..)` *within the same block*, by name, exactly like
//! free functions. Each pair is split into a hidden `const fn` implementation, a hidden plain `fn`
//! implementation and a dispatcher method with the original name; everything else in the block
//! (unpaired methods, associated types/consts) is left untouched.
//!
//! Constness of the dispatcher is spelled out by the caller rather than inferred, so where it comes
//! from depends on the kind of block:
//!
//! * an inherent impl is written as a plain `impl` and its dispatcher is a `const fn`, just like
//!   for a free function
//! * a trait impl is written as `const impl`, since a trait impl method can't be `const fn`
//!   individually, and its dispatcher is a plain `fn` that the block makes const
//!
//! A trait impl's hidden implementations aren't trait members and one of them must stay non-const,
//! so they move into a plain inherent `impl` block of their own.
//!
//! `const fn` inside a trait impl isn't valid Rust, but this macro operates on raw tokens before
//! `rustc` sees them, and `syn` parses it just fine, so it works as the pairing marker there too.

use crate::const_syntax::split_impl_tokens;
use crate::dispatch::build_dispatch_call;
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use std::collections::HashMap;
use syn::{Error, Ident, ImplItem, ImplItemFn, ItemImpl};

#[cfg(test)]
mod tests;

pub(crate) fn expand_impl(attr: TokenStream2, raw_item: TokenStream2) -> syn::Result<TokenStream2> {
    if !attr.is_empty() {
        return Err(Error::new_spanned(
            attr,
            "`#[const_fn_specialization]` does not take any arguments",
        ));
    }

    let split = split_impl_tokens(raw_item)?;
    let rest = &split.rest;
    let item_impl = syn::parse2::<ItemImpl>(quote! { impl #rest })?;

    match (item_impl.trait_.is_some(), split.is_const) {
        (true, true) => expand_trait_impl(split.is_unsafe, &item_impl),
        (true, false) => Err(Error::new_spanned(
            rest,
            "`#[const_fn_specialization]` needs a trait impl to be written as `const impl`, since \
             that is what makes the generated dispatchers const",
        )),
        (false, false) => expand_inherent_impl(split.is_unsafe, &item_impl),
        (false, true) => Err(Error::new_spanned(
            rest,
            "`#[const_fn_specialization]` does not support `const impl` for inherent impls, write \
             a plain `impl` instead and the generated dispatcher will be a `const fn`",
        )),
    }
}

/// A plain inherent `impl` block: `const fn`/`fn` pairs, and their dispatcher, all stay bundled in
/// one output block together with whatever wasn't paired.
fn expand_inherent_impl(is_unsafe: bool, item_impl: &ItemImpl) -> syn::Result<TokenStream2> {
    let unsafe_kw = is_unsafe.then(|| quote! { unsafe });
    let (impl_generics, _ty_generics, where_clause) = item_impl.generics.split_for_impl();
    let self_ty = &item_impl.self_ty;

    let mut output_items = Vec::new();
    for_each_item_named(
        item_impl,
        DispatcherKind::Inherent,
        |name| format_ident!("__const_fn_specialization_const_{name}"),
        |name| format_ident!("__const_fn_specialization_rt_{name}"),
        |outcome| match outcome {
            ItemOutcome::PassThrough(item) => output_items.push(item),
            ItemOutcome::Pair {
                hidden_const,
                hidden_rt,
                dispatcher,
            } => {
                output_items.push(hidden_const);
                output_items.push(hidden_rt);
                output_items.push(dispatcher);
            }
        },
    )?;

    Ok(quote! {
        #unsafe_kw impl #impl_generics #self_ty #where_clause {
            #(#output_items)*
        }
    })
}

/// A trait impl: hidden implementations move into their own trait-free inherent impl (they aren't
/// trait members), while the dispatcher and everything else that wasn't paired stay in the
/// `const impl` block as written.
fn expand_trait_impl(is_unsafe: bool, item_impl: &ItemImpl) -> syn::Result<TokenStream2> {
    let trait_path = &item_impl
        .trait_
        .as_ref()
        .expect("caller only calls this for trait impls; qed")
        .0;
    let trait_ident = &trait_path
        .segments
        .last()
        .ok_or_else(|| Error::new_spanned(trait_path, "expected a trait path"))?
        .ident;

    let unsafe_kw = is_unsafe.then(|| quote! { unsafe });
    let (impl_generics, _ty_generics, where_clause) = item_impl.generics.split_for_impl();
    let self_ty = &item_impl.self_ty;
    let inherent_header = quote! { #impl_generics #self_ty #where_clause };
    let trait_header = quote! { #impl_generics #trait_path for #self_ty #where_clause };

    let mut hidden_items = Vec::new();
    let mut dispatcher_items = Vec::new();

    for_each_item_named(
        item_impl,
        DispatcherKind::Trait,
        |name| format_ident!("__const_fn_specialization_const_impl_{trait_ident}_{name}"),
        |name| format_ident!("__const_fn_specialization_rt_impl_{trait_ident}_{name}"),
        |outcome| match outcome {
            ItemOutcome::PassThrough(item) => dispatcher_items.push(item),
            ItemOutcome::Pair {
                hidden_const,
                hidden_rt,
                dispatcher,
            } => {
                hidden_items.push(hidden_const);
                hidden_items.push(hidden_rt);
                dispatcher_items.push(dispatcher);
            }
        },
    )?;

    let mut output = TokenStream2::new();
    // Inherent impls can't be `unsafe`, and these methods are hidden implementation details rather
    // than trait members, so this block is a plain one regardless of the trait impl's own shape
    if !hidden_items.is_empty() {
        output.extend(quote! {
            impl #inherent_header {
                #(#hidden_items)*
            }
        });
    }
    output.extend(quote! {
        const #unsafe_kw impl #trait_header {
            #(#dispatcher_items)*
        }
    });
    Ok(output)
}

enum ItemOutcome {
    /// Not a paired method: emitted exactly as written.
    PassThrough(TokenStream2),
    /// A `const fn foo(..)`/`fn foo(..)` pair.
    Pair {
        hidden_const: TokenStream2,
        hidden_rt: TokenStream2,
        dispatcher: TokenStream2,
    },
}

/// Whether a dispatcher method is being generated for an inherent impl (spells out `const fn` and
/// its own visibility itself) or a trait impl (plain `fn` with no visibility, constness coming
/// from the enclosing `const impl` block).
#[derive(Clone, Copy)]
enum DispatcherKind {
    Inherent,
    Trait,
}

/// Walks `item_impl`'s items in order, grouping same-named methods into pairs (exactly one `const
/// fn` and one plain `fn`) and calling `on_item` with the outcome for each; everything else
/// (unpaired methods, associated types/consts) is passed through unchanged. `hidden_const_name`/
/// `hidden_rt_name` name the hidden implementations for a pair named `foo`.
fn for_each_item_named(
    item_impl: &ItemImpl,
    dispatcher_kind: DispatcherKind,
    hidden_const_name: impl Fn(&str) -> Ident,
    hidden_rt_name: impl Fn(&str) -> Ident,
    mut on_item: impl FnMut(ItemOutcome),
) -> syn::Result<()> {
    let by_name = group_fns_by_name(&item_impl.items);
    let mut handled = vec![false; item_impl.items.len()];

    for (index, item) in item_impl.items.iter().enumerate() {
        if handled[index] {
            continue;
        }
        let ImplItem::Fn(fn_item) = item else {
            on_item(ItemOutcome::PassThrough(quote! { #item }));
            continue;
        };
        let name = fn_item.sig.ident.to_string();
        let indices = &by_name[&name];
        match *indices.as_slice() {
            [only] => {
                handled[only] = true;
                on_item(ItemOutcome::PassThrough(quote! { #item }));
            }
            [a, b] => {
                handled[a] = true;
                handled[b] = true;
                let (const_fn, rt_fn) = order_const_first(
                    expect_fn(&item_impl.items[a]),
                    expect_fn(&item_impl.items[b]),
                    &name,
                )?;

                let hidden_const_name = hidden_const_name(&name);
                let hidden_rt_name = hidden_rt_name(&name);

                let hidden_const = build_hidden_method(const_fn, &hidden_const_name);
                let hidden_rt = build_hidden_method(rt_fn, &hidden_rt_name);
                let dispatcher =
                    build_dispatcher(rt_fn, dispatcher_kind, &hidden_const_name, &hidden_rt_name)?;

                on_item(ItemOutcome::Pair {
                    hidden_const,
                    hidden_rt,
                    dispatcher,
                });
            }
            _ => {
                return Err(Error::new_spanned(
                    item,
                    format!(
                        "`#[const_fn_specialization]` found {} methods named `{name}` in this \
                         impl, expected at most 2 (one `const fn` and one plain `fn`)",
                        indices.len()
                    ),
                ));
            }
        }
    }

    Ok(())
}

/// Groups the indices of same-named [`ImplItem::Fn`] items in `items`, in encounter order.
fn group_fns_by_name(items: &[ImplItem]) -> HashMap<String, Vec<usize>> {
    let mut by_name = HashMap::<String, Vec<usize>>::new();
    for (index, item) in items.iter().enumerate() {
        if let ImplItem::Fn(fn_item) = item {
            by_name
                .entry(fn_item.sig.ident.to_string())
                .or_default()
                .push(index);
        }
    }
    by_name
}

fn expect_fn(item: &ImplItem) -> &ImplItemFn {
    let ImplItem::Fn(fn_item) = item else {
        unreachable!("only indices of `ImplItem::Fn` are grouped by name; qed")
    };
    fn_item
}

/// Orders `a`/`b` as `(const, non-const)`, erroring if they're not exactly one of each.
fn order_const_first<'a>(
    a: &'a ImplItemFn,
    b: &'a ImplItemFn,
    name: &str,
) -> syn::Result<(&'a ImplItemFn, &'a ImplItemFn)> {
    match (a.sig.constness.is_some(), b.sig.constness.is_some()) {
        (true, false) => Ok((a, b)),
        (false, true) => Ok((b, a)),
        (true, true) => Err(Error::new_spanned(
            a,
            format!(
                "`#[const_fn_specialization]` found two `const fn` methods named `{name}`, \
                 expected exactly one `const fn` and one plain `fn`"
            ),
        )),
        (false, false) => Err(Error::new_spanned(
            a,
            format!(
                "`#[const_fn_specialization]` found two plain `fn` methods named `{name}`, \
                 expected exactly one `const fn` and one plain `fn`"
            ),
        )),
    }
}

/// Clones `fn_item` into a `#[doc(hidden)]` method named `hidden_name`, preserving its own
/// constness, visibility, attributes, generics and body as written.
fn build_hidden_method(fn_item: &ImplItemFn, hidden_name: &Ident) -> TokenStream2 {
    let attrs = &fn_item.attrs;
    let vis = &fn_item.vis;
    let constness = &fn_item.sig.constness;
    let sig = &fn_item.sig;
    let inputs = &sig.inputs;
    let output = &sig.output;
    let (impl_generics, _ty_generics, where_clause) = sig.generics.split_for_impl();
    let block = &fn_item.block;

    quote! {
        #(#attrs)*
        #[doc(hidden)]
        #[allow(non_snake_case, reason = "May embed a (non-snake-case) trait name")]
        #vis #constness fn #hidden_name #impl_generics ( #inputs ) #output #where_clause #block
    }
}

/// Builds the dispatcher method with `fn_item`'s original name, calling into `Self`-scoped
/// `hidden_const_name`/`hidden_rt_name`.
fn build_dispatcher(
    fn_item: &ImplItemFn,
    kind: DispatcherKind,
    hidden_const_name: &Ident,
    hidden_rt_name: &Ident,
) -> syn::Result<TokenStream2> {
    let attrs = &fn_item.attrs;
    let name = &fn_item.sig.ident;
    let sig = &fn_item.sig;
    let generics = &sig.generics;
    let (impl_generics, _ty_generics, where_clause) = generics.split_for_impl();
    let return_type = &sig.output;
    let receiver = sig.receiver().map(|receiver| quote! { #receiver, });

    let dispatch = build_dispatch_call(&sig.inputs, generics, sig)?;
    let dispatch_fn_name = &dispatch.dispatch_fn_name;
    let dispatch_params = &dispatch.dispatch_params;
    let call_args = &dispatch.call_args;
    let turbofish = &dispatch.turbofish;

    let const_path = quote! { Self::#hidden_const_name #turbofish };
    let rt_path = quote! { Self::#hidden_rt_name #turbofish };

    let (vis, const_kw) = match kind {
        DispatcherKind::Inherent => {
            let vis = &fn_item.vis;
            (quote! { #vis }, quote! { const })
        }
        DispatcherKind::Trait => (quote! {}, quote! {}),
    };

    Ok(quote! {
        #(#attrs)*
        #vis #const_kw fn #name #impl_generics ( #receiver #(#dispatch_params),* ) #return_type #where_clause {
            // SAFETY: both branches are meant to be semantically equivalent implementations of
            // the same method, one of which happens to be usable in `const` context and the other
            // one isn't; this is a documented, but unenforceable, contract of `const_eval_select`
            // itself, which `__const_fn_specialization_dispatchN` wraps.
            unsafe {
                ::const_fn_specialization::#dispatch_fn_name(
                    ( #(#call_args,)* ),
                    #const_path,
                    #rt_path,
                )
            }
        }
    })
}
