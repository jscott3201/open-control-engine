//! Reads the public types of a crate from its sources, and what tells an error or a report.
//!
//! The module tree is walked from `src/lib.rs`, so a file behind `#[cfg(test)]` is left out and
//! every other one is read. A type counts as public when it is declared `pub`, in a private module
//! too: a `pub use` anywhere can hand it to a host, under another name if it likes, and `pub(crate)`
//! is the way to say that none may. Attributes and doc comments are read from the syntax tree, so
//! their order and length do not matter.

use std::collections::{BTreeMap, BTreeSet};

use syn::punctuated::Punctuated;
use syn::{
    Attribute, Expr, ExprLit, Fields, GenericArgument, Item, Lit, Meta, PathArguments, ReturnType,
    Token, Type, TypeParamBound, Visibility,
};

use crate::imports;
use crate::macros;
use crate::matches::{self, Match};

/// A source file by its path from the repository root, with `/` between the parts.
pub type Reader<'a> = dyn Fn(&str) -> Option<String> + 'a;

/// One enum variant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variant {
    pub name: String,
    pub has_fields: bool,
    /// Whether the fields have no names, so that a host takes them by their numbers.
    pub unnamed: bool,
    pub non_exhaustive: bool,
}

/// What a type is made of, as far as another crate can see it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shape {
    Enum(Vec<Variant>),
    /// The names of the public fields.
    Struct(Vec<String>),
}

/// One public type.
#[derive(Clone, Debug)]
pub struct PublicType {
    pub krate: String,
    pub name: String,
    /// `crate::module::Name`, by the modules it is declared in.
    pub path: String,
    pub shape: Shape,
    pub non_exhaustive: bool,
    /// The text of `#[must_use = "..."]`, empty for a bare `#[must_use]`.
    pub must_use: Option<String>,
    pub derives_error: bool,
    /// What a host can read from it: each field, and each public method of `&self` alone.
    pub members: Vec<Member>,
}

/// A field or a method through which a type shows a value.
#[derive(Clone, Debug)]
pub struct Member {
    pub name: String,
    pub types: BTreeSet<String>,
}

/// What the sources of one or more crates say. A name in them is a path that its file writes out in
/// full: `oce_replay::SourceError` for an imported type, `Trace` for one of the same module.
#[derive(Debug, Default)]
pub struct Scan {
    /// The crates that were read.
    crates: BTreeSet<String>,
    /// `(crate, module)` of every module, by its own name.
    modules: BTreeSet<(String, String)>,
    pub types: Vec<PublicType>,
    /// `(crate, type)` of every `impl Error for`.
    pub error_impls: BTreeSet<(String, String)>,
    /// The calls that return `(crate, type)` as their error.
    pub returned_as_error: BTreeMap<(String, String), BTreeSet<String>>,
    /// The methods of public traits that return `(crate, type)` as their error, which code
    /// outside the crate implements and so has to build.
    pub returned_by_implementers: BTreeMap<(String, String), BTreeSet<String>>,
    /// `(crate, new name)` to what it stands for, for every `use ... as ...`.
    renames: BTreeMap<(String, String), String>,
    /// `(module, name)` to what it stands for, for every `use` in a module.
    imports: BTreeMap<(String, String), String>,
    /// Every `match` over the cases of an enum.
    pub matches: Vec<Match>,
}

/// One signature whose error type is still to be read, once every alias of the crate is known.
struct Signature {
    site: String,
    by_implementer: bool,
    output: Type,
}

/// What one crate's walk collects before the aliases are applied.
#[derive(Default)]
struct Pending {
    signatures: Vec<Signature>,
    methods: Vec<(String, Member)>,
    aliases: BTreeMap<String, Type>,
}

