//! Each `match` that tells apart the cases of an enum, with the cases its patterns name.
//!
//! An error of another crate is `#[non_exhaustive]`, so a `match` over it needs a last arm, and the
//! compiler does not say when a new case takes that arm. `mappings::problems` says it.

use std::collections::BTreeMap;

use syn::punctuated::Punctuated;
use syn::visit::{self, Visit};
use syn::{Attribute, Pat, PathSegment, Token};

use crate::imports;
use crate::scan::last;

/// The name under which the cases of a `use Enum::*` are recorded.
const GLOB: &str = "*";

/// The cases of an enum that patterns name. A case is `true` when an arm takes every value of it,
/// and `false` when each arm that names it has an `if` or a value for one of its fields: the last
/// arm then takes the rest of them.
pub type Cases = BTreeMap<String, bool>;

/// One `match` over the cases of an enum.
#[derive(Clone, Debug)]
pub struct Match {
    pub krate: String,
    /// The file and the function: `crates/oce-api/src/frame.rs::frame_refusal`.
    pub place: String,
    /// The cases, by the path that stands before them in the pattern.
    pub cases: BTreeMap<String, Cases>,
    /// The cases without a path before them, and the enums whose cases a `use Enum::*` in scope
    /// brings in. `Ok`, `Err`, `Some` and `None` are among them, and are cases of neither.
    pub alone: Cases,
    pub globs: Vec<String>,
}

/// Every `match` of `file` that names a case, except in code for tests alone.
pub fn matches(
    krate: &str,
    path: &str,
    file: &syn::File,
    only_in_tests: fn(&[Attribute]) -> bool,
) -> Vec<Match> {
    let mut finder = Finder {
        krate,
        path,
        only_in_tests,
        owner: String::new(),
        self_path: String::new(),
        function: String::new(),
        globs: Vec::new(),
        found: Vec::new(),
    };
    finder.visit_file(file);
    finder.found
}

struct Finder<'a> {
    krate: &'a str,
    path: &'a str,
    only_in_tests: fn(&[Attribute]) -> bool,
    /// The type of the `impl` around the function, and the path that `Self` stands for there.
    owner: String,
    self_path: String,
    function: String,
    /// The enums whose cases a `use Enum::*` names alone.
    globs: Vec<String>,
    found: Vec<Match>,
}

impl Finder<'_> {
    fn within(&mut self, name: &syn::Ident, visit: impl FnOnce(&mut Self)) {
        let name = if self.owner.is_empty() {
            name.to_string()
        } else {
            format!("{}::{name}", self.owner)
        };
        let outer = std::mem::replace(&mut self.function, name);
        visit(self);
        self.function = outer;
    }
}

impl<'ast> Visit<'ast> for Finder<'_> {
    fn visit_item_mod(&mut self, module: &'ast syn::ItemMod) {
        if !(self.only_in_tests)(&module.attrs) {
            let outer = self.globs.len();
            visit::visit_item_mod(self, module);
            self.globs.truncate(outer);
        }
    }

    fn visit_block(&mut self, block: &'ast syn::Block) {
        let outer = self.globs.len();
        visit::visit_block(self, block);
        self.globs.truncate(outer);
    }

    fn visit_item_impl(&mut self, block: &'ast syn::ItemImpl) {
        let path = match &*block.self_ty {
            syn::Type::Path(path) => written(&path.path.segments),
            _ => String::new(),
        };
        let owner = last(&path).to_owned();
        let outer = (
            std::mem::replace(&mut self.owner, owner),
            std::mem::replace(&mut self.self_path, path),
        );
        visit::visit_item_impl(self, block);
        (self.owner, self.self_path) = outer;
    }

    fn visit_item_fn(&mut self, item: &'ast syn::ItemFn) {
        if !(self.only_in_tests)(&item.attrs) {
            self.within(&item.sig.ident, |finder| visit::visit_item_fn(finder, item));
        }
    }

    fn visit_impl_item_fn(&mut self, item: &'ast syn::ImplItemFn) {
        if !(self.only_in_tests)(&item.attrs) {
            self.within(&item.sig.ident, |finder| {
                visit::visit_impl_item_fn(finder, item);
            });
        }
    }

    fn visit_item_use(&mut self, import: &'ast syn::ItemUse) {
        imports::each_name(&import.tree, &mut |name, path| {
            if name == GLOB {
                self.globs.push(path.join("::"));
            }
        });
    }

    fn visit_expr_match(&mut self, found: &'ast syn::ExprMatch) {
        let mut named = Named::default();
        for arm in &found.arms {
            named.pattern(&arm.pat, arm.guard.is_none());
        }
        let mut cases = named.of;
        if let Some(own) = cases.remove("Self") {
            add(&mut cases, &self.self_path, &own);
        }
        let alone = cases.remove(GLOB).unwrap_or_default();
        if !cases.is_empty() || !(alone.is_empty() || self.globs.is_empty()) {
            self.found.push(Match {
                krate: self.krate.to_owned(),
                place: format!("{}::{}", self.path, self.function),
                cases,
                alone,
                globs: self.globs.clone(),
            });
        }
        visit::visit_expr_match(self, found);
    }
}

