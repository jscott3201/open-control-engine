export const tag = 'v0.11.0';
export const repository = 'https://github.com/jscott3201/open-control-engine';
export const base = '/open-control-engine/';
export const origin = 'https://jscott3201.github.io';
export const source = `${repository}/blob/${tag}/`;
export const book = `${origin}${base}docs/`;
export const sequence = 'crates/leverage/oce-author/tests/fixtures/text/econ_enable.oce';
export const vectors = 'crates/leverage/oce-cli/tests/fixtures/inputs/verify/econ.vectors.json';
export const quickstart = 'crates/oce-api/examples/quickstart.rs';
export const sidebar = [
  { label: `Start · ${tag}`, items: [
    { label: 'Build from source', slug: 'start/install' },
    { label: 'Test an economizer', slug: 'start/sequence' },
    { label: 'Embed with Rust', slug: 'start/rust' },
  ] },
  { label: 'Explore', items: [
    { label: 'Find an oce-api method', slug: 'explore/api' },
    { label: 'Engine and host', slug: 'explore/design' },
    { label: 'Library and ontology', slug: 'explore/library' },
    { label: 'Release scope', slug: 'explore/scope' },
  ] },
];
