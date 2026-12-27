//! What a name in a file stands for, by the `use` that brings it in.
//!
//! Two crates can have a type of one name, and an import can give a type a new name, twice over.
//! So each path of a file is written out in full before anything else reads the file:
//! `R::BadCell` below `use ReplayError as R;` in a file with
//! `use oce_replay::SourceError as ReplayError;` becomes `oce_replay::SourceError::BadCell`.

use std::collections::{BTreeMap, BTreeSet};

use syn::punctuated::Punctuated;
use syn::visit_mut::{self, VisitMut};
use syn::{Attribute, Block, File, Item, Pat, PatPath, Path, PathSegment, Stmt, Token, UseTree};

/// Write out every path of `file` whose first name a `use` of the file, or of a block in it,
/// brings in.
pub fn write_out(file: &mut File) {
    let mut names = Names::default();
    names.add(&file.items);
    names.visit_file_mut(file);
}

/// Each name that `tree` brings in, with the path it stands for. A glob has the name `*` and the
/// path of what is in front of it.
pub fn each_name(tree: &UseTree, visit: &mut dyn FnMut(String, Vec<String>)) {
    fn walk(tree: &UseTree, before: &[String], visit: &mut dyn FnMut(String, Vec<String>)) {
        let with = |name: &syn::Ident| {
            let mut path = before.to_vec();
            if name != "self" || path.is_empty() {
                path.push(name.to_string());
            }
            path
        };
        match tree {
            UseTree::Path(path) => walk(&path.tree, &with(&path.ident), visit),
            UseTree::Group(group) => group.items.iter().for_each(|it| walk(it, before, visit)),
            UseTree::Name(name) => {
                let path = with(&name.ident);
                visit(path.last().cloned().unwrap_or_default(), path);
            }
            UseTree::Rename(rename) => visit(rename.rename.to_string(), with(&rename.ident)),
            UseTree::Glob(_) => visit("*".to_owned(), before.to_vec()),
        }
    }
    walk(tree, &[], visit);
}

/// The names that the imports in scope bring in.
#[derive(Clone, Default)]
struct Names {
    paths: BTreeMap<String, Vec<String>>,
}

impl Names {
    fn add<'i>(&mut self, items: impl IntoIterator<Item = &'i Item>) {
        for item in items {
            if let Item::Use(import) = item {
                each_name(&import.tree, &mut |name, path| {
                    self.paths.insert(name, path);
                });
            }
        }
    }

    /// The path that `name` stands for, through every new name on the way.
    fn path(&self, name: &str) -> Option<Vec<String>> {
        let mut path = self.paths.get(name)?.clone();
        let mut seen = BTreeSet::from([name.to_owned()]);
        while let Some(next) = self.paths.get(&path[0])
            && seen.insert(path[0].clone())
        {
            path.splice(..1, next.iter().cloned());
        }
        Some(path)
    }

    /// Visit with the names of an inner scope in place of these.
    fn within(&mut self, inner: Self, visit: impl FnOnce(&mut Self)) {
        let outer = std::mem::replace(self, inner);
        visit(self);
        *self = outer;
    }
}

impl VisitMut for Names {
    fn visit_item_mod_mut(&mut self, module: &mut syn::ItemMod) {
        let Some((_, items)) = &module.content else {
            return;
        };
        let mut inner = Self::default();
        // A module sees no name of the one around it, but for `use super::*`.
        if items.iter().any(is_all_of_super) {
            inner = self.clone();
        }
        inner.add(items);
        self.within(inner, |names| {
            visit_mut::visit_item_mod_mut(names, module);
        });
    }

    fn visit_block_mut(&mut self, block: &mut Block) {
        let mut inner = self.clone();
        inner.add(block.stmts.iter().filter_map(|statement| match statement {
            Stmt::Item(item) => Some(item),
            _ => None,
        }));
        self.within(inner, |names| visit_mut::visit_block_mut(names, block));
    }

    fn visit_path_mut(&mut self, path: &mut Path) {
        visit_mut::visit_path_mut(self, path);
        let first = path.segments.first().map(|first| first.ident.clone());
        let written = first.and_then(|first| Some((self.path(&first.to_string())?, first.span())));
        let Some((written, span)) = written else {
            return;
        };
        let mut rest = std::mem::take(&mut path.segments).into_iter();
        let mut segments: Punctuated<PathSegment, Token![::]> = written
            .iter()
            .map(|name| PathSegment::from(syn::Ident::new(name, span)))
            .collect();
        // `Result<T>` keeps its arguments under the full name.
        if let (Some(last), Some(first)) = (segments.last_mut(), rest.next()) {
            last.arguments = first.arguments;
        }
        segments.extend(rest);
        path.segments = segments;
    }

    fn visit_pat_mut(&mut self, pattern: &mut Pat) {
        visit_mut::visit_pat_mut(self, pattern);
        // `NoPower` alone reads as a new name, and is a case when an import brings it in.
        if let Pat::Ident(alone) = pattern
            && alone.by_ref.is_none()
            && alone.subpat.is_none()
            && alone.ident.to_string().starts_with(char::is_uppercase)
            && self.paths.contains_key(&alone.ident.to_string())
        {
            let mut path = Path::from(alone.ident.clone());
            self.visit_path_mut(&mut path);
            *pattern = Pat::Path(PatPath {
                attrs: Vec::new(),
                qself: None,
                path,
            });
        }
    }

    fn visit_attribute_mut(&mut self, _: &mut Attribute) {}
}

/// Whether `item` is `use super::*`, alone or in a group.
fn is_all_of_super(item: &Item) -> bool {
    let mut found = false;
    if let Item::Use(import) = item {
        each_name(&import.tree, &mut |name, path| {
            found |= name == "*" && path == ["super"];
        });
    }
    found
}
