//! Token-level handling of the `const impl ...` marker `syn` can't parse, plus an explicit
//! rejection of `[const] Trait` bounds, which aren't supported.
//!
//! `syn` parses neither `const Trait` nor `[const] Trait` structurally, falling back to
//! [`TypeParamBound::Verbatim`] for both. `const Trait` therefore needs no handling here at all,
//! since it round-trips through an ordinary parse-then-`quote!` unchanged, while `[const]` has to
//! be looked for in the raw tokens.

use proc_macro2::{Delimiter, Group, Span, TokenStream as TokenStream2, TokenTree};
use syn::Error;

#[cfg(test)]
mod tests;

/// The `const`/`unsafe` keyword(s) an `impl` item started with, plus the rest of it (generics,
/// optional `Trait for`, self type, `where` clause, body), ready to parse with `syn`.
#[derive(Debug)]
pub(crate) struct SplitImplTokens {
    /// Whether the item started with a `const` keyword (`const impl ...`).
    pub is_const: bool,
    /// Whether the item is an `unsafe impl`.
    pub is_unsafe: bool,
    /// Everything after the `const`/`unsafe`/`impl` keyword(s).
    pub rest: TokenStream2,
}

/// Splits an `impl` item's tokens into its `const`/`unsafe` marker and the rest, and rejects any
/// `[const] Trait` bound found anywhere in it (see module docs).
///
/// This assumes `input` is the token stream of an `impl` item (optionally preceded by `const`
/// and/or `unsafe`); anything else is rejected with a parse error.
pub(crate) fn split_impl_tokens(input: TokenStream2) -> syn::Result<SplitImplTokens> {
    let mut tokens = input.into_iter().peekable();

    let is_const = matches!(tokens.peek(), Some(TokenTree::Ident(ident)) if ident == "const");
    if is_const {
        tokens.next();
    }
    let is_unsafe = matches!(tokens.peek(), Some(TokenTree::Ident(ident)) if ident == "unsafe");
    if is_unsafe {
        tokens.next();
    }
    match tokens.peek() {
        Some(TokenTree::Ident(ident)) if ident == "impl" => {
            tokens.next();
        }
        Some(other) => {
            return Err(Error::new_spanned(other, "expected `impl`"));
        }
        None => {
            return Err(Error::new(
                Span::call_site(),
                "expected `impl`, found nothing",
            ));
        }
    }

    let rest = tokens.collect();
    reject_bracket_const_syntax(&rest)?;

    Ok(SplitImplTokens {
        is_const,
        is_unsafe,
        rest,
    })
}

/// Errors out on the first `[const] Trait` bound found anywhere in `tokens`, recursing into
/// groups; does nothing if there isn't one.
///
/// Exposed beyond `split_impl_tokens` so the free-function code path can reuse the same check.
pub(crate) fn reject_bracket_const_syntax(tokens: &TokenStream2) -> syn::Result<()> {
    for tree in tokens.clone() {
        let TokenTree::Group(group) = &tree else {
            continue;
        };
        if is_const_bound_marker(group) {
            return Err(Error::new_spanned(
                &tree,
                "`[const]` trait bounds are not supported by `#[const_fn_specialization]`, use \
                 `const Trait` instead",
            ));
        }
        reject_bracket_const_syntax(&group.stream())?;
    }
    Ok(())
}

/// Whether `group` is exactly a `[const]` marker: brackets containing a single `const` ident.
fn is_const_bound_marker(group: &Group) -> bool {
    if group.delimiter() != Delimiter::Bracket {
        return false;
    }
    let mut tokens = group.stream().into_iter();
    let Some(TokenTree::Ident(ident)) = tokens.next() else {
        return false;
    };
    ident == "const" && tokens.next().is_none()
}
