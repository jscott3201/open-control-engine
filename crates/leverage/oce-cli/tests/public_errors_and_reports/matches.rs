//! Each `match` that tells apart the cases of an enum, with the cases its patterns name.
//!
//! An error of another crate is `#[non_exhaustive]`, so a `match` over it needs a last arm, and the
//! compiler does not say when a new case takes that arm. `audit::mapping_problems` says it.

use std::collections::{BTreeMap, BTreeSet};

use syn::visit::{self, Visit};
use syn::{Attribute, Expr, Pat, UseTree};

/// The name under which the cases of a `use Enum::*` are recorded.
pub const GLOB: &str = "*";

/// One `match` over the cases of an enum.
#[derive(Clone, Debug)]
pub struct Match {
    pub krate: String,
    /// The file and the function: `crates/oce-api/src/frame.rs::frame_refusal`.
    pub place: String,
    /// The cases, by the name that stands before `::` in the pattern.
    pub cases: BTreeMap<String, BTreeSet<String>>,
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
    /// The type of the `impl` around the function.
    owner: String,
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
            visit::visit_item_mod(self, module);
        }
    }

    fn visit_item_impl(&mut self, block: &'ast syn::ItemImpl) {
        let owner = match &*block.self_ty {
            syn::Type::Path(path) => path.path.segments.last().map(|last| last.ident.to_string()),
            _ => None,
        };
        let outer = std::mem::replace(&mut self.owner, owner.unwrap_or_default());
        visit::visit_item_impl(self, block);
        self.owner = outer;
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

    fn visit_use_tree(&mut self, tree: &'ast UseTree) {
        if let UseTree::Path(path) = tree
            && matches!(&*path.tree, UseTree::Glob(_))
        {
            self.globs.push(path.ident.to_string());
        }
        visit::visit_use_tree(self, tree);
    }

    fn visit_expr_match(&mut self, found: &'ast syn::ExprMatch) {
        let mut named = Cases::default();
        for arm in &found.arms {
            named.visit_pat(&arm.pat);
        }
        let mut cases = named.of;
        if let Some(own) = cases.remove("Self") {
            cases.entry(self.owner.clone()).or_default().extend(own);
        }
        if let Some(bare) = cases.remove(GLOB) {
            for enumeration in &self.globs {
                let cases = cases.entry(enumeration.clone()).or_default();
                cases.extend(bare.iter().cloned());
            }
        }
        if !cases.is_empty() {
            self.found.push(Match {
                krate: self.krate.to_owned(),
                place: format!("{}::{}", self.path, self.function),
                cases,
            });
        }
        visit::visit_expr_match(self, found);
    }
}

/// The cases in patterns, by the name before them, or by [`GLOB`] for one that stands alone.
#[derive(Default)]
struct Cases {
    of: BTreeMap<String, BTreeSet<String>>,
}

impl<'ast> Visit<'ast> for Cases {
    fn visit_pat(&mut self, pattern: &'ast Pat) {
        let path = match pattern {
            Pat::Path(found) => Some(&found.path),
            Pat::TupleStruct(found) => Some(&found.path),
            Pat::Struct(found) => Some(&found.path),
            _ => None,
        };
        if let Some(path) = path {
            let mut last = path
                .segments
                .iter()
                .rev()
                .map(|part| part.ident.to_string());
            let case = last.next().unwrap_or_default();
            let of = last.next().unwrap_or_else(|| GLOB.to_owned());
            self.of.entry(of).or_default().insert(case);
        }
        // `Case` alone reads as a new name, and a new name starts with a small letter.
        if let Pat::Ident(alone) = pattern {
            let name = alone.ident.to_string();
            if name.starts_with(char::is_uppercase) {
                self.of.entry(GLOB.to_owned()).or_default().insert(name);
            }
        }
        visit::visit_pat(self, pattern);
    }

    fn visit_expr(&mut self, _: &'ast Expr) {}
}
