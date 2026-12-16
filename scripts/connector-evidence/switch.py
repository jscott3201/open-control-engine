"""Modify only a disposable archive. RN/RNQ call the new agreement reader directly."""

import shutil
from pathlib import Path

proof = Path("_proof/829")
assert not Path(".git").exists() and not (proof / "pristine").exists()


def edit(name, a, b):
    path = Path("crates") / name
    copy = proof / "pristine" / name
    if not copy.exists():
        copy.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(path, copy)
    s = path.read_text()
    assert s.count(a) == 1, (name, a)
    path.write_text(s.replace(a, b))


mode = 'std::env::var("OCE_MATRIX").unwrap()'
c = "oce-cxf/src/"
v = "oce-validate/src/"
edit(
    c + "expand.rs",
    "if diags.is_empty() {\n        quantity_kind::read",
    f"if diags.is_empty() && {mode}.contains('Q') {{\n        quantity_kind::read",
)
edit(
    c + "resolve/mod.rs",
    "mod nested_boundaries;",
    "mod nested_boundaries;\nmod release_agreement;",
)
edit(
    c + "resolve/mod.rs",
    "    signal_sources::attach(",
    f'    if {mode} != "B" {{ signal_sources::attach(',
)
edit(
    c + "resolve/mod.rs",
    "        &boundary_types,\n        &mut diags,\n    );\n    //",
    "        &boundary_types,\n        &mut diags,\n    ); }\n    //",
)
edit(
    c + "resolve/release_agreement.rs",
    "iri: Arc::from(end.iri),",
    "iri: Arc::from(end.iri), root: None, declarations: Vec::new(),",
)
edit(
    c + "resolve/nested_boundaries.rs",
    "    let mut erased =",
    f"""    if !{mode}.contains("RN") {{
        return super::release_agreement::check(doc,by_id,specialization,boundary,canonical,diags);
    }}
    let mut erased =""",
)
edit(
    v + "rules/mod.rs",
    "mod unify;",
    "mod unify;\npub(crate) mod release_bounds;\npub(crate) mod release_unify;\nuse release_bounds::check_propagated_cluster;",
)
edit(
    v + "lib.rs",
    "    if diags.is_empty() {\n        rules::unify_clusters(model, &mut diags);",
    f"""    let mode={mode};
        if !mode.contains('R') && !mode.contains('N') {{
            rules::release_bounds::check_crossed_bounds(model,&mut diags);
            if diags.is_empty() {{rules::release_unify::unify_clusters(model,&mut diags);}}
            return finish(model,diags);
        }}
    if diags.is_empty() {{
        rules::unify_clusters(model, &mut diags);""",
)
file = v + "rules/components.rs"
edit(
    file,
    "    let mut shared =",
    f"    let root={mode}.contains('R');\n    let mut shared =",
)
edit(
    file,
    "            links.push((i, j));\n        }\n    }\n    let mut minted",
    "            if root {links.push((i, j));}\n        }\n    }\n    let mut minted",
)
edit(
    file,
    "                links.push((i, j));\n                if let Some(iri)",
    "                if root {links.push((i, j));}\n                if let Some(iri)",
)
edit(
    file,
    "boundary.get(e.iri.as_ref()) {\n                group.push(i);",
    "boundary.get(e.iri.as_ref()) {\n                if root || i>=ni { group.push(i); }",
)
