//! The public types that a macro declares.
//!
//! A macro body is no syntax tree: `$name` and `$(...)*` stand where a name and a list will be.
//! So a type in one is read from its tokens: the attributes before `pub enum` or `pub struct`, and
//! each variant whose name has a group of fields behind it.

use proc_macro2::{Delimiter, Group, TokenStream, TokenTree};

use crate::scan::{Member, PublicType, Shape, Variant};

/// Every public type declared anywhere in the tokens of a macro, or of a call of one.
pub fn types(krate: &str, module: &str, tokens: TokenStream) -> Vec<PublicType> {
    let mut found = Vec::new();
    each_list(tokens, &mut |list| {
        for at in 0..list.len() {
            let is_enum = is_word(list.get(at + 1), "enum");
            if !is_word(list.get(at), "pub") || !(is_enum || is_word(list.get(at + 1), "struct")) {
                continue;
            }
            let Some(name) = list.get(at + 2).map(ToString::to_string) else {
                continue;
            };
            let attributes = attributes_before(&list[..at]);
            let body = list[at + 3..].iter().find_map(|token| match token {
                TokenTree::Group(group) => Some(flat(group.stream())),
                _ => None,
            });
            let body = body.unwrap_or_default();
            let shape = if is_enum {
                Shape::Enum(variants(&body))
            } else {
                Shape::Struct(public_fields(&body))
            };
            let named = |name: &str| attributes.iter().find(|a| is_word(a.first(), name));
            found.push(PublicType {
                krate: krate.to_owned(),
                path: format!("{module}::{name}"),
                name,
                shape,
                non_exhaustive: named("non_exhaustive").is_some(),
                must_use: named("must_use").map(|attribute| {
                    let text = attribute.last().map(ToString::to_string);
                    text.unwrap_or_default().trim_matches('"').to_owned()
                }),
                derives_error: named("derive").is_some_and(|attribute| {
                    let mut words = attribute.iter().filter_map(|token| match token {
                        TokenTree::Group(list) => Some(flat(list.stream())),
                        _ => None,
                    });
                    words.any(|list| list.iter().any(|word| is_word(Some(word), "Error")))
                }),
                members: Vec::<Member>::new(),
            });
        }
    });
    found
}

/// The types with an `impl Error for` in the tokens of a macro.
pub fn errors(tokens: TokenStream) -> Vec<String> {
    let mut found = Vec::new();
    each_list(tokens, &mut |list| {
        for window in list.windows(3) {
            if is_word(window.first(), "Error") && is_word(window.get(1), "for") {
                found.push(window[2].to_string());
            }
        }
    });
    found
}

/// Call `visit` for the tokens of every group, outermost first.
fn each_list(tokens: TokenStream, visit: &mut dyn FnMut(&[TokenTree])) {
    let list = flat(tokens);
    visit(&list);
    for token in &list {
        if let TokenTree::Group(group) = token {
            each_list(group.stream(), visit);
        }
    }
}

/// The tokens with `$` left out and each `$(...)` replaced by what it repeats.
fn flat(tokens: TokenStream) -> Vec<TokenTree> {
    let mut list = Vec::new();
    let mut repeats = false;
    for token in tokens {
        match token {
            TokenTree::Punct(mark) if mark.as_char() == '$' => repeats = true,
            TokenTree::Group(group) if repeats && group.delimiter() == Delimiter::Parenthesis => {
                list.extend(flat(group.stream()));
                repeats = false;
            }
            token => {
                list.push(token);
                repeats = false;
            }
        }
    }
    list
}

fn is_word(token: Option<&TokenTree>, word: &str) -> bool {
    matches!(token, Some(TokenTree::Ident(ident)) if ident == word)
}

/// The attributes that end `list`, each as the tokens between its brackets.
fn attributes_before(mut list: &[TokenTree]) -> Vec<Vec<TokenTree>> {
    let mut found = Vec::new();
    while let [before @ .., TokenTree::Punct(mark), TokenTree::Group(group)] = list
        && mark.as_char() == '#'
        && group.delimiter() == Delimiter::Bracket
    {
        found.push(flat(group.stream()));
        list = before;
    }
    found
}

/// The variants that have a group of fields. One without needs no attribute, and its name is
/// often a `$name`.
fn variants(body: &[TokenTree]) -> Vec<Variant> {
    let mut found = Vec::new();
    for at in 1..body.len() {
        let (TokenTree::Ident(name), TokenTree::Group(group)) = (&body[at - 1], &body[at]) else {
            continue;
        };
        if group.delimiter() == Delimiter::Bracket || Group::stream(group).is_empty() {
            continue;
        }
        let attributes = attributes_before(&body[..at - 1]);
        found.push(Variant {
            name: name.to_string(),
            has_fields: true,
            unnamed: group.delimiter() == Delimiter::Parenthesis,
            non_exhaustive: attributes
                .iter()
                .any(|a| is_word(a.first(), "non_exhaustive")),
        });
    }
    found
}

fn public_fields(body: &[TokenTree]) -> Vec<String> {
    let pairs = body.windows(2);
    pairs
        .filter(|pair| is_word(pair.first(), "pub"))
        .map(|pair| pair[1].to_string())
        .collect()
}
