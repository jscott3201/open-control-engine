//! Positional array payloads owned by one resolve, not by the public DTO reader.
//!
//! Once expansion has finished, the graph stays in place. Before borrowing its nodes, move
//! multi-element array values into pages. The node keeps the list discriminant: declaration
//! scopes and enumeration checks reject lists by kind, not by content. Interface comparison
//! reads the actual payload here before any page is released. A singleton stays inline because
//! it may broadcast, including on a later listing with different dimensions.
//!
//! Positional caches use the element's page and offset, not its address. Only the node index
//! uses addresses: like `ArrayElementBudget`'s keys, they identify nodes in the stationary
//! graph and are never dereferenced.

use std::collections::HashMap;
use std::ptr;

use crate::document_groundings::PositionalRead;
use crate::dto::{CxfValue, Node};

const PAGE: usize = 1024;

#[derive(Default)]
pub(crate) struct ArrayLists(HashMap<*const Node, PositionalList>);

pub(crate) struct PositionalList {
    pub(crate) len: usize,
    pages: Vec<Page>,
    remaining: usize,
}

/// A cache slot's identity is its original position, independent of page release order.
#[derive(Default)]
struct Page {
    values: Vec<CxfValue>,
    reads: Vec<PositionalRead>,
}

impl Page {
    fn new(values: Vec<CxfValue>) -> Self {
        Self {
            values,
            reads: Vec::new(),
        }
    }
}

impl ArrayLists {
    pub(crate) fn take(nodes: &mut [Node]) -> Self {
        let mut lists = Self::default();
        for node in nodes {
            if node.is_array != Some(true) {
                continue;
            }
            let Some(CxfValue::List(values)) = node.value.as_deref_mut() else {
                continue;
            };
            let len = values.len();
            if len < 2 {
                continue;
            }
            let values = std::mem::take(values);
            let pages = if len <= PAGE {
                vec![Page::new(values)]
            } else {
                let mut pages = Vec::with_capacity(len.div_ceil(PAGE));
                let mut iter = values.into_iter();
                while iter.len() > 0 {
                    pages.push(Page::new(iter.by_ref().take(PAGE).collect()));
                }
                pages
            };
            lists.0.insert(
                ptr::from_ref(node),
                PositionalList {
                    len,
                    pages,
                    remaining: 0,
                },
            );
        }
        lists
    }

    /// Compare exactly as `CxfValue` did, including against an unmarked node's inline list.
    pub(crate) fn equal(&self, a: &Node, b: &Node) -> bool {
        match (a.value.as_deref(), b.value.as_deref()) {
            (Some(CxfValue::List(left)), Some(CxfValue::List(right))) => {
                let len = |node: &Node, inline: &[CxfValue]| {
                    self.0
                        .get(&ptr::from_ref(node))
                        .map_or(inline.len(), |list| list.len)
                };
                len(a, left) == len(b, right) && self.elements(a, left).eq(self.elements(b, right))
            }
            (left, right) => left == right,
        }
    }

    fn elements<'a>(
        &'a self,
        node: &Node,
        inline: &'a [CxfValue],
    ) -> impl Iterator<Item = &'a CxfValue> {
        inline.iter().chain(
            self.0
                .get(&ptr::from_ref(node))
                .into_iter()
                .flat_map(|list| list.pages.iter().flat_map(|p| &p.values)),
        )
    }

    /// Count actual leaf listings, not references on inactive or comparison-only routes.
    pub(crate) fn prepare<'a>(&mut self, nodes: impl Iterator<Item = &'a Node>) {
        if self.0.is_empty() {
            return;
        }
        for node in nodes {
            if let Some(list) = self.0.get_mut(&ptr::from_ref(node)) {
                list.remaining += 1;
            }
        }
        self.0.retain(|_, list| list.remaining != 0);
    }

    /// A refused listing still consumes its turn, but never reserves a budget here.
    pub(crate) fn listing(&mut self, node: &Node) -> Option<&mut PositionalList> {
        let list = self.0.get_mut(&ptr::from_ref(node))?;
        list.remaining -= 1;
        Some(list)
    }
}

impl PositionalList {
    /// Only after reservation and a length match. Another positional read would mint every
    /// element. If it cannot fit, keep only the length for budget and shape diagnostics.
    pub(crate) fn visit<E>(
        &mut self,
        repeat_capacity: usize,
        mut element: impl FnMut(&CxfValue, Option<&mut PositionalRead>) -> Result<(), E>,
    ) -> Result<(), E> {
        let release = self.remaining == 0 || self.len > repeat_capacity;
        // Own the final pass locally so an early string refusal also drops the unvisited tail.
        let mut final_pages;
        let pages = if release {
            final_pages = std::mem::take(&mut self.pages);
            &mut final_pages
        } else {
            &mut self.pages
        };
        for page in pages {
            for (i, value) in page.values.iter().enumerate() {
                // Simple literals are already their own result, with no names or fuel.
                let saved = if matches!(value, CxfValue::Expr(_) | CxfValue::Typed(_)) {
                    if !release && page.reads.is_empty() {
                        page.reads
                            .resize_with(page.values.len(), PositionalRead::default);
                    }
                    page.reads.get_mut(i)
                } else {
                    None
                };
                element(value, saved)?;
            }
            if release {
                *page = Page::default();
            }
        }
        Ok(())
    }

    /// Includes early returns before or partway through expansion.
    pub(crate) fn finish(&mut self) {
        if self.remaining == 0 {
            self.pages = Vec::new();
        }
    }
}

#[cfg(test)]
#[path = "array_lists_tests.rs"]
mod tests;
