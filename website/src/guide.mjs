import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';

export const revision = execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8' }).trim();
export const version = readFileSync('../Cargo.toml', 'utf8').match(/^version = "([^"]+)"/m)?.[1];
if (!version || !/^[a-f0-9]{40}$/.test(revision)) throw Error('Missing preview identity');
export const repository = 'https://github.com/jscott3201/open-control-engine';
export const base = '/open-control-engine/';
export const origin = 'https://jscott3201.github.io';
export const source = `${repository}/blob/${revision}/`;
export const book = `${base}docs/`;
export const sequence = 'crates/leverage/oce-author/tests/fixtures/text/econ_enable.oce';
export const vectors = 'crates/leverage/oce-cli/tests/fixtures/inputs/verify/econ.vectors.json';
export const quickstart = 'crates/oce-api/examples/quickstart.rs';
// These are independent of the engine checkout.
export const upgradeFrom = '0.10.0';
export const libraryPin = {
  tag: 'v0.3.0',
  revision: '81ca32f440a6c071e13d487ef089b8a43b5e7ef3',
  content: 'oce:canon1:2c138913093068ab32184b8f2da806c632adebf2855f88b95882a13ebf6864f9',
};
export const sidebar = [
  { label: `Unreleased · ${revision.slice(0, 8)}`, items: [
    { label: 'Build from source', slug: 'start/install' },
    { label: 'Test an economizer', slug: 'start/sequence' },
    { label: 'Embed with Rust', slug: 'start/rust' },
  ] },
  { label: 'Explore', items: [
    { label: 'Find an oce-api method', slug: 'explore/api' },
    { label: 'Engine and host', slug: 'explore/design' },
    { label: 'Library and ontology', slug: 'explore/library' },
    { label: 'Preview scope', slug: 'explore/scope' },
  ] },
  { label: 'Engineering', items: [
    { label: 'Reference chapters', slug: 'reference' },
    { label: 'Design archive', slug: 'archive' },
  ] },
];
