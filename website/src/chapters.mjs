import { promotion } from './guide.mjs';

// Publication order is also the reading order of the printable reference.
const current = [
  'README', 'status-and-roadmap', 'product-contract', 'complete-frame-contract',
  'state-compatibility', 'compiled-schedule-blob', 'replay-record', 'authority-claims',
  'facade-contracts', 'architecture', 'execution-profile', 'verification-evidence',
  'strict-bit-evidence', 'cdl-coverage', 'cxf-round-trip', 'cxf-composite-subset',
  'host-responsibilities', 'ci-and-the-gate', 'benchmarks',
];
const archive = [
  'port-names', 'compiled-schedule-blob', 'authoring-layer', 'check', 'replay',
  'commissioning', 'funnel-window-time', 'diff', 'content-id', 'importer',
  'conditional-instances', 'vocabulary', 'vectors', 'conformance-kit',
  'vector-work-budget', 'vector-document-reuse', 'unit-spellings', 'reset-timing',
  'pulse-event-inputs', 'same-composite-relations', 'sample-trigger-negative-start',
  'stage-settled-state', 'restored-clock', 'stage-clock-policy', 'dwell-expiry-tolerance',
  'periodic-sample-index', 'runtime-warnings', 'registry-index', 'internal-nonfinite',
];
export const drafts = (promotion ? ['aligned-grid-steps', 'trend-gaps'] : [
  'aligned-grid-steps', 'brick-binding', 'connector-propagation', 'documentation-release',
  'explicit-quantity-evidence',
  'io-inventory', 'observation', 'semantic-records', 'state-verification', 'trend-gaps',
  'vocabulary-curation',
]).map(name => `docs/design/${name}.md`);

// Titles come from the canonical first heading, including inline code.
export const chapters = [
  ...current.map(name => ({ name, historical: false })),
  ...archive.map(name => ({ name: `design/${name}`, historical: true })),
].map(({ name, historical }) => ({
  file: `docs/${name}.md`,
  path: `docs/${name === 'README' ? 'index' : name}.html`,
  historical,
}));
export const assets = [
  'docs/authority-claims.json', 'docs/diagrams/architecture-seam.svg', 'docs/diagrams/pipeline.svg',
  ...['results.txt', 'simulate.py', 'om/InitPulse.mo', 'om/InitPulse_res.csv',
    'om/PulseReview.mo', 'om/PulseReview.Pilot_res.csv', 'om/PulseSemantics.mo',
    'om/PulseSemantics.Pilot_res.csv', 'om/SampleSemantics.mo',
    'om/SampleSemantics.Pilot_res.csv', 'om/fires.py', 'om/results.txt', 'om/run.sh',
  ].map(name => `docs/design/pulse-event-inputs/${name}`),
];