impl Scan {
    /// Read the crate `krate` whose sources are in `src` (`crates/oce-api/src`).
    pub fn read_crate(&mut self, krate: &str, src: &str, read: &Reader<'_>) {
        self.crates.insert(krate.to_owned());
        let mut walk = Walk {
            krate,
            read,
            scan: self,
            pending: Pending::default(),
        };
        walk.file(krate, &format!("{src}/lib.rs"), src);
        let pending = walk.pending;
        for signature in &pending.signatures {
            let mut errors = BTreeSet::new();
            error_names(&signature.output, &pending.aliases, &mut errors);
            for error in errors {
                let key = (krate.to_owned(), error);
                if signature.by_implementer {
                    let sites = self.returned_by_implementers.entry(key.clone());
                    sites.or_default().insert(signature.site.clone());
                }
                let sites = self.returned_as_error.entry(key);
                sites.or_default().insert(signature.site.clone());
            }
        }
        for (owner, member) in pending.methods {
            let owners = self.types.iter_mut();
            for found in owners.filter(|found| found.krate == krate && found.name == owner) {
                found.members.push(member.clone());
            }
        }
    }

    /// The public types that `name` can mean in `krate`. A path that starts at the root of a crate
    /// means the type in the module that it names, or what that module imports under the name, and
    /// nothing when the crate was not read (`std`). Any other name goes by its last part.
    pub fn named(&self, krate: &str, name: &str) -> Vec<&PublicType> {
        self.follow(krate, name, &mut BTreeSet::new())
    }

    /// [`Scan::named`] with the names on the way, because two modules can import from each other.
    fn follow(
        &self,
        krate: &str,
        name: &str,
        seen: &mut BTreeSet<(String, String)>,
    ) -> Vec<&PublicType> {
        if !seen.insert((krate.to_owned(), name.to_owned())) {
            return Vec::new();
        }
        let Some((before, last)) = name.rsplit_once("::") else {
            return self.by_name(krate, name, seen);
        };
        let mut modules = before.split("::");
        let first = modules.next().unwrap_or(before);
        let from = if first == "crate" {
            krate
        } else if self.modules.contains(&(krate.to_owned(), first.to_owned())) {
            return self.by_name(krate, last, seen); // a module that a `use ...::*` brings in
        } else if let Some(other) = self.crates.get(&first.replace('_', "-")) {
            other
        } else {
            return Vec::new();
        };
        let module = modules.fold(from.to_owned(), |all, module| format!("{all}::{module}"));
        let path = format!("{module}::{last}");
        if let Some(found) = self.types.iter().find(|found| found.path == path) {
            return vec![found];
        }
        if let Some(path) = self.imports.get(&(module, last.to_owned())) {
            let handed_on = self.follow(from, path, seen);
            if !handed_on.is_empty() {
                return handed_on;
            }
        }
        self.by_name(from, last, seen)
    }

    /// The types of `krate` with the name `name`, else what an import there gives that name, else
    /// every type that has it.
    fn by_name(
        &self,
        krate: &str,
        name: &str,
        seen: &mut BTreeSet<(String, String)>,
    ) -> Vec<&PublicType> {
        let of = |found: &&PublicType| found.krate == krate && found.name == name;
        let here: Vec<_> = self.types.iter().filter(of).collect();
        if !here.is_empty() {
            return here;
        }
        if let Some(path) = self.renames.get(&(krate.to_owned(), name.to_owned())) {
            return self.follow(krate, path, seen);
        }
        self.types.iter().filter(|t| t.name == name).collect()
    }
}

struct Walk<'a> {
    krate: &'a str,
    read: &'a Reader<'a>,
    scan: &'a mut Scan,
    pending: Pending,
}

