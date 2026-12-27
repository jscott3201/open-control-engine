//! What a name in a file stands for, by the `use` that brings it in.
//!
//! Two crates can have a type of one name, and an import can give a type a new name, twice over.
//! So each path of a file is written out in full before anything else reads the file:
//! `R::BadCell` below `use ReplayError as R;` in a file with
//! `use oce_replay::SourceError as ReplayError;` becomes `oce_replay::SourceError::BadCell`. A path
//! from `self` or `super` starts at `crate` then, and the path of a `use` is written out too.

use std::collections::{BTreeMap, BTreeSet};

use proc_macro2::Span;
use syn::punctuated::Punctuated;
use syn::visit_mut::{self, VisitMut};
use syn::{
    Attribute, Block, File, Ident, Item, Pat, PatPath, Path, PathSegment, Stmt, Token, UsePath,
    UseTree,
};

/// Write out every path of `file` that starts with `self` or `super`, or with a name that a `use`
/// of the file or of a block in it brings in. `module` is the module of the file, as
/// `oce-api::params`.
pub fn write_out(file: &mut File, module: &str) {
    let mut names = Names {
        module: module.split("::").skip(1).map(str::to_owned).collect(),
        ..Names::default()
    };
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
    /// The module they are in, from the root of its crate.
    module: Vec<String>,
}

impl Names {
    fn add<'i>(&mut self, items: impl IntoIterator<Item = &'i Item>) {
        let mut modules = Vec::new();
        for item in items {
            match item {
                Item::Use(import) => each_name(&import.tree, &mut |name, path| {
                    let path = self.rooted(&path);
                    self.paths.insert(name, path);
                }),
                Item::Mod(module) => modules.push(module.ident.to_string()),
                _ => {}
            }
        }
        // Last, because a path starts at the module `validate` and not at a function of that name.
        for name in modules {
            let path = self.rooted(&["self".to_owned(), name.clone()]);
            self.paths.insert(name, path);
        }
    }

    /// `path` with the module that `self` and `super` mean, from the root of the crate.
    fn rooted(&self, path: &[String]) -> Vec<String> {
        let steps = path.iter().take_while(|name| is_relative(name)).count();
        if steps == 0 {
            return path.to_vec();
        }
        let up = path[..steps].iter().filter(|name| *name == "super");
        let module = &self.module[..self.module.len().saturating_sub(up.count())];
        let crate_root = std::iter::once("crate".to_owned());
        let all = crate_root.chain(module.iter().chain(&path[steps..]).cloned());
        all.collect()
    }

    /// `path` as one that says where it starts, or `None` when it does already.
    fn written_out(&self, path: &[String]) -> Option<Vec<String>> {
        if is_relative(&path[0]) {
            return Some(self.rooted(path));
        }
        let mut written = self.path(&path[0])?;
        written.extend_from_slice(&path[1..]);
        Some(written)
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

    /// Write out the path of a `use`.
    fn import(&self, tree: &mut UseTree) {
        match tree {
            UseTree::Group(group) => group.items.iter_mut().for_each(|tree| self.import(tree)),
            UseTree::Path(_) => {
                let mut path = Vec::new();
                while let UseTree::Path(step) = tree {
                    path.push(step.ident.to_string());
                    *tree = (*step.tree).clone();
                }
                // `use a::a;` brings in `a` itself.
                let written = self.written_out(&path).filter(|to| to[0] != path[0]);
                let path = written.unwrap_or(path);
                for name in path.iter().rev() {
                    *tree = UseTree::Path(UsePath {
                        ident: Ident::new(name, Span::call_site()),
                        colon2_token: Default::default(),
                        tree: Box::new(tree.clone()),
                    });
                }
            }
            _ => {}
        }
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
        inner.module.clone_from(&self.module);
        inner.module.push(module.ident.to_string());
        inner.add(items);
        self.within(inner, |names| {
            visit_mut::visit_item_mod_mut(names, module);
        });
    }

    fn visit_item_use_mut(&mut self, import: &mut syn::ItemUse) {
        self.import(&mut import.tree);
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
        let names: Vec<String> = path
            .segments
            .iter()
            .map(|it| it.ident.to_string())
            .collect();
        if names.len() == 1 && is_relative(&names[0]) {
            return; // the value `self`
        }
        let Some(written) = self.written_out(&names) else {
            return;
        };
        let span = path.segments[0].ident.span();
        let mut segments: Punctuated<PathSegment, Token![::]> = written
            .iter()
            .map(|name| PathSegment::from(Ident::new(name, span)))
            .collect();
        // `Result<T>` keeps its arguments under the full name.
        for (new, old) in segments.iter_mut().rev().zip(path.segments.iter().rev()) {
            new.arguments = old.arguments.clone();
        }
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

fn is_relative(name: &str) -> bool {
    matches!(name, "self" | "super")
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