fn add(cases: &mut BTreeMap<String, Cases>, enumeration: &str, more: &Cases) {
    let of = cases.entry(enumeration.to_owned()).or_default();
    for (case, whole) in more {
        *of.entry(case.clone()).or_default() |= whole;
    }
}

/// The cases in patterns, by the path before them, or by [`GLOB`] for one that stands alone.
#[derive(Default)]
struct Named {
    of: BTreeMap<String, Cases>,
}

impl Named {
    /// Record each case in `pattern`. `whole` says that nothing else in the arm decides whether
    /// the arm is taken.
    fn pattern(&mut self, pattern: &Pat, whole: bool) {
        match pattern {
            Pat::Or(found) => found.cases.iter().for_each(|it| self.pattern(it, whole)),
            Pat::Paren(found) => self.pattern(&found.pat, whole),
            Pat::Reference(found) => self.pattern(&found.pat, whole),
            Pat::Tuple(found) => self.parts(&found.elems.iter().collect::<Vec<_>>(), whole),
            Pat::Slice(found) => self.parts(&found.elems.iter().collect::<Vec<_>>(), false),
            Pat::Path(found) => self.case(&found.path, &[], whole),
            Pat::TupleStruct(found) => {
                self.case(&found.path, &found.elems.iter().collect::<Vec<_>>(), whole);
            }
            Pat::Struct(found) => {
                let fields: Vec<&Pat> = found.fields.iter().map(|field| &*field.pat).collect();
                self.case(&found.path, &fields, whole);
            }
            Pat::Ident(found) => {
                if let Some((_, inner)) = &found.subpat {
                    self.pattern(inner, whole);
                } else if is_a_case(&found.ident) {
                    self.record(GLOB, &found.ident.to_string(), whole);
                }
            }
            _ => {}
        }
    }

    fn case(&mut self, path: &syn::Path, fields: &[&Pat], whole: bool) {
        let path = written(&path.segments);
        let (of, case) = path.rsplit_once("::").unwrap_or((GLOB, &path));
        let every_value = fields.iter().all(|field| takes_every_value(field));
        self.record(of, case, whole && every_value);
        self.parts(fields, whole);
    }

    /// The patterns that stand beside each other: one takes every value of its case only when the
    /// others take any.
    fn parts(&mut self, parts: &[&Pat], whole: bool) {
        for (index, part) in parts.iter().enumerate() {
            let mut others = parts
                .iter()
                .enumerate()
                .filter(|(other, _)| *other != index);
            let alone = others.all(|(_, other)| takes_every_value(other));
            self.pattern(part, whole && alone);
        }
    }

    fn record(&mut self, of: &str, case: &str, whole: bool) {
        add(&mut self.of, of, &Cases::from([(case.to_owned(), whole)]));
    }
}

/// Whether `pattern` only gives names to what is there.
fn takes_every_value(pattern: &Pat) -> bool {
    match pattern {
        Pat::Wild(_) | Pat::Rest(_) => true,
        Pat::Ident(found) => match &found.subpat {
            Some((_, inner)) => takes_every_value(inner),
            None => !is_a_case(&found.ident),
        },
        Pat::Paren(found) => takes_every_value(&found.pat),
        Pat::Reference(found) => takes_every_value(&found.pat),
        Pat::Tuple(found) => found.elems.iter().all(takes_every_value),
        _ => false,
    }
}

/// `Case` alone reads as a new name, and a new name starts with a small letter.
fn is_a_case(name: &syn::Ident) -> bool {
    name.to_string().starts_with(char::is_uppercase)
}

/// A path as it is written, without the arguments of its parts.
pub fn written(segments: &Punctuated<PathSegment, Token![::]>) -> String {
    let names: Vec<String> = segments.iter().map(|part| part.ident.to_string()).collect();
    names.join("::")
}