impl Walk<'_> {
    /// Read one file, whose child modules are in `children`.
    fn file(&mut self, module: &str, path: &str, children: &str) {
        let text = (self.read)(path).unwrap_or_else(|| panic!("{module} has no file {path}"));
        let mut file = syn::parse_file(&text).unwrap_or_else(|error| panic!("{path}: {error}"));
        imports::write_out(&mut file, module);
        let found = matches::matches(self.krate, path, &file, only_in_tests);
        self.scan.matches.extend(found);
        self.items(module, path, children, &file.items);
    }

    fn items(&mut self, module: &str, path: &str, children: &str, items: &[Item]) {
        for item in items {
            match item {
                Item::Mod(declared) if !only_in_tests(&declared.attrs) => {
                    let name = declared.ident.to_string();
                    let key = (self.krate.to_owned(), name.clone());
                    self.scan.modules.insert(key);
                    let inner = format!("{module}::{name}");
                    let directory = format!("{children}/{name}");
                    if let Some((_, items)) = &declared.content {
                        self.items(&inner, path, &directory, items);
                    } else if let Some(at) = text_of(&declared.attrs, "path") {
                        let file = normal(&format!("{}/{at}", parent(path)));
                        self.file(&inner, &file, parent(&file));
                    } else {
                        let beside = format!("{directory}.rs");
                        if (self.read)(&beside).is_some() {
                            self.file(&inner, &beside, &directory);
                        } else {
                            self.file(&inner, &format!("{directory}/mod.rs"), &directory);
                        }
                    }
                }
                Item::Enum(declared) if is_public(&declared.vis) => {
                    let variants = declared.variants.iter().map(|variant| Variant {
                        name: variant.ident.to_string(),
                        has_fields: !variant.fields.is_empty(),
                        unnamed: matches!(variant.fields, Fields::Unnamed(_)),
                        non_exhaustive: has(&variant.attrs, "non_exhaustive"),
                    });
                    let shape = Shape::Enum(variants.collect());
                    let fields = declared
                        .variants
                        .iter()
                        .flat_map(|v| members(&v.fields, false));
                    let fields = fields.collect();
                    self.found(module, &declared.ident, &declared.attrs, shape, fields);
                }
                Item::Struct(declared) if is_public(&declared.vis) => {
                    let public = members(&declared.fields, true);
                    let shape = Shape::Struct(public.iter().map(|m| m.name.clone()).collect());
                    self.found(module, &declared.ident, &declared.attrs, shape, public);
                }
                Item::Fn(declared) if is_public(&declared.vis) => {
                    self.signature(declared.sig.ident.to_string(), &declared.sig.output, false);
                }
                Item::Trait(declared) if is_public(&declared.vis) => {
                    for item in &declared.items {
                        if let syn::TraitItem::Fn(method) = item {
                            let site = format!("{}::{}", declared.ident, method.sig.ident);
                            self.signature(site, &method.sig.output, true);
                        }
                    }
                }
                Item::Impl(block) if !only_in_tests(&block.attrs) => self.implementation(block),
                Item::Type(alias) => {
                    let name = alias.ident.to_string();
                    self.pending.aliases.insert(name, (*alias.ty).clone());
                }
                Item::Use(import) => self.import(module, import),
                Item::Macro(call) if !only_in_tests(&call.attrs) => {
                    let krate = self.krate;
                    for name in macros::errors(call.mac.tokens.clone()) {
                        self.scan.error_impls.insert((krate.to_owned(), name));
                    }
                    let types = macros::types(krate, module, call.mac.tokens.clone());
                    self.scan.types.extend(types);
                }
                _ => {}
            }
        }
    }

    fn found(
        &mut self,
        module: &str,
        name: &syn::Ident,
        attributes: &[Attribute],
        shape: Shape,
        members: Vec<Member>,
    ) {
        self.scan.types.push(PublicType {
            krate: self.krate.to_owned(),
            name: name.to_string(),
            path: format!("{module}::{name}"),
            shape,
            non_exhaustive: has(attributes, "non_exhaustive"),
            must_use: has(attributes, "must_use")
                .then(|| text_of(attributes, "must_use").unwrap_or_default()),
            derives_error: derives(attributes, "Error"),
            members,
        });
    }

    fn signature(&mut self, site: String, output: &ReturnType, by_implementer: bool) {
        if let ReturnType::Type(_, output) = output {
            self.pending.signatures.push(Signature {
                site,
                by_implementer,
                output: (**output).clone(),
            });
        }
    }

    fn implementation(&mut self, block: &syn::ItemImpl) {
        let mut owners = BTreeSet::new();
        type_names(&block.self_ty, &mut owners);
        let owner = match &*block.self_ty {
            Type::Path(path) => path.path.segments.last().map(|last| last.ident.to_string()),
            _ => None,
        };
        let Some(owner) = owner else { return };
        let of_trait = block.trait_.as_ref().map(|(_, path, _)| path);
        if let Some(last) = of_trait.and_then(|path| path.segments.last()) {
            if last.ident == "Error" {
                let key = (self.krate.to_owned(), owner.clone());
                self.scan.error_impls.insert(key);
            }
            // `type Error = E` of `TryFrom`, `type Err = E` of `FromStr`.
            for item in &block.items {
                if let syn::ImplItem::Type(alias) = item
                    && (alias.ident == "Error" || alias.ident == "Err")
                {
                    let mut names = BTreeSet::new();
                    type_names(&alias.ty, &mut names);
                    for name in names {
                        let site = format!("{owner} as {}", last.ident);
                        let key = (self.krate.to_owned(), name);
                        let sites = self.scan.returned_as_error.entry(key);
                        sites.or_default().insert(site);
                    }
                }
            }
            return;
        }
        for item in &block.items {
            if let syn::ImplItem::Fn(method) = item
                && is_public(&method.vis)
            {
                let name = method.sig.ident.to_string();
                self.signature(format!("{owner}::{name}"), &method.sig.output, false);
                // What `&self` alone shows. A call with arguments, or one that uses the value up,
                // does something and is not a part of it.
                let shows = method.sig.inputs.len() == 1
                    && method
                        .sig
                        .receiver()
                        .is_some_and(|it| it.reference.is_some());
                if shows && let ReturnType::Type(_, output) = &method.sig.output {
                    let mut types = BTreeSet::new();
                    type_names(output, &mut types);
                    // The error of a `Result` says that the method failed, and is not shown.
                    let mut errors = BTreeSet::new();
                    error_names(output, &BTreeMap::new(), &mut errors);
                    types.retain(|name| !errors.contains(name));
                    let member = Member { name, types };
                    self.pending.methods.push((owner.clone(), member));
                }
            }
        }
    }

    fn import(&mut self, module: &str, import: &syn::ItemUse) {
        imports::each_name(&import.tree, &mut |name, path| {
            if name == "*" {
                return;
            }
            let renamed = path.last() != Some(&name);
            let path = path.join("::");
            if renamed {
                let key = (self.krate.to_owned(), name.clone());
                self.scan.renames.insert(key, path.clone());
            }
            self.scan.imports.insert((module.to_owned(), name), path);
        });
    }
}

