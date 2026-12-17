import { edition } from './identity.mjs';
import { pinsFor } from './pins.mjs';
export const { revision, version, release, checkout, dependency, promotion } = edition;
export const repository = 'https://github.com/jscott3201/open-control-engine';
export const base = '/open-control-engine/';
export const origin = 'https://jscott3201.github.io';
export const source = `${repository}/blob/${revision}/`;
export const book = `${base}docs/`;
export const sequence = 'crates/leverage/oce-author/tests/fixtures/text/econ_enable.oce';
export const vectors = 'crates/leverage/oce-cli/tests/fixtures/inputs/verify/econ.vectors.json';
export const quickstart = 'crates/oce-api/examples/quickstart.rs';
export const { upgradeFrom, libraryPin } = pinsFor(version, promotion);
export const sidebar = [
  { label: `${release} · ${revision.slice(0, 8)}`, items: [
    { label: 'Build from source', slug: 'start/install' },
    { label: 'Test an economizer', slug: 'start/sequence' },
    { label: 'Edit and replay a sequence', slug: 'start/workflow' },
    { label: 'Embed with Rust', slug: 'start/rust' },
  ] },
  { label: 'User guides', items: [
    { label: 'Find an oce-api method', slug: 'explore/api' },
    { label: 'Engine and host', slug: 'explore/design' },
    { label: 'Library and ontology', slug: 'explore/library' },
    { label: 'Preview scope', slug: 'explore/scope' },
  ] },
  { label: 'Engineering and contribution', items: [
    { label: 'Reference chapters', slug: 'reference' },
    { label: 'Design archive', slug: 'archive' },
  ] },
];