/// The fields as members: all of them (an enum's are public), or the public ones alone.
fn members(fields: &Fields, only_public: bool) -> Vec<Member> {
    let seen = fields.iter().enumerate();
    let seen = seen.filter(|(_, field)| !only_public || is_public(&field.vis));
    seen.map(|(index, field)| {
        let mut types = BTreeSet::new();
        type_names(&field.ty, &mut types);
        let name = field.ident.as_ref();
        Member {
            name: name.map_or_else(|| index.to_string(), ToString::to_string),
            types,
        }
    })
    .collect()
}

/// The last part of a path: `SourceError` of `oce_replay::SourceError`.
pub fn last(path: &str) -> &str {
    path.rsplit("::").next().unwrap_or(path)
}

/// Every type written in `ty`, arguments included.
fn type_names(ty: &Type, names: &mut BTreeSet<String>) {
    each_path(ty, &mut |path| {
        names.insert(matches::written(&path.segments));
    });
}

/// The names in the error position of every `Result` in `ty`, one behind an alias included.
fn error_names(ty: &Type, aliases: &BTreeMap<String, Type>, names: &mut BTreeSet<String>) {
    each_path(ty, &mut |path| {
        let Some(segment) = path.segments.last() else {
            return;
        };
        let types: Vec<&Type> = match &segment.arguments {
            PathArguments::AngleBracketed(list) => list
                .args
                .iter()
                .filter_map(|argument| match argument {
                    GenericArgument::Type(ty) => Some(ty),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        if segment.ident == "Result" && types.len() == 2 {
            type_names(types[1], names);
        } else if let Some(alias) = aliases.get(&segment.ident.to_string()) {
            // An alias names its own right-hand side only through a longer path
            // (`type Result<T> = std::result::Result<T, E>`), so it is read without aliases.
            error_names(alias, &BTreeMap::new(), names);
        }
    });
}

/// Every path in `ty`, outermost first.
fn each_path<'t>(ty: &'t Type, visit: &mut dyn FnMut(&'t syn::Path)) {
    match ty {
        Type::Path(path) => {
            visit(&path.path);
            for segment in &path.path.segments {
                segment_arguments(segment, visit);
            }
        }
        Type::Reference(inner) => each_path(&inner.elem, visit),
        Type::Slice(inner) => each_path(&inner.elem, visit),
        Type::Array(inner) => each_path(&inner.elem, visit),
        Type::Paren(inner) => each_path(&inner.elem, visit),
        Type::Group(inner) => each_path(&inner.elem, visit),
        Type::Ptr(inner) => each_path(&inner.elem, visit),
        Type::Tuple(tuple) => tuple.elems.iter().for_each(|ty| each_path(ty, visit)),
        Type::ImplTrait(of) => bounds(&of.bounds, visit),
        Type::TraitObject(of) => bounds(&of.bounds, visit),
        _ => {}
    }
}

fn bounds<'t>(
    bounds: &'t Punctuated<TypeParamBound, Token![+]>,
    visit: &mut dyn FnMut(&'t syn::Path),
) {
    for bound in bounds {
        if let TypeParamBound::Trait(bound) = bound {
            for segment in &bound.path.segments {
                segment_arguments(segment, visit);
            }
        }
    }
}

fn segment_arguments<'t>(segment: &'t syn::PathSegment, visit: &mut dyn FnMut(&'t syn::Path)) {
    match &segment.arguments {
        PathArguments::AngleBracketed(list) => {
            for argument in &list.args {
                match argument {
                    GenericArgument::Type(ty) => each_path(ty, visit),
                    // `impl Iterator<Item = T>`.
                    GenericArgument::AssocType(of) => each_path(&of.ty, visit),
                    _ => {}
                }
            }
        }
        PathArguments::Parenthesized(list) => {
            list.inputs.iter().for_each(|ty| each_path(ty, visit));
            if let ReturnType::Type(_, output) = &list.output {
                each_path(output, visit);
            }
        }
        PathArguments::None => {}
    }
}

fn is_public(visibility: &Visibility) -> bool {
    matches!(visibility, Visibility::Public(_))
}

fn has(attributes: &[Attribute], name: &str) -> bool {
    attributes.iter().any(|a| a.path().is_ident(name))
}

/// The text of `#[name = "text"]`.
fn text_of(attributes: &[Attribute], name: &str) -> Option<String> {
    let found = attributes.iter().find(|a| a.path().is_ident(name))?;
    match &found.meta {
        Meta::NameValue(pair) => match &pair.value {
            Expr::Lit(ExprLit {
                lit: Lit::Str(text),
                ..
            }) => Some(text.value()),
            _ => None,
        },
        _ => None,
    }
}

fn derives(attributes: &[Attribute], name: &str) -> bool {
    let lists = attributes.iter().filter(|a| a.path().is_ident("derive"));
    let mut paths = lists.flat_map(|a| {
        a.parse_args_with(Punctuated::<syn::Path, Token![,]>::parse_terminated)
            .expect("a derive list")
    });
    paths.any(|path| path.segments.last().is_some_and(|last| last.ident == name))
}

/// Whether the item is compiled for tests alone.
fn only_in_tests(attributes: &[Attribute]) -> bool {
    fn needs_test(condition: &Meta) -> bool {
        let nested = |list: &syn::MetaList| {
            list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
                .expect("a cfg list")
        };
        match condition {
            Meta::Path(path) => path.is_ident("test"),
            Meta::List(list) if list.path.is_ident("all") => nested(list).iter().any(needs_test),
            Meta::List(list) if list.path.is_ident("any") => nested(list).iter().all(needs_test),
            _ => false,
        }
    }
    let mut conditions = attributes.iter().filter(|a| a.path().is_ident("cfg"));
    conditions.any(|a| needs_test(&a.parse_args::<Meta>().expect("a cfg condition")))
}

fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent, _)| parent)
}

/// `path` without `.` and `..`.
fn normal(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "." | "" => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    parts.join("/")
}
