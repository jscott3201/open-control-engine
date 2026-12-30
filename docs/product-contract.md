# Executable CXF and HostTick product contract

Document revision: 46
Grounding SHA: 85e9507045aa003e022ecd227c268345476510b2

This is the aggregate product boundary and requirement-to-evidence map for the work toward a
stable embeddable kernel. It records current observations, host obligations, and future acceptance
outcomes separately. **It does not declare a published stable product or change runtime behavior.**
The document revision is not a runtime profile, catalog, snapshot, execution ABI, wire, or release
identity. HostTick v1 remains the fixed existing profile, not a new selectable API.
The grounding SHA is the repository commit that revision 37 was written against. Revisions 38 to 46
left it unchanged.

## Authority and owners

Domain authorities retain their scope; this aggregate does not supersede them:

| Owner role | Delegated authority |
| --- | --- |
| Contract maintainers | This document's revision, traceability and acceptance boundaries; affected domain owners decide semantics. |
| Facade maintainers | [Frame-only facade](#frame-only-facade), the facade rustdoc, the [compile-time signature guards](../crates/oce-api/src/guards.rs) and the [identity glossary](facade-contracts.md#identity-glossary). No enumerated surface baseline exists before 1.0. |
| Release maintainers | [Publication rules](ci-and-the-gate.md#publishing), enforced from each crate manifest by the [package validator](ci-and-the-gate.md#the-package-validator), including that oce-api declares no features. |
| CXF maintainers | [Composite subset](cxf-composite-subset.md#active-nodes) and [round-trip contract](cxf-round-trip.md#the-rt-2-contract). |
| Execution maintainers | [Execution profile](execution-profile.md#hosttick-v1), [complete-frame contract](complete-frame-contract.md#status-and-authority), load/execute/state implementation and focused tests below. |
| Block semantics maintainers | Local block behavior and bounded [conformance boundary](execution-profile.md#conformance-boundary); upstream provenance is a separate evidence question. |
| Host integrator | [Host responsibilities](host-responsibilities.md); qualification of the actual consuming application, adapter and equipment. |

These are accountable roles, not claims of named-person assignments. Conflicts go to the affected
domain owner with source/test evidence before a revision is accepted. Existing goldens, guards
and the [authority index](authority-claims.md) retain their separate checks. This is not a
signature baseline or generated authority projection.

## Reading the requirements

The single table below is the normative grammar. Each physical row has the eight displayed cells,
one immutable `PC-` number, one uppercase obligation keyword in the Requirement cell, a named actor
and owner, a nonempty limitation, grounding links, and either named test links or one future-outcome
assignment. IDs are allocated in ascending order without reuse; withdrawn obligations remain
visible pending an explicit revision rather than disappearing silently.

- **CURRENT**: observed behavior or present claim boundary, not a published stability promise.
  PC-031 is accepted normative contract/evidence delivery, not a runtime frame implementation.
- **HOST-OBLIGATION**: required host policy now. Engine boundary tests show why responsibility is
  outside the engine; they do **not** prove that any host complies.
- **FUTURE**: acceptance outcome only, explicitly **not implemented by this contract**. Existing
  partial mechanisms are not evidence that the complete future contract is available.

Grounding links identify source or delegated policy. A fragment on a link into a source file is
the name of one item in it, never a line number, so edits above or below the item
preserve the link. The name has to match exactly one declaration, found lexically after comments and
string literals are blanked (Rust macro_rules bodies and shell here-documents too): a Rust fn,
struct, enum, union, trait, module, type alias, const, static or macro_rules macro; a Python def
or class anywhere or a module-level name; a shell function written `name()`, `function name` or
`function name()`, with its body on the same line or the next; or a column-0 shell variable
assignment. A link without a fragment cites the whole file. `test` links name an existing test
declaration and their fragment is that test's name, so a renamed, deleted or moved test, or one
left only in a comment or string, fails the check. The test is located lexically: in Rust a
`test` attribute among the attributes, doc comments and comments directly above an argumentless
fn of that name; in Python an undecorated method taking only self, directly in an undecorated
module-level class. Whether the test runs is not checked: an ignored or cfg-gated Rust test, or
one inside a cfg-gated module, passes the locator. The PC-037 test
native_linux_matrix_is_complete_and_exact is ignored by design and runs in the strict-bit fan-in.
`future` links name a later work item and point to its
clone-visible outcome here. Multiple test links use semicolons. Limitations are part of each row,
not optional caveats. All product obligations are indexed in this table; linked domain contracts
define their detail without changing the current/future acceptance boundary.

## Requirements

| ID | Status | Actor | Owner | Requirement | Limitation | Grounding | Evidence |
| --- | --- | --- | --- | --- | --- | --- | --- |
| PC-001 | CURRENT | Contract maintainer | Contract maintainers | MUST retain immutable requirement IDs and record a document revision, affected-owner approval, evidence assessment and review of how consumers adapt to normative changes; promotion from FUTURE requires implementation acceptance. | Traceability tests check structure only; human approval and semantic relevance are not mechanically proven. Editorial-only changes still receive a change record. | [Change record](#change-record) | test [test_report_is_an_independent_byte_golden](../scripts/product_contract/test_check.py#test_report_is_an_independent_byte_golden) |
| PC-002 | CURRENT | Product claimant | Release maintainers | MUST keep oce-api the host facade, refuse retired facade names at compile time, and keep every workspace crate either private or registry-ready with no private crate in a publishable closure. | Nothing is published; pre-1.0 makes no SemVer promise. No support role beyond the facade is enforced: which other crates a host may depend on is a review decision, not a checked classification. | [Packages](ci-and-the-gate.md#the-package-validator); [Facade](#frame-only-facade); [CXF ingest](../crates/oce-api/src/engine.rs#load_cxf) | test [test_publish_and_private_sets_follow_the_manifests](../scripts/package_policy/test_validate.py#test_publish_and_private_sets_follow_the_manifests); [test_manifest_publish_flag_flip_moves_the_member](../scripts/package_policy/test_validate.py#test_manifest_publish_flag_flip_moves_the_member); [valid_minimal_loop_loads_clean](../crates/oce-api/tests/conformance.rs#valid_minimal_loop_loads_clean); [test_reintroduced_symbol_cannot_pass_by_compiling](../scripts/facade_contract/test_check.py#test_reintroduced_symbol_cannot_pass_by_compiling) |
| PC-003 | CURRENT | Product claimant | CXF maintainers | MUST constrain executable CXF claims to the closed, bounded, already-specialized graph profile, including the documented bounded composite lowering. | Not general Modelica flattening, source recovery, every CXF construct, or promotion of every accepted syntax to stable support. Semantic and traversal bounds do not bound serialized bytes. | [Load pipeline](../crates/oce-api/src/engine.rs#load_cxf); [Subset](cxf-composite-subset.md#active-nodes); [Removed-loader controls](../scripts/facade_contract/check.py#CASES) | test [composite_nesting_accepts_the_limit_and_rejects_one_past](../crates/oce-cxf/tests/ingest_totality.rs#composite_nesting_accepts_the_limit_and_rejects_one_past); [boundary_hops_accept_the_limit_and_reject_the_attempted_next_hop](../crates/oce-cxf/tests/ingest_totality.rs#boundary_hops_accept_the_limit_and_reject_the_attempted_next_hop); [test_reintroduced_symbol_cannot_pass_by_compiling](../scripts/facade_contract/test_check.py#test_reintroduced_symbol_cannot_pass_by_compiling) |
| PC-004 | HOST-OBLIGATION | Host | Host integrator | MUST cap serialized CXF transport/buffering and apply isolation appropriate to the trust boundary, outside any process actively commanding equipment for untrusted programs. | Facade admission defaults to 8 MiB and can only be configured at or below that maximum; a byte cap does not bound memory, CPU, expansion or qualify a host. The low-level parser is not the bounded facade. | [Admission maximum](../crates/oce-api/src/admission.rs#MAX_CXF_BYTES); [Stricter-only configuration](../crates/oce-api/src/admission.rs#set_cxf_byte_limit); [Untrusted input](host-responsibilities.md#treat-untrusted-cxf-as-untrusted-input) | test [inclusive_default_and_stricter_boundaries_preserve_legacy_acceptance](../crates/oce-api/tests/cxf_admission.rs#inclusive_default_and_stricter_boundaries_preserve_legacy_acceptance) |
| PC-005 | CURRENT | Product claimant | Execution maintainers | MUST preserve the complete in-memory executable/run image on ordinary failed load, and leave no external effect: load calls no storage port. | Persisting the returned LoadedModel is a separate host operation whose ordering, transaction and compensation the host owns. Panic, process death, allocation failure and concurrent host effects are excluded. Semantics currently has no returned refusal path. | [Build and commit](../crates/oce-api/src/engine.rs); [No external effect](host-responsibilities.md#load-replacement-leaves-no-external-effect) | test [load_refusals_preserve_fresh_advanced_and_dirty_run_images](../crates/oce-api/src/tests/reload_tests.rs#load_refusals_preserve_fresh_advanced_and_dirty_run_images); [private_build_tail_refusals_preserve_the_run_image](../crates/oce-api/src/tests/reload_tests.rs#private_build_tail_refusals_preserve_the_run_image) |
| PC-006 | CURRENT | Engine | Execution maintainers | MUST use finite nondecreasing model seconds and perform, per successful HostTick call, one advance over the interval since the last accepted frame, then one emit pass, one stateful update pass and one commit pass; the first call and a call at an equal timestamp perform the last three. | Loaded-block time representability checks also apply. Every continuous class advances from the input it held and commits the frame's own. Pre emits entry memory then latches current input; no Modelica fixed-point iteration or convergence test. | [Profile](execution-profile.md#hosttick-v1); [Preflight](../crates/oce-api/src/frame.rs); [Frame driver](../crates/oce-graph/src/frame.rs); [Evaluator](../crates/oce-graph/src/tick.rs#eval_tick) | test [each_pass_runs_over_the_whole_schedule_before_the_next](../crates/oce-graph/src/tests/frame_driver/pass_order.rs#each_pass_runs_over_the_whole_schedule_before_the_next); [a_repeated_time_changes_only_the_held_words_in_either_mode](../crates/oce-graph/src/tests/checked_held_inputs.rs#a_repeated_time_changes_only_the_held_words_in_either_mode); [parameter_seed_is_first_call_output_and_equal_time_calls_advance_memory](../crates/oce-api/src/tests/pre_execution_profile_tests.rs#parameter_seed_is_first_call_output_and_equal_time_calls_advance_memory); [nonconvergent_boolean_feedback_is_accepted_and_advances_per_call](../crates/oce-api/src/tests/pre_execution_profile_tests.rs#nonconvergent_boolean_feedback_is_accepted_and_advances_per_call) |
| PC-007 | CURRENT | Engine | Execution maintainers | MUST require every executable boundary input exactly once in a complete typed frame instead of sparse input staging. | Quality, freshness and plausibility remain host policy; the point inventory is not the executable input schema. | [Preparation](../crates/oce-api/src/frame.rs); [Host frame loop](complete-frame-contract.md#host-frame-loop) | test [incomplete_observations_never_stage_prefixes_or_reuse_prior_values](../crates/oce-api/tests/frame_refusals.rs#incomplete_observations_never_stage_prefixes_or_reuse_prior_values) |
| PC-008 | CURRENT | Engine | Execution maintainers | MUST refuse missing determinants without implicit prior-value, type-seed or stored-sample substitution. | Explicit host substitutions are not qualified by the engine. An executable with no inputs admits an empty frame. | [Determinants](complete-frame-contract.md#determinants-and-executable-boundary) | test [a_missing_determinant_refuses_and_never_reuses_a_prior_value](../crates/oce-api/tests/frame_purity.rs#a_missing_determinant_refuses_and_never_reuses_a_prior_value) |
| PC-009 | CURRENT | Engine | Execution maintainers | MUST preserve the complete execution image and fresh durable-restore window on preparation refusal, including any valid candidate prefix. | Ordinary returned refusal only; panic, allocation failure and host effects are excluded. | [Preparation](../crates/oce-api/src/frame.rs) | test [every_refusal_preserves_fresh_and_advanced_stateful_images](../crates/oce-api/tests/prepare_frame_preservation.rs#every_refusal_preserves_fresh_and_advanced_stateful_images) |
| PC-010 | CURRENT | Engine | Execution maintainers | MUST prevalidate the whole complete submission before staging or evaluating it. | Host trace collection and cadence are separate; there is no built-in simulation restart or input callback. | [Refusal matrix](complete-frame-contract.md#prevalidation-and-refusal-matrix) | test [incomplete_observations_never_stage_prefixes_or_reuse_prior_values](../crates/oce-api/tests/frame_refusals.rs#incomplete_observations_never_stage_prefixes_or_reuse_prior_values) |
| PC-011 | CURRENT | Engine | Execution maintainers | MUST continue current execution state across successive accepted frames without an implicit horizon restart. | A fresh load, `RunSeed::fresh_engine`, dirty resume or explicit compatible checkpoint restore has its own lifecycle semantics. | [Execution](../crates/oce-api/src/frame.rs) | test [sampled_delay_matches_hand_recurrence_and_retained_frames_survive_lifecycle_changes](../crates/oce-api/tests/execute_frame.rs#sampled_delay_matches_hand_recurrence_and_retained_frames_survive_lifecycle_changes) |
| PC-012 | CURRENT | Product claimant | Execution maintainers | MUST distinguish per-frame refusal atomicity from a whole host-loop transaction: earlier accepted frames remain committed when a later candidate refuses. | There is no whole-horizon rollback or engine-owned trace on error. | [Outcome](complete-frame-contract.md#accepted-transition-and-immutable-outcome) | test [context_readiness_and_time_refusals_preserve_public_images](../crates/oce-api/tests/execute_frame_preservation.rs#context_readiness_and_time_refusals_preserve_public_images) |
| PC-013 | CURRENT | Engine | Execution maintainers | MUST refuse invalid first submissions without clearing the prior clock, reseeding words or staging a prefix. | Execution consults no storage port, so there is no first-frame storage failure after restart. | [Execution](../crates/oce-api/src/frame.rs) | test [every_refusal_preserves_fresh_and_advanced_stateful_images](../crates/oce-api/tests/prepare_frame_preservation.rs#every_refusal_preserves_fresh_and_advanced_stateful_images) |
| PC-014 | CURRENT | Engine | Execution maintainers | MUST execute frames without storage reads, writes, write helpers or post-write failure behavior. | Realtime and storage orchestration are deferred; a completed frame proves computation, not persistence or actuation. The facade has no storage dependency at all, so load performs no storage validation either. | [Execution](../crates/oce-api/src/frame.rs); [Host delivery](host-responsibilities.md#native-complete-frames-and-the-host-delivery-boundary); [Facade storage isolation, no-DB pass 4](../.github/scripts/check-default-no-db.sh#FACADE_STORAGE); [Pass 4 edge check](../.github/scripts/check-default-no-db.sh#check_facade_storage_edges) | test [complete_corpus_frames_are_a_function_of_the_bytes_and_the_frames_alone](../crates/oce-api/tests/frame_purity.rs#complete_corpus_frames_are_a_function_of_the_bytes_and_the_frames_alone); [the_facade_manifest_declares_no_storage_dependency](../crates/oce-api/tests/frame_purity.rs#the_facade_manifest_declares_no_storage_dependency); [no_storage_crate_is_reachable_from_the_facade_in_the_locked_graph](../crates/oce-api/tests/frame_purity.rs#no_storage_crate_is_reachable_from_the_facade_in_the_locked_graph); [no_facade_source_names_a_storage_crate_symbol](../crates/oce-api/tests/frame_purity.rs#no_facade_source_names_a_storage_crate_symbol) |
| PC-015 | CURRENT | Engine | Execution maintainers | MUST interpret halt as parameter-edit permission and dirty resume as block/run re-seeding, not equipment stop or live tuning. | Halt alone does not prevent execution. Resume does not recompute schedule, resolved-model projection or authored model identity; no transactional resume guarantee. Pending edits refuse state capture/restore. | [Halt](../crates/oce-api/src/params.rs#halt); [Parameter edit](../crates/oce-api/src/params.rs#set_param); [Several parameter edits](../crates/oce-api/src/params/change_list.rs#set_params); [Resume](../crates/oce-api/src/params.rs#resume); [Capture preconditions](../crates/oce-api/src/state.rs#capture_preconditions); [Restore preconditions](../crates/oce-api/src/state.rs#restore_preconditions) | test [param_lifecycle_halt_set_resume_refolds](../crates/oce-api/src/tests/frozen_surface.rs#param_lifecycle_halt_set_resume_refolds); [pending_parameter_edits_take_precedence_over_restore_readiness](../crates/oce-api/src/tests/state_tests.rs#pending_parameter_edits_take_precedence_over_restore_readiness) |
| PC-016 | CURRENT | Engine | Facade maintainers | MUST preserve completed-stage diagnostics through contextual load errors: diagnostics exposes terminal diagnostics and all_diagnostics prepends available prior diagnostics. | Empty terminal diagnostics does not mean success; severity is not list position. Message text is not a newly frozen schema. | [Diagnostic accessors](../crates/oce-api/src/error.rs) | test [resolver_warning_survives_a_later_build_failure](../crates/oce-api/src/tests/diagnostics_access.rs#resolver_warning_survives_a_later_build_failure) |
| PC-017 | CURRENT | Product claimant | Facade maintainers | MUST describe AssertLevel as Warning-only with Default equal to Warning and retain ordered warnings with class, executable-local block index, stable cause, exact message and time on every completed frame. | No escalation or interlock. The emitting frame resolves its own optional authored IRI. Indices are local to one executable and may change on recompile. Vector verification matches class and cause, optionally exact authored IRI and message; it never selects by index. | [Vector pairing and receipts](design/runtime-warnings.md#consumers-schemas-and-identities); [Severity and collector](../crates/oce-api/src/observations.rs) | test [crossing_selectors_and_duplicate_emissions_agree_with_exhaustive_assignments](../crates/leverage/oce-verify/src/pairing_tests.rs#crossing_selectors_and_duplicate_emissions_agree_with_exhaustive_assignments); [default_severity_is_warning_not_an_unemitted_failure](../crates/oce-api/tests/frame_assertions.rs#default_severity_is_warning_not_an_unemitted_failure); [boolean_assertions_repeat_warning_records_and_continue_bit_exactly](../crates/oce-api/tests/frame_assertions.rs#boolean_assertions_repeat_warning_records_and_continue_bit_exactly) |
| PC-018 | CURRENT | Product claimant | CXF maintainers | MUST mint one canonical content id over the loaded graph (SHA-256, `oce:canon1:`) only through `Engine::content_id`, invariant under re-serialization, reordering and instance namespace and moved by any parameter bit, name, wiring, class or boundary I/O change independently of export success. | Losing a captured endpoint returns `io-identity-loss` without bytes or a report. On success, `ExportReport::complete` distinguishes partial exports of provenance-free flat graphs. The id remains defined after export refusal but refuses while parameter edits are pending. Equal ids promise equal outputs, per-block state and refusals for one engine build, not byte-identical blobs, point inventories or interchangeable snapshots; internal connector IRIs and attributes, `SemanticPoint` records and authored order are outside it. Not a signature or build identity; a class signature change in a new build moves it. Survivor-cone export is not source recovery. | [Design](design/content-id.md); [Round trip](cxf-round-trip.md#export-completeness-and-the-canonical-content-id); [Canonical id](../crates/oce-api/src/content_id/mod.rs#content_id); [Completeness](../crates/oce-api/src/export.rs#complete) | test [identity_loss_refuses_export_while_the_content_id_stays_defined](../crates/oce-api/tests/export_cxf.rs#identity_loss_refuses_export_while_the_content_id_stays_defined); [content_id_tracks_applied_parameter_edits_while_model_id_stays_authored](../crates/oce-api/tests/export_cxf.rs#content_id_tracks_applied_parameter_edits_while_model_id_stays_authored); [content_id_is_independent_of_authored_graph_order](../crates/oce-api/tests/export_cxf.rs#content_id_is_independent_of_authored_graph_order); [every_order_spelling_and_namespace_rewrite_keeps_the_id_of_the_cooling_only_controller](../crates/oce-api/tests/content_id_permutations.rs#every_order_spelling_and_namespace_rewrite_keeps_the_id_of_the_cooling_only_controller); [every_order_spelling_and_namespace_rewrite_keeps_the_id_of_the_relief_fan_group](../crates/oce-api/tests/content_id_permutations.rs#every_order_spelling_and_namespace_rewrite_keeps_the_id_of_the_relief_fan_group); [every_order_spelling_and_namespace_rewrite_keeps_the_id_of_every_smaller_multizone_document](../crates/oce-api/tests/content_id_permutations.rs#every_order_spelling_and_namespace_rewrite_keeps_the_id_of_every_smaller_multizone_document); [every_order_spelling_and_namespace_rewrite_keeps_the_id_of_smaller_non_multizone_documents](../crates/oce-api/tests/content_id_permutations.rs#every_order_spelling_and_namespace_rewrite_keeps_the_id_of_smaller_non_multizone_documents); [every_name_wiring_class_and_boundary_change_moves_the_id_of_the_cooling_only_controller](../crates/oce-api/tests/content_id_changes.rs#every_name_wiring_class_and_boundary_change_moves_the_id_of_the_cooling_only_controller); [every_name_wiring_class_and_boundary_change_moves_the_id_of_the_relief_fan_group](../crates/oce-api/tests/content_id_changes.rs#every_name_wiring_class_and_boundary_change_moves_the_id_of_the_relief_fan_group); [every_name_wiring_class_and_boundary_change_moves_the_id_of_every_smaller_multizone_document](../crates/oce-api/tests/content_id_changes.rs#every_name_wiring_class_and_boundary_change_moves_the_id_of_every_smaller_multizone_document); [every_name_wiring_class_and_boundary_change_moves_the_id_of_smaller_non_multizone_documents](../crates/oce-api/tests/content_id_changes.rs#every_name_wiring_class_and_boundary_change_moves_the_id_of_smaller_non_multizone_documents); [equal_ids_run_the_frame_corpus_to_identical_outputs_state_and_refusals](../crates/oce-api/src/tests/word_checks/content_id_behaviour.rs#equal_ids_run_the_frame_corpus_to_identical_outputs_state_and_refusals) |
| PC-019 | CURRENT | Engine | Execution maintainers | MUST validate compatible process-local checkpoint restore before committing values, words and clock, permitting rewind without evaluating or calling a storage port. | Pending edits and invalid state refuse. Process-local rewind has no durable format or host authority. | [Checkpoint and prepare/commit](../crates/oce-api/src/state.rs); [State contract](state-compatibility.md#capture-parse-and-restore) | test [checkpoint_refusal_is_bit_atomic](../crates/oce-api/src/tests/state_tests.rs#checkpoint_refusal_is_bit_atomic); [every_manifest_field_refuses_deterministically_without_mutating_the_engine](../crates/oce-api/src/tests/state_manifest_refusal_tests.rs#every_manifest_field_refuses_deterministically_without_mutating_the_engine) |
| PC-020 | CURRENT | Engine | Execution maintainers | MUST limit durable restore to a successfully loaded compatible target before a mutation boundary, validate before commit and restore continuation without evaluation or storage calls. | A fresh load or `RunSeed::fresh_engine` opens the startup window. Startup-only differs from checkpoint rewind. Pending edits refuse first; snapshot bytes omit host epoch, backend history and equipment authority. Equal restored time is another HostTick transition. | [Durable restore and prepare/commit](../crates/oce-api/src/state.rs); [State contract](state-compatibility.md#capture-parse-and-restore) | test [mutation_boundaries_close_the_durable_restore_window](../crates/oce-api/src/tests/state_tests.rs#mutation_boundaries_close_the_durable_restore_window); [snapshot_restores_next_pre_output_at_same_timestamp](../crates/oce-api/src/tests/pre_execution_profile_tests.rs#snapshot_restores_next_pre_output_at_same_timestamp); [fresh_child_can_continue_a_siblings_durable_snapshot](../crates/oce-api/src/run_seed_tests.rs#fresh_child_can_continue_a_siblings_durable_snapshot) |
| PC-021 | CURRENT | Product claimant | Facade maintainers | MUST distinguish authored/source model, canonical content, executable, exported-document, catalog, IO schema, build, execution profile, generation and state-revision identity roles. | The manifest checks executable compatibility, not build/generation authentication. Diagnostic model id is not the compatibility key, and the canonical content id (the loaded graph by name) is neither the authored model id, executable compatibility, the export bytes nor a build identity. Facade descriptors version bounded metadata separately; the authenticated host envelope is a precondition, not an OCE build token. | [Manifest and compatibility](../crates/oce-api/src/state.rs); [Identity glossary](facade-contracts.md#identity-glossary); [State authority](state-compatibility.md#authority-and-scope) | test [diagnostic_model_identity_is_not_an_execution_compatibility_key](../crates/oce-api/src/tests/state_tests.rs#diagnostic_model_identity_is_not_an_execution_compatibility_key); [content_id_tracks_applied_parameter_edits_while_model_id_stays_authored](../crates/oce-api/tests/export_cxf.rs#content_id_tracks_applied_parameter_edits_while_model_id_stays_authored) |
| PC-022 | CURRENT | Product claimant | Block semantics maintainers | MUST NOT claim upstream equivalence for the local two-input TrueHoldWithReset behavior. | Its u/clr test proves local names and clear behavior only. Upstream-equivalent existence and provenance remain unresolved, not proven absent; no catalog identity or behavior changes here. | [Local implementation](../crates/oce-blocks/src/logical_timing.rs#TrueHoldWithReset) | test [true_hold_with_reset_names_match_its_behaviour](../crates/oce-blocks/src/port_names_tests.rs#true_hold_with_reset_names_match_its_behaviour) |
| PC-023 | CURRENT | Product claimant | Block semantics maintainers | MUST NOT extrapolate fixture/profile evidence into arbitrary G36 support, Modelica event equivalence, blanket numerical exactness or universal panic freedom. | Pre is excluded from expected-green Modelica same-time differential claims; no concurrency, cancellation, deadlock or adapter-panic guarantee is added. | [Conformance boundary](execution-profile.md#conformance-boundary); [Evidence context](#evidence-context) | test [nonconvergent_boolean_feedback_is_accepted_and_advances_per_call](../crates/oce-api/src/tests/pre_execution_profile_tests.rs#nonconvergent_boolean_feedback_is_accepted_and_advances_per_call) |
| PC-024 | HOST-OBLIGATION | Host | Host integrator | MUST qualify input quality, freshness, missing-data reaction and plausibility before or instead of execution. | Complete typed values do not establish sensor validity, simultaneous sampling or actual host compliance. | [Host policy](host-responsibilities.md#the-engine-implements-no-fail-safe-policy-of-its-own) | test [a_missing_determinant_refuses_and_never_reuses_a_prior_value](../crates/oce-api/tests/frame_purity.rs#a_missing_determinant_refuses_and_never_reuses_a_prior_value) |
| PC-025 | HOST-OBLIGATION | Host | Host integrator | MUST implement NO_EVAL by not executing the engine and separately own safe-state outputs, equipment interlocks and actuation. | NO_EVAL is neither halt nor a fabricated zero frame. Engine tests do not qualify equipment protection or prove command delivery; a halted engine can still execute. | [Lifecycle boundary](host-responsibilities.md#lifecycle-names-are-not-equipment-controls); [Halt](../crates/oce-api/src/params.rs#halt) | test [param_lifecycle_halt_set_resume_refolds](../crates/oce-api/src/tests/frozen_surface.rs#param_lifecycle_halt_set_resume_refolds) |
| PC-026 | HOST-OBLIGATION | Host | Host integrator | MUST own scheduling, model-time cadence, wall-clock mapping and external delivery-failure handling. | No scheduler, deadline, cancellation or equipment-stop guarantee; equal-time resubmission advances again. Boundary tests do not prove host policy. | [Host time](host-responsibilities.md#time-is-host-supplied) | test [equal_time_feedback_advances_once_and_refusal_consumes_no_position](../crates/oce-api/tests/execute_frame.rs#equal_time_feedback_advances_once_and_refusal_consumes_no_position) |
| PC-027 | HOST-OBLIGATION | Host | Host integrator | MUST authenticate an envelope binding exact snapshot bytes to approved build/deployment qualification, freshness and generation before from_bytes, refusing incompatible host combinations, and own persistence, authorization, wall-clock mapping, external point/history state and restored actuator fencing. | OCE carries no build token. Integrity and executable compatibility are not authenticity or permission to command. The storage port is not the engine-byte channel; boundary tests do not qualify a host. | [Host state duties](host-responsibilities.md#persist-engine-state-outside-the-engine); [State authority](state-compatibility.md#authority-and-scope) | test [absent_or_unauthenticated_envelopes_never_reach_the_decoder](../crates/oce-api/tests/release_fallback.rs#absent_or_unauthenticated_envelopes_never_reach_the_decoder) |
| PC-028 | CURRENT | Facade delivery | Facade maintainers | MUST remove or quarantine deferred and panic-only supported surfaces with coordinated compatibility evidence. | Selected facade names are removed; private quarantines and package boundaries are unchanged. Compiler controls and bounded source inspection are not downstream acceptance or universal panic freedom; exact-candidate consumer qualification remains separate. | [Fulfilled contraction](#fulfilled-facade-contraction); [Compiler controls](../scripts/facade_contract/check.py); [Package validator](ci-and-the-gate.md#the-package-validator) | test [test_reintroduced_symbol_cannot_pass_by_compiling](../scripts/facade_contract/test_check.py#test_reintroduced_symbol_cannot_pass_by_compiling); [io_inventory_is_built_from_connectors](../crates/oce-api/src/tests/frozen_surface.rs#io_inventory_is_built_from_connectors); [unrequested_list_is_empty_without_engine_mutation](../crates/oce-api/tests/device_filtered_inventory.rs#unrequested_list_is_empty_without_engine_mutation) |
| PC-029 | CURRENT | Facade delivery | Facade maintainers | MUST expose versioned facade catalog, diagnostics, IO, values, parameters, assertions and execution-profile contracts with compatibility tests. | Additive typed metadata and immutable producer receipts; opaque subjects, Warning-only runtime, no generic value codec, build stamp, admission bounds, rollback or new snapshot/profile selector. | [Versioned contracts](facade-contracts.md); [Producer evidence](facade-contracts.md#immutable-producer-evidence) | test [canonical_catalog_matches_packaged_bytes_and_repeats_exactly](../crates/oce-api/tests/catalog_contract.rs#canonical_catalog_matches_packaged_bytes_and_repeats_exactly); [unification_evidence_survives_structural_refusal_at_its_actual_producer](../crates/oce-api/src/tests/diagnostic_receipts.rs#unification_evidence_survives_structural_refusal_at_its_actual_producer); [descriptors_cover_every_domain_with_explicit_shapes_and_semantic_limits](../crates/oce-api/src/tests/contract_schemas.rs#descriptors_cover_every_domain_with_explicit_shapes_and_semantic_limits) |
| PC-030 | CURRENT | Admission delivery | CXF maintainers | MUST reject serialized inputs above the effective per-engine cap before parsing or engine mutation and replace model-bound state/caches only on successful load. | Default and maximum are exactly 8 MiB. Configuration above the maximum refuses through a typed error. Receipt refusal stays Import; errors contain counts only. Host persistence is outside the engine; replacement coverage has the documented stage limitations. | [Admission maximum](../crates/oce-api/src/admission.rs#MAX_CXF_BYTES); [Effective limit](../crates/oce-api/src/admission.rs#cxf_byte_limit); [Configuration refusal](../crates/oce-api/src/admission.rs#set_cxf_byte_limit); [Pre-parse check](../crates/oce-api/src/engine.rs#load_cxf_pipeline); [Replacement](#bounded-admission-and-replacement) | test [oversized_valid_document_refuses_without_parser_allocation](../crates/oce-api/tests/cxf_admission.rs#oversized_valid_document_refuses_without_parser_allocation); [oversize_receipts_allocate_only_the_error_box_and_are_deterministic](../crates/oce-api/tests/cxf_admission.rs#oversize_receipts_allocate_only_the_error_box_and_are_deterministic); [invalid_configuration_is_typed_and_never_silently_widens](../crates/oce-api/tests/cxf_admission.rs#invalid_configuration_is_typed_and_never_silently_widens); [successful_reload_replaces_model_bound_caches_but_not_host_policy](../crates/oce-api/src/tests/reload_tests.rs#successful_reload_replaces_model_bound_caches_but_not_host_policy) |
| PC-031 | CURRENT | Frame delivery | Execution maintainers | MUST retain the normative complete generation-atomic typed input/output frame contract, including completeness, prevalidation, reload fencing, one HostTick transition, refusal preservation and immutable correlated outputs/diagnostics. | Contract ratification and bounded runtime evidence do not qualify hosts, persistence or actuators. Historical gap evidence is superseded by frame refusal controls. | [Frame contract](complete-frame-contract.md#status-and-authority); [Refusal matrix](complete-frame-contract.md#prevalidation-and-refusal-matrix); [Outcome](complete-frame-contract.md#accepted-transition-and-immutable-outcome) | test [incomplete_observations_never_stage_prefixes_or_reuse_prior_values](../crates/oce-api/tests/frame_refusals.rs#incomplete_observations_never_stage_prefixes_or_reuse_prior_values); [test_report_is_an_independent_byte_golden](../scripts/product_contract/test_check.py#test_report_is_an_independent_byte_golden) |
| PC-032 | CURRENT | Frame delivery | Execution maintainers | MUST resolve and prevalidate complete typed frames, refusing unknown, duplicate, missing, stale-generation and unloaded submissions before mutation. | Preparation only; no commit or output frame. Internal incarnation preflight is not host freshness or authorization. No public input aliases exist; injected alias coverage tests logical uniqueness only. | [Preparation](../crates/oce-api/src/frame.rs); [Contract](complete-frame-contract.md#current-preparation-api) | test [every_refusal_preserves_fresh_and_advanced_stateful_images](../crates/oce-api/tests/prepare_frame_preservation.rs#every_refusal_preserves_fresh_and_advanced_stateful_images); [reload_and_cross_engine_identity_refuse_even_identical_model_bytes](../crates/oce-api/src/frame_tests.rs#reload_and_cross_engine_identity_refuse_even_identical_model_bytes); [dirty_resume_invalidates_but_clean_resume_and_compatible_restore_retain_context](../crates/oce-api/src/frame_tests.rs#dirty_resume_invalidates_but_clean_resume_and_compatible_restore_retain_context); [canonical_plan_owns_values_and_repeats_bit_exactly_under_entry_permutations](../crates/oce-api/src/frame_tests.rs#canonical_plan_owns_values_and_repeats_bit_exactly_under_entry_permutations); [repeated_large_fixture_preparation_has_a_linear_capacity_and_allocation_census](../crates/oce-api/src/frame_tests.rs#repeated_large_fixture_preparation_has_a_linear_capacity_and_allocation_census) |
| PC-033 | CURRENT | Frame delivery | Execution maintainers | MUST commit one HostTick transition and one immutable output/diagnostic frame per accepted frame, preserving time, state, connector values, output generation and replay identity on ordinary refusal. | Checked by default: refuse live non-finite values without committing the candidate or its warnings. Explicit Reference evaluates in place; sequence is Engine-lifetime correlation, not serialized replay/deployment identity. No persistence or actuator-delivery atomicity, panic recovery or cancellation guarantee. | [Execution](../crates/oce-api/src/frame.rs); [Contract](complete-frame-contract.md#current-execution-api) | test [a_plain_host_refuses_internal_division_by_zero_where_reference_continues](../crates/oce-api/tests/checked_execution.rs#a_plain_host_refuses_internal_division_by_zero_where_reference_continues); [arithmetic_commits_complete_values_and_retains_independent_results](../crates/oce-api/tests/execute_frame.rs#arithmetic_commits_complete_values_and_retains_independent_results); [sampled_delay_matches_hand_recurrence_and_retained_frames_survive_lifecycle_changes](../crates/oce-api/tests/execute_frame.rs#sampled_delay_matches_hand_recurrence_and_retained_frames_survive_lifecycle_changes); [context_readiness_and_time_refusals_preserve_public_images](../crates/oce-api/tests/execute_frame_preservation.rs#context_readiness_and_time_refusals_preserve_public_images); [each_preflight_refusal_preserves_every_execution_bit_and_sequence](../crates/oce-api/src/frame_commit_tests.rs#each_preflight_refusal_preserves_every_execution_bit_and_sequence); [complete_frames_match_the_independent_profile_reference_and_repeat_bit_exactly](../crates/oce-api/tests/g36_cooling_only_controller.rs#complete_frames_match_the_independent_profile_reference_and_repeat_bit_exactly); [allocation_cost_is_only_prepared_targets_boundary_results_and_emitted_warnings](../crates/oce-api/tests/frame_observations.rs#allocation_cost_is_only_prepared_targets_boundary_results_and_emitted_warnings) |
| PC-034 | CURRENT | Frame delivery | Execution maintainers | MUST use the shared HostTick equations, evaluating once per accepted frame after complete-frame preflight and staging. | Host loops are not a second evaluator or whole-horizon transaction. Parity is limited to equivalent complete-frame schedules. | [Shared core](../crates/oce-graph/src/frame.rs); [Host frame loop](complete-frame-contract.md#host-frame-loop); [Acceptance](#shared-convenience-core) | test [accepted_frames_enter_the_shared_core_once_and_refusals_never_enter](../crates/oce-api/src/shared_transition_tests.rs#accepted_frames_enter_the_shared_core_once_and_refusals_never_enter) |
| PC-035 | CURRENT | Frame delivery | Execution maintainers | MUST expose only preparation followed by consuming complete-frame execution, and its slot-indexed twin over the same core driver (issue #444), removing legacy execution profiles, raw output access and their types without aliases or compatibility bridges. | get_output and watch are latest-state non-receipt inspections. No storage write helper, realtime orchestration, durable receipt or downstream qualification is supplied. | [Frame-only contraction](#frame-only-facade); [Compiler controls](../scripts/facade_contract/check.py); [Facade](../crates/oce-api/src/lib.rs) | test [test_reintroduced_symbol_cannot_pass_by_compiling](../scripts/facade_contract/test_check.py#test_reintroduced_symbol_cannot_pass_by_compiling); [incomplete_reference_inputs_refuse_in_both_cadences](../crates/oce-conformance/tests/driver.rs#incomplete_reference_inputs_refuse_in_both_cadences); [a_missing_determinant_refuses_and_never_reuses_a_prior_value](../crates/oce-api/tests/frame_purity.rs#a_missing_determinant_refuses_and_never_reuses_a_prior_value) |
| PC-036 | CURRENT | Identity delivery | Facade maintainers | MUST expose distinct catalog and canonical content identity types plus a closed, versioned compact descriptor of public catalog, IO/value/parameter revisions, fixed HostTick profile and OCE package version, with an optional canonical content id. | Public-fact equality is not executable identity, unique-build qualification, generation, state-wire compatibility or authentication. No private execution/state identity is exposed. Every revision in the descriptor stays 1 until 1.0.0 and changes in place, so the package-version line is what separates one descriptor layout from another (issue #509). | [Typed identities](#typed-identities); [Descriptor](../crates/oce-api/src/compatibility.rs); [Contract](facade-contracts.md#closed-host-compatibility-descriptor) | test [canonical_public_facts_match_the_hand_assembled_golden_and_repeat](../crates/oce-api/tests/compatibility.rs#canonical_public_facts_match_the_hand_assembled_golden_and_repeat); [a_refused_export_does_not_withhold_the_content_line](../crates/oce-api/tests/compatibility.rs#a_refused_export_does_not_withhold_the_content_line); [every_field_changes_canonical_bytes_and_has_an_exact_symmetric_refusal](../crates/oce-api/src/compatibility_tests.rs#every_field_changes_canonical_bytes_and_has_an_exact_symmetric_refusal); [descriptor_capture_preserves_state_and_survives_id_and_engine_lifetimes](../crates/oce-api/tests/compatibility.rs#descriptor_capture_preserves_state_and_survives_id_and_engine_lifetimes) |
| PC-037 | CURRENT | Evidence delivery | Block semantics maintainers | MUST enforce, on every pull request, exact comparison for the pinned 21-signal corpus on native Linux x86_64/aarch64 runners in debug/release, with two native runs per cell, byte-identical repeats and zero mismatches against the Tier-A references and across cells. | Pinned rustc 1.97.1/libm 0.2.16 only; macOS and other targets remain unqualified at the existing 1e-12 aligned band. The evidence is recomputed per PR, not admitted from stored digests; an unavailable runner blocks the merge rather than passing it. No mathematical correctness, arbitrary-input, whole-executable or Sim qualification follows. | [Per-PR native matrix](strict-bit-evidence.md#per-pr-native-matrix); [Testing standard](../TESTING.md#the-four-pillars) | test [native_linux_matrix_is_complete_and_exact](../crates/oce-conformance/tests/strict_bits/matrix.rs#native_linux_matrix_is_complete_and_exact); [every_signal_and_cell_reports_the_exact_finite_mutation](../crates/oce-conformance/tests/strict_bits/matrix.rs#every_signal_and_cell_reports_the_exact_finite_mutation); [one_flipped_bit_in_a_cell_or_only_its_repeat_fails_the_cross_cell_comparison](../crates/oce-conformance/tests/strict_bits/controls.rs#one_flipped_bit_in_a_cell_or_only_its_repeat_fails_the_cross_cell_comparison); [every_corpus_sample_uses_exact_facade_comparison_and_rejects_mutations](../crates/oce-conformance/tests/strict_bits/controls.rs#every_corpus_sample_uses_exact_facade_comparison_and_rejects_mutations); [qualified_linux_signals_are_exact_and_other_targets_keep_the_aligned_band](../crates/oce-conformance/tests/strict_bits/controls.rs#qualified_linux_signals_are_exact_and_other_targets_keep_the_aligned_band) |
| PC-038 | CURRENT | State delivery | Execution maintainers | MUST support same-loaded-executable durable continuation and explicit portability domains, refusing a snapshot another engine version wrote and incompatible execution ABI, referenced catalog, executable, IO, state and target facts before mutation with typed state errors. | Host-envelope build/deployment approval precedes decoding; OCE refusal does not authenticate builds or freshness or authorize actuation. Format and execution-state ABI revisions stay 1 until 1.0.0 and change in place, with no conversion between layouts; the snapshot header names the engine version that wrote it (major, minor, patch; a pre-release suffix is not recorded) and only that version parses it, so an earlier layout under the same numbers is refused by its version, not by the revision fields (issues #509 and #530). The version is a release version, not a build token: two builds of one version are not told apart, the program identity and the trailer that cover the field have no key, and the host envelope still binds a snapshot to its model, build and deployment. A snapshot names its program by a SHA-256 of the program manifest and holds none of the program's names but a model id cut to 256 bytes, so a refusal says that the programs differ and the manifests a host exported say where (issue #1261). The identity does not cover the frame period a host declared for its engine: a snapshot and a checkpoint carry it, and a restore into an engine with another one, or with none, is refused before the programs are compared (issue #1314). The period is the host's promise, and OCE does not check it against the frames. Portable policy and the finite Linux corpus do not imply arbitrary-input, full-closure or macOS qualification. | [State contract](state-compatibility.md); [Prepare and commit](../crates/oce-api/src/state.rs); [Program identity](../crates/oce-api/src/program_identity.rs); [Program manifest](../crates/oce-api/src/program_manifest.rs); [Host envelope](host-responsibilities.md#persist-engine-state-outside-the-engine) | test [every_manifest_field_refuses_deterministically_without_mutating_the_engine](../crates/oce-api/src/tests/state_manifest_refusal_tests.rs#every_manifest_field_refuses_deterministically_without_mutating_the_engine); [every_manifest_field_is_named_by_the_export_or_refused_by_its_decoder](../crates/oce-api/src/tests/state_manifest_refusal_tests.rs#every_manifest_field_is_named_by_the_export_or_refused_by_its_decoder); [changed_input_acceptance_domain_refuses_before_mutation](../crates/oce-api/tests/state_contract.rs#changed_input_acceptance_domain_refuses_before_mutation); [parsed_snapshot_continuation_preserves_signed_zero_and_retained_results](../crates/oce-api/tests/state_contract.rs#parsed_snapshot_continuation_preserves_signed_zero_and_retained_results); [every_target_bound_class_round_trips_policy_and_refuses_each_foreign_target_component](../crates/oce-api/src/tests/state_portability_tests.rs#every_target_bound_class_round_trips_policy_and_refuses_each_foreign_target_component); [every_truncation_boundary_is_a_typed_refusal](../crates/oce-api/src/tests/state_codec_tests.rs#every_truncation_boundary_is_a_typed_refusal); [every_bound_of_a_portable_body_refuses_at_its_own_offset](../crates/oce-api/src/tests/state_body_refusal_tests.rs#every_bound_of_a_portable_body_refuses_at_its_own_offset); [capture_then_restore_on_the_same_version_is_byte_identical](../crates/oce-api/tests/state_engine_version.rs#capture_then_restore_on_the_same_version_is_byte_identical); [snapshot_differing_by_patch_only_is_refused](../crates/oce-api/tests/state_engine_version.rs#snapshot_differing_by_patch_only_is_refused); [snapshot_differing_by_minor_only_is_refused](../crates/oce-api/tests/state_engine_version.rs#snapshot_differing_by_minor_only_is_refused); [version_field_patched_to_this_build_fails_the_trailer](../crates/oce-api/tests/state_engine_version.rs#version_field_patched_to_this_build_fails_the_trailer); [version_field_patched_with_a_new_trailer_is_another_program](../crates/oce-api/tests/state_engine_version.rs#version_field_patched_with_a_new_trailer_is_another_program); [version_refusal_precedes_the_length_the_trailer_and_the_body](../crates/oce-api/tests/state_engine_version.rs#version_refusal_precedes_the_length_the_trailer_and_the_body); [unstamped_revision_one_snapshot_is_refused_at_the_version_field](../crates/oce-api/tests/state_old_layout.rs#unstamped_revision_one_snapshot_is_refused_at_the_version_field); [populated_release_snapshot_is_refused_by_its_format_revision](../crates/oce-api/tests/state_old_layout.rs#populated_release_snapshot_is_refused_by_its_format_revision); [release_snapshot_under_this_builds_version_is_refused_by_its_layout](../crates/oce-api/tests/engine_0_13_0_artefacts.rs#release_snapshot_under_this_builds_version_is_refused_by_its_layout); [the_length_is_one_number_for_a_loaded_program](../crates/oce-api/tests/snapshot_length.rs#the_length_is_one_number_for_a_loaded_program); [both_restores_refuse_another_period_in_every_direction_and_leave_the_engine_as_it_was](../crates/oce-api/src/tests/state_frame_period_tests.rs#both_restores_refuse_another_period_in_every_direction_and_leave_the_engine_as_it_was) |
| PC-039 | CURRENT | Replay delivery | Execution maintainers | MUST provide one bounded canonical accepted-frame replay record with exact public facts, placement, time, complete inputs/outputs and ordered Warning diagnostics including cause and executable-local block index, independently decodable with typed deterministic refusal and exact comparison. | Authored paths are excluded; code bytes count toward the inclusive decoded-work bound. Hosts authenticate order, build/executable/prior-state qualification and optional snapshot sidecars; no sequence container, build token, tolerance, second evaluator or rollback on comparison mismatch. Hosted cross-architecture replay-byte comparison remains pending. | [Replay contract](replay-record.md); [Facade](../crates/oce-api/src/replay.rs) | test [canonical_receipt_matches_independent_bytes_and_repeats_without_reexecution](../crates/oce-api/tests/replay.rs#canonical_receipt_matches_independent_bytes_and_repeats_without_reexecution); [host_stream_continues_from_separate_snapshot_with_equal_times_and_exact_end_state](../crates/oce-api/tests/replay.rs#host_stream_continues_from_separate_snapshot_with_equal_times_and_exact_end_state); [host_eligibility_refusals_preserve_fresh_and_advanced_state_and_restore_window](../crates/oce-api/tests/replay.rs#host_eligibility_refusals_preserve_fresh_and_advanced_state_and_restore_window); [header_version_lengths_integrity_and_every_truncation_refuse_repeatedly](../crates/oce-api/tests/replay_codec.rs#header_version_lengths_integrity_and_every_truncation_refuse_repeatedly); [inclusive_record_cap_accepts_a_full_string_and_one_past_allocates_nothing](../crates/oce-api/tests/replay_codec.rs#inclusive_record_cap_accepts_a_full_string_and_one_past_allocates_nothing); [small_wire_entries_cannot_amplify_decode_workspace_past_the_charged_budget](../crates/oce-api/tests/replay_codec.rs#small_wire_entries_cannot_amplify_decode_workspace_past_the_charged_budget); [independently_authored_full_domain_bytes_are_the_capture_encoding_too](../crates/oce-api/src/replay_capture_tests.rs#independently_authored_full_domain_bytes_are_the_capture_encoding_too) |
| PC-040 | CURRENT | Release delivery | Release maintainers | MUST support only current/current and refuse cross-candidate state and replay envelopes under host policy before decoding or execution. | No N-1 support, migration, release, publication or downstream qualification follows. Producer absence is not decoder refusal; host cold requalification or prior-qualified-binary/own-state rollback stays external. | [Candidate pairing policy](#candidate-pairing-policy); [Host fallback checklist](host-responsibilities.md#host-fallback-checklist) | test [cross_candidate_envelopes_refuse_before_decode_or_engine_mutation](../crates/oce-api/tests/release_fallback.rs#cross_candidate_envelopes_refuse_before_decode_or_engine_mutation); [absent_or_unauthenticated_envelopes_never_reach_the_decoder](../crates/oce-api/tests/release_fallback.rs#absent_or_unauthenticated_envelopes_never_reach_the_decoder); [rollback_handoff_retains_prior_qualified_identity_and_opaque_state_outside_oce](../crates/oce-api/tests/release_fallback.rs#rollback_handoff_retains_prior_qualified_identity_and_opaque_state_outside_oce) |
| PC-041 | CURRENT | Blob delivery | Execution maintainers | MUST encode a loaded executable as one canonical OCEB compiled-schedule blob (format 1 until 1.0.0) whose bytes are identical on x86_64 and aarch64 and in debug and release codegen, and decode it in `oce-graph` (`no_std + alloc`) only under the exact same engine version, refusing malformed, truncated, mis-versioned, class-mismatched or inconsistent bytes with typed errors and never a panic. | Same-build rule only: earlier layouts are neither supported nor converted. The format number does not separate layouts; the engine version in the header does, so a format change after a release tag comes with a workspace version bump (issue #509). Semantics are trusted (a well-formed blob with wrong parameters executes as written; the CRC-32C trailer detects corruption and is not authentication; the host envelope authenticates and authorizes blobs); memory safety is hostile-input with a documented peak-allocation ratio. Run state does not travel. Target-bound classes still make outputs depend on the target math library. Byte identity across x86_64 and aarch64 and across debug and release codegen is compared per PR, in four native cells (issue #556; from issue #502 until then the release-codegen cells and the debug-against-release comparison ran only after the merge). Bare-metal execution is evidenced for one golden only: per PR CI builds the firmware image that runs it on `thumbv7em-none-eabihf` and `riscv32imac-unknown-none-elf` within a size budget and runs the image's code on the host for every golden, and it executes the image only nightly under QEMU, outside CI OK, never on silicon (GitHub #449). The HostTick frame driver is not part of the blob's bytes; a decoded blob executes through the one core driver via `oce_graph::blob::Executable` (GitHub #441). The Reference blob's run equals the explicitly Reference facade's bit for bit — every output, ordered warning (class, index, code, message, time bits and level) and raw state word after load and every frame in repository verification builds; any authored warning path is host enrichment from the matching source map — for the 46 G36 fixtures over one 160-frame schedule and `stage_holds` over nine summed-clock frames, per PR on x86_64, aarch64 and `wasm32-wasip1` under one pinned wasmtime release, replaying one recorded x86_64 artifact (issue #403); no browser engine, other runtime or `wasm32-unknown-unknown` build is executed. | [Compiled-schedule blob](compiled-schedule-blob.md); [Trust model](compiled-schedule-blob.md#trust-model); [Encoder](../crates/oce-api/src/blob.rs); [Decoder](../crates/oce-graph/src/blob/decode.rs); [Bare-metal cell](ci-and-the-gate.md#the-bare-metal-cell); [Blob round trip](compiled-schedule-blob.md#the-blob-round-trip); [Round-trip legs](ci-and-the-gate.md#the-blob-round-trip) | test [every_fixture_blob_matches_its_checked_in_golden_byte_for_byte](../crates/oce-api/tests/blob_goldens.rs#every_fixture_blob_matches_its_checked_in_golden_byte_for_byte); [decoding_and_re_encoding_reproduces_every_golden](../crates/oce-api/tests/blob_goldens.rs#decoding_and_re_encoding_reproduces_every_golden); [the_worked_example_has_the_design_note_layout](../crates/oce-api/tests/blob_goldens.rs#the_worked_example_has_the_design_note_layout); [the_per_class_signature_hash_table_matches_its_golden](../crates/oce-api/tests/blob_goldens.rs#the_per_class_signature_hash_table_matches_its_golden); [the_facade_and_the_decoded_blob_agree_bit_for_bit_after_every_tick](../crates/oce-api/src/tests/blob_dual_path_tests.rs#the_facade_and_the_decoded_blob_agree_bit_for_bit_after_every_tick); [a_perturbed_input_on_the_decoded_side_fails_the_comparison](../crates/oce-api/src/tests/blob_dual_path_tests.rs#a_perturbed_input_on_the_decoded_side_fails_the_comparison); [every_prefix_of_a_blob_is_a_typed_refusal](../crates/oce-api/tests/blob_hostile_bytes.rs#every_prefix_of_a_blob_is_a_typed_refusal); [header_defects_refuse_in_the_documented_order](../crates/oce-api/tests/blob_hostile_bytes.rs#header_defects_refuse_in_the_documented_order); [old_layout_blob_sharing_the_format_number_is_refused_by_its_engine_version](../crates/oce-api/tests/blob_old_layout.rs#old_layout_blob_sharing_the_format_number_is_refused_by_its_engine_version); [random_byte_mutations_never_panic_the_decoder](../crates/oce-api/tests/blob_fuzz.rs#random_byte_mutations_never_panic_the_decoder); [a_hostile_port_list_is_refused_within_eight_times_the_blob_length](../crates/oce-api/tests/blob_peak_allocation.rs#a_hostile_port_list_is_refused_within_eight_times_the_blob_length); [a_target_bound_class_makes_the_decoded_executable_target_bound](../crates/oce-api/tests/blob_hostile_io_schedule.rs#a_target_bound_class_makes_the_decoded_executable_target_bound); [every_constructor_survives_hostile_parameter_tables](../crates/oce-blocks/tests/hostile_parameters.rs#every_constructor_survives_hostile_parameter_tables); [a_derived_default_formula_is_documentation_and_does_not_change_the_hash](../crates/oce-blocks/src/class_signature_tests.rs#a_derived_default_formula_is_documentation_and_does_not_change_the_hash); [every_golden_reaches_its_table_digest_through_the_firmware_run](../firmware/link/tests/run_tests.rs#every_golden_reaches_its_table_digest_through_the_firmware_run); [every_input_of_every_golden_equals_the_host_schedule_by_bits](../firmware/link/tests/schedule_tests.rs#every_input_of_every_golden_equals_the_host_schedule_by_bits); [blob_paths_match_live_state](../crates/oce-conformance/tests/blob_round_trip.rs#blob_paths_match_live_state); [every_fixture_round_trips_through_its_blob_bit_for_bit](../crates/oce-conformance/tests/blob_round_trip.rs#every_fixture_round_trips_through_its_blob_bit_for_bit); [a_one_bit_flip_in_a_recorded_output_names_the_fixture_frame_slot_and_both_bit_patterns](../crates/oce-conformance/tests/blob_round_trip/controls.rs#a_one_bit_flip_in_a_recorded_output_names_the_fixture_frame_slot_and_both_bit_patterns) |
| PC-042 | CURRENT | Engine | Facade maintainers | MUST convert only a pristine loaded engine into a process-local run seed, returning the intact engine with NotPristine on refusal. Each child matches an independent fresh load bit for bit, including the original execution mode and both host policies, with independent state and frame generation. | No stored form or state template. The graph is shared until an edit requires detachment. Retained heap is not a host memory budget. | [Run seeds](host-responsibilities.md#start-independent-runs-from-one-load); [Implementation](../crates/oce-api/src/run_seed.rs) | test [outstanding_plan_remains_executable_on_returned_engine](../crates/oce-api/src/run_seed_tests.rs#outstanding_plan_remains_executable_on_returned_engine); [later_children_match_fresh_frame_and_state_bits](../crates/oce-api/src/run_seed_tests.rs#later_children_match_fresh_frame_and_state_bits); [interleaved_children_outlive_the_seed_and_follow_independent_histories](../crates/oce-api/src/run_seed_tests.rs#interleaved_children_outlive_the_seed_and_follow_independent_histories); [retained_heap_scales_with_graph_but_not_state_and_rebuild_overlaps_live_state](../crates/oce-api/src/run_seed_allocations.rs#retained_heap_scales_with_graph_but_not_state_and_rebuild_overlaps_live_state); [fresh_child_can_continue_a_siblings_durable_snapshot](../crates/oce-api/src/run_seed_tests.rs#fresh_child_can_continue_a_siblings_durable_snapshot); [dirty_resume_detaches_only_the_edited_child](../crates/oce-api/src/run_seed_tests.rs#dirty_resume_detaches_only_the_edited_child); [running_child_can_rewind_to_a_siblings_checkpoint](../crates/oce-api/src/run_seed_tests.rs#running_child_can_rewind_to_a_siblings_checkpoint); [inherited_limit_refuses_one_extra_byte_before_reload](../crates/oce-api/src/run_seed_tests.rs#inherited_limit_refuses_one_extra_byte_before_reload); [inherited_admit_policy_allows_nan_through_preparation_in_both_modes](../crates/oce-api/src/run_seed_tests.rs#inherited_admit_policy_allows_nan_through_preparation_in_both_modes); [sibling_slots_are_stale_and_local_slots_match_fresh_bits](../crates/oce-api/src/run_seed_tests.rs#sibling_slots_are_stale_and_local_slots_match_fresh_bits) |

## Fulfilled facade contraction

The selected deferred facade names are removed and an assertion defaults to Warning, held by
compiler absence controls, a typed inventory refusal and CXF assertion goldens.
This is implementation evidence for the bounded surface outcome, not a merged-release or downstream
acceptance claim. The removed names stay refused by the
[compiler controls](../scripts/facade_contract/check.py). The source inspection behind PC-028 is
bounded: as of 2026-11-09 the only `unreachable!` arms under `crates/` outside test code are
three invariant arms over repository-owned member tokens in `oce-blocks` (`registry/pid.rs` and
`source_timetable.rs`), and there is no `todo!` or `unimplemented!`. That is an inventory, not a
universal panic-free, adapter-panic, cancellation or equipment-safety claim.

## Facade schemas

The facade has its own catalog DTOs, a canonical metadata identity, packaged shape descriptors and
immutable producer-stage load/export receipts. PC-029 acceptance
is bounded by the linked implementation tests and compatibility controls. A receipt does not
establish a host's build identity or deployment generation. Hosted and downstream evidence
are qualified separately in the delivery record.

## Bounded admission and replacement

Admission has an inclusive 8 MiB default/maximum, per-engine tightening and a typed pre-parser
refusal shared by both load entry points. The failure
matrix compares the complete in-memory run image for fresh, advanced and halted/dirty runs.
Instantiation/projection use the existing private build seam; flatten and semantics have no current
returned refusal path. Load calls no storage port, so there is no residual external
effect to compensate. Successful replacement refreshes model-bound
caches, while host epoch/admission policy persist. Bounded parser allocation observation is supporting
evidence, not a general hostile-input safety or peak-memory bound.

## Complete frame contract

The [normative frame/output contract](complete-frame-contract.md) defines complete input and
output frames (PC-031). The loaded-executable and IO fence is engine-local, distinct from host
deployment fencing. PC-032 through PC-035 cover its implementation and evidence.

## Complete frame prevalidation

Preparation has owned input definitions and opaque, nonserializable prepared frames, with canonical
first-cause typed refusals, exact domain checks, Store noninterference and engine-local load/rebuild
fencing. PC-032 evidence includes stateful before/after images, fan-out, same-byte reload and
clean/dirty-resume controls, exact goldens and a repeated allocation census. The internal
compatibility seam is exercised directly for future commit reuse; no otherwise-unused public
validator or reusable schema/cache API is added. Current input aliases do not exist, and the frame
driver's enum/String coverage (in `oce-graph`, on a hand-built executable; no load holds such a
signal, issue #817) does not broaden the executable CXF profile. For the host's input obligations
and the lifetime of a prepared plan, see
[complete-frame preparation](facade-contracts.md#complete-frame-preparation).

## Atomic transition and frame

`execute_frame` consumes a prepared frame and returns an owned, immutable `CompletedFrame`.
All ordinary refusal conditions precede mutation; one successful call stages every target, evaluates
once, refreshes latest outputs and retains lexical boundary outputs plus Warning diagnostics.
Only successful frames consume the lifetime-local accepted sequence. It cannot rewind on restore,
reload or resume, or wrap on exhaustion. The private context fence exposes no durable identity.
The [execution guide](facade-contracts.md#complete-frame-execution) and
[cost observations](benchmarks.md#complete-frame-observations) describe the limits of the evidence
for PC-033.

## Shared convenience core

Named and slot-indexed frames use the same execution mode. Instrumented emit/update and
admission controls check that an accepted frame evaluates once and an admission refusal never
evaluates. In the default Checked mode a numeric fault during evaluation discards the
candidate; only a successful evaluation advances the accepted sequence.

## Frame-only facade

Only a complete frame advances execution. Hosts either prepare a named frame and move it into
`execute_frame`, or resolve `frame_slots` once and call `execute_slots` (issue #444). Both paths
use the same core driver with the same refusals. The facade offers no realtime epoch
configuration, raw state or output view, or simulation loop. All first-party consumers submit complete
frames. Uniform and event-aligned conformance modes retain
their cadence and comparison semantics, but missing determinants refuse before comparison.

PC-035 is CURRENT for this bounded outcome. Compiler controls run against all supported feature
selections and refuse retired entry points. Frame purity, refusal
preservation, hand-derived frame goldens and existing independent sequence references provide
behavioral evidence. get_output and watch are latest-state non-receipt inspections. Realtime and
storage orchestration remain deferred; execute_frame performs no write-back. The assertion
descriptor is warning-only; the execution descriptor describes the fixed HostTick v1 profile. Both
stay at revision 1 until 1.0.0.
No latency improvement, hosted cross-architecture result, host qualification or publication follows.

## Typed identities

An immutable revision-1 descriptor captures public catalog content/schema, IO/value/parameter
revisions, fixed HostTick compatibility, the exact OCE Cargo package version and, optionally, the
canonical content id (`ContentId`, `oce:canon1:`, minted by `Engine::content_id`) in its `content`
line. The descriptor stays at revision 1 (issue #509): a line changes in place, and the
package-version line separates one layout from another.
Canonical bytes and typed first-mismatch outcomes have hand-assembled goldens, repeated captures,
per-field mutation controls and compile-time category refusals. The id names the loaded model
even when its export is partial. Absence is explicit and never a wildcard.

PC-036 is CURRENT only for those facts. Package version is not a unique source/build/compiler/target
identity, and IO revision is not a model's executable input schema. Executable fingerprints,
generation and state-wire identities remain private pending the separately authorized state/replay
work. No manifest/codec bytes, source normalization, signing/PKI, host qualification or cross-release
compatibility follows. Existing APIs/bytes, package closure and state/restore behavior remain intact.
The [descriptor contract](facade-contracts.md#closed-host-compatibility-descriptor) states what a
receipt covers; actual downstream pins and qualification are unchanged.

## Strict-bit evidence

The [per-PR native matrix](strict-bit-evidence.md#per-pr-native-matrix) supports PC-037's
observed-output claim, only for the 21 inventoried Linux signal cases. Every pull request captures
them in four native cells (x86_64 on `ubuntu-latest`, aarch64 on `ubuntu-24.04-arm`, debug and
release), two independent runs per cell, 161 samples per run, and a fan-in job requires byte-identical
repeats, exact agreement with the unchanged Tier-A references and exact agreement across cells.
Each run recomputes the result from the pull request's own checkout through the actual
`oce_api::Engine` path, so the claim tracks the current sources without a stored source-digest
binding; the 35-file selected-source receipt that carried it until GitHub #392 is retired, and its
captures stay as reconstructed history. `receipts.json` logs one earlier native run and gates
nothing. A runner type that is unavailable leaves `CI OK` unreported, so the PR cannot merge. The
original macOS observation is not platform qualification. macOS-arm64 and all other
unqualified targets retain the existing aligned band. Whole-executable
exactness inherits the least-qualified contributing path, target and input domain; these finite
cases alone do not establish it. Mathematical correctness, arbitrary-input and downstream policy
claims remain outside this evidence.

## Same-loaded-executable state

The host enforces the envelope around a snapshot. The [state contract](state-compatibility.md)
defines capture, parse, refusal precedence, startup window, bit-exact continuation and encoded
portability separately from build qualification. Read-only public portability inspection adds no
build token. The manifest carries effective frame input domains and connector computation
units/quantities. A snapshot holds a SHA-256 of it instead of the manifest itself (issue #1261), and
a host exports the manifest separately. The identity names a program and authenticates nothing.
Format and ABI are revision 1 and stay 1 until 1.0.0 (issue #509); bytes of an earlier layout refuse
rather than silently receiving stronger compatibility claims. What refuses them is the engine
version in the snapshot header (issue #530): only the version that wrote a snapshot parses it. That
version is not a build token. Capture validates its own encoded bytes through the bounded decoder.
Field mutations, canonical goldens, partial-byte refusal, Store noninterference, all 15 target-bound
classes and hand-derived equal-time continuation supply bounded engine evidence, not host-envelope
or cross-release qualification. Hosted matrices remain separate exact-candidate evidence; no local
run fabricates them.

## Canonical replay

Canonical replay is one canonical record, at revision 1, for each accepted frame.
The facade receipt retains accepted inputs and captured placement; record creation never executes
again. Independent hand-authored payload bytes, checksum construction, mutation/refusal controls,
full native-value domain coverage, snapshot-sidecar continuation and an allocation-counted streamed
host prototype supply bounded PC-039 evidence. Exact bits only; no conformance tolerance is reused.
Sequence ordering and same-build/deployment/executable qualification stay in the authenticated host
envelope. Snapshots are separate sidecars; the program identity in them is not build authority.
Hosted replay artifact comparison is pending; local vectors are retained.

## Candidate pairing policy

The policy is fail-closed: current/current is the only supported candidate pairing. No matrix of
refused pairings is kept: the engine is pre-1.0 with no backwards-compatibility promise, and a
matrix proving refusal of an unsupported pairing adds nothing the host refusal tests do not. Equal
package strings are still not build authority.

PC-040 is CURRENT only for that policy, not general release-to-release support. The host fixture
refuses cross-candidate envelopes before decoding, preserves engine and Store state, and contrasts
same-current continuation with fresh cold requalification. External rollback dispatch is bounded
fixture evidence, not an executed prior qualified binary or field qualification. The
[host fallback checklist](host-responsibilities.md#host-fallback-checklist) retains those limits.
Broader release/platform qualification and any new support pairing still require separate owner
authorization and acceptance.

## Evidence context

Primary-source observations, accessed 2026-09-05: the official
[OBC specification](https://obc.lbl.gov/specification/index.html) calls itself a working document
whose design may change. The [CXF introduction](https://obc.lbl.gov/specification/cxf.html#introduction)
describes configured logic and elementary, composite and extension blocks translated from Modelica;
it does not say all CXF is OCE's executable subset.
[Modelica 3.7 pre](https://specification.modelica.org/maint/3.7/operators-and-expressions.html#modelica:pre)
defines same-time iteration to a fixed point. The selected
[Buildings Pre source](https://github.com/lbl-srg/modelica-buildings/blob/a131864e4c4df22ebcd52bb8da439de0087ac365/Buildings/Controls/OBC/CDL/Logical/Pre.mo)
also describes event iteration until u equals pre(u). That Buildings SHA selects source bytes,
not a pin for the mutable OBC website. HostTick explicitly differs as delegated above.
TrueHoldWithReset provenance remains unresolved; there is no assertion of upstream absence.

Downstream inspection is supporting inventory, not qualification against the grounding SHA. Studio
was observed compiling/loading/exporting at an older OCE pin, without ticking or a store; its
serialized cap and Real/Integer/Boolean adapter boundary are not OCE promises. Library's older-pin
verifier used IO/tick/export with its own tolerance; sibling-path verification is not qualification
of this engine revision. Sim had no active OCE dependency and only a bridge scaffold; cxf-json had
no OCE dependency. No downstream pin, compatibility claim or adapter policy changes here.

Library, Studio and Edge retain their downstream roles. Runtime is an additive future consumer/host
qualification candidate only; BOPTEST is Runtime host evidence, not OCE equivalence. This adds no
second evaluator, snapshot or replay stack, and no runtime, database, network, driver,
quality/staleness, lease, command or fallback policy to OCE.

Broad conformance qualification and platform/release qualification remain later work. No general
flattening, direct Modelica loader, Python binding, FMI runtime, database, scheduler, driver,
universal panic freedom or equipment safety certification is added.

## Traceability check boundary

The standard-library [checker](../scripts/product_contract/check.py) checks this prescribed table,
numbering, closed statuses, actor/owner presence, nonempty limitations, test declarations or future
assignments, local regular clone-visible targets and anchors, and required integration pointers.
A Markdown fragment resolves to a heading; a source fragment resolves by name to exactly one
declaration, located lexically with comments and literals blanked, and a name with no
declaration or more than one, or a line-number fragment, is refused with the citation in the
message. It rejects obligation keywords outside Requirement cells. It is not a universal Markdown
parser, Rust compiler, standards semantic parser, proof of test relevance, human approval or host
compliance. Named-test lexical existence is only a locator. Unterminated literals and comments,
and a here-document word the lexer cannot parse, blank to the end of the file, so they fail
closed. The hostile tests record these named gaps as accepted: an ignored, cfg-gated or
body-skipped test passes as if it ran; a Rust test fn nested inside another fn body passes,
though libtest would not collect it; a Python test method of a class that is not a TestCase
passes; and a double-quoted shell string nested inside a command substitution within double
quotes ends the outer string early, exposing what follows. Running the existing tests and auditing relevance remain separate requirements of
the contribution process.

Only the explicitly enumerated pending contract/checker and facade-transition evidence paths can
be non-ignored untracked targets in a pre-commit checkout; arbitrary untracked targets still refuse.
Existing evidence targets remain tracked. A clean clone after commit supplies
the publication-facing link check; pre-commit GitHub source links still name the baseline revision
and cannot demonstrate remote availability of new files. There is no auto-bless mode or duplicate
requirement list. The [hostile tests](../scripts/product_contract/test_check.py) retain manually
written expected output and deterministic repetitions; the runnable gate remains
[the gate script](../.agents/gate.sh).

## Change record

- Revision 1, 2026-09-05: initial bounded executable-CXF/HostTick product contract and traceability
  map, grounded at f8918501586a1b99ed59a2c66ce79abcc58d0135. No runtime, signatures, catalog identities, state bytes or package
  selection changed. Future acceptance is not current implementation; normative revision approval
  and implementation acceptance remain owner/review decisions.
- Revision 2, 2026-09-05: owner approved the selected deferred-symbol removals and intentional
  Warning default, then explicitly authorized continuation with the corrected baseline fact that
  filtered inventory retains OcError::Load. Facade-owned implementation evidence promotes PC-028;
  PC-002, PC-003 and PC-017 now cite working/absent behavior rather than dead loaders. All IDs,
  package classifications, execution failure limits, state bytes and catalog identities remain.
  The migration account distinguishes source breaks from downstream qualification. Pending-path
  enumeration adds only the new migration and assertion-test evidence needed before commit; no
  status, assignment, clone-visibility, test-locator or obligation rule is relaxed. Independent
  delivery review and exact-candidate downstream qualification remain separate acceptance steps.
- Revision 3, 2026-09-05: owner approved additive catalog/schema contracts and immutable
  producer-stage receipts, preserving legacy signatures, order, runtime and state compatibility.
  PC-029 now maps to bounded facade implementation and compatibility tests; PC-021 distinguishes
  those descriptors from still-future build/generation qualification. Seven domain descriptions
  include parameter metadata limits and Warning-only collection from all block classes. Real
  downstream pins, host mapping/truncation policy and future admission/rollback work are unchanged.
- Revision 4, 2026-09-19: owner fixed the 8 MiB maximum/default, stricter-only per-engine
  configuration, typed count-only refusal at Import, and the in-memory versus Store compensation
  boundary. PC-004, PC-005 and PC-030 now map to bounded admission and complete owned-image
  failure/success tests. The additive facade baseline gains only admission items; the Store
  baseline, catalog/descriptor identity, state bytes, HostTick and dependencies remain unchanged.
  Existing raw-load callers intentionally lose above-cap acceptance; widening is unsupported.
  Pending-path enumeration adds the new admission source/tests only. No parser or transaction
  oracle is claimed; boundary expectations are hand-derived and existing determinism goldens
  remain. Exact-candidate review, hosted target checks and host qualification are separate steps.
- Revision 5, 2026-09-19: owner approved the normative complete-frame contract and PC-031 CURRENT
  promotion as contract-only implementation acceptance. Execution-maintainer requirements now have
  clone-visible determinant, refusal, identity, immutable-output and migration detail, plus passing
  legacy gap evidence. PC-032 through PC-035 remain future implementation/migration; no accepted
  M01 semantics change. Hand-derived bit goldens and snapshot comparisons expose retained staging,
  not future atomicity. Pending-path enumeration adds only the new contract and gap-test evidence;
  checker status/visibility rules stay intact. Runtime is additive future M05-PR03 host evidence,
  not a qualified consumer or OCE/BOPTEST equivalence claim. API, profile, state, snapshot, catalog,
  dependencies, publication and downstream pins are unchanged; review and hosted checks remain separate.
- Revision 6, 2026-09-19: owner approved the opaque prepared-frame plus minimal owned-definition
  shape, engine-local successful-load/dirty-rebuild invalidation with clean-resume retention, and
  deterministic first typed cause. Bounded implementation and behavioral evidence promote PC-032;
  the additive public baseline and its surface classification are updated together. Preparation
  changes no run state, Store samples, wire formats or legacy acceptance. Boundary and target
  bounds are intersected without Integer-to-Real coercion. Input alias and enum/String limitations
  follow live source rather than a new identity vocabulary or executable profile. Pending-path
  enumeration adds only preparation source/test evidence; checker rules are unchanged. No commit,
  output-frame, release, publication, downstream adoption, host qualification or equipment-safety
  claim follows. PC-033 through PC-035 and hosted architecture evidence remain separate work.
- Revision 7, 2026-09-19: owner approved single-use prepared submissions, owned lexical executable
  boundary results, a never-reset Engine-lifetime accepted sequence, private incarnation binding
  and structural allocation budget without shadow state. Implementation and failure-preservation,
  hand-golden, independent G36 HostTick, warning, retention and allocation evidence promote PC-033
  only. PC-034/035 remain future; their stale source locators are corrected. The additive facade
  baseline/classification/guards and migration guidance change together. Pending-path enumeration admits
  only the new bounded execution evidence; checker rules are not relaxed. Legacy execution,
  Store baseline, state/checkpoint/wire formats, catalog/profile identities, dependencies, features,
  MSRV and downstream pins are unchanged. Local timing observations are not a speed guarantee;
  hosted target checks and downstream qualification remain separate. No stable release,
  publication, Store transaction or equipment-safety claim is made.
- Revision 8, 2026-09-19: owner approved evaluation-core reuse only, unchanged legacy failure and
  lifecycle semantics, caller-selected existing warning sinks, and compatible post-write Err(Store)
  reconciliation without a generation receipt. Bounded parity, exactly-once controls and retained
  failure/projection evidence promote PC-034; PC-035 remains future. The pending-path list adds only
  the private shared-transition suite; checker rules remain unchanged. Public signatures, error
  variants, native sequence, state/checkpoint/wire formats, catalog/profile identities, dependencies,
  features, MSRV and downstream pins remain unchanged. Hosted architecture evidence, actual host
  qualification, stable release, publication, Store atomicity and equipment safety remain unclaimed.
- Revision 9, 2026-09-19: owner authorized frame-only greenfield delivery and coordinated first-party
  migration, not aliases or guarantee tags. Implementation and compiler absence, Store-free,
  refusal, cadence, retained-warning, hand-golden and independent-reference evidence promote PC-035.
  The sparse/restart/post-write requirements are superseded in place without deleting their IDs.
  Assertion/execution descriptor revisions are 2; runtime HostTick, frame domains, catalog, state
  bytes, dependencies and features remain unchanged. Public baseline and surface classification
  record the intended contraction. Checker sentinels reject stale active guidance and substituted
  contraction evidence without claiming semantic proof. Sibling consumers still need migration;
  downstream qualification, durable identity/replay, publication and hosted gates are not claimed.
- Revision 10, 2026-09-20: owner limited identity delivery to the closed public host compatibility
  contract. Bounded descriptor/tag implementation and golden, mutation, completeness, lifecycle and
  compile-time evidence promote PC-036 only in that narrowed scope. Public baseline/classification
  and migration documentation change together; package version is explicitly not unique build
  identity. Private executable/generation/state-wire work stays with later state/replay outcomes.
  The traceability checker advances its accepted revision and enumerates only the new evidence
  paths; prior frame-contraction sentinels remain. Catalog/export algorithms, old descriptor bytes,
  snapshot/restore, frame/admission semantics, dependencies, features and downstream pins are
  unchanged. Independent delivery review, hosted architecture checks and host qualification remain
  separate; no stable release, signing authority, replay or state-wire support is claimed.
- Revision 11, 2026-09-20: owner authorized the bounded 21-signal Linux strict-bit matrix and raw
  provenance delivery. The checked-in observation was local macOS only; native Linux acceptance
  was still pending, so PC-037 was not promoted in that revision. Existing aligned bands remained
  the conservative platform policy; Linux candidates failed closed on disagreement. Runtime formulas, public APIs,
  state/restore, dependencies, toolchain and downstream policies are unchanged. The checker revision
  and pending documentation path advance mechanically without weakening earlier sentinels.
- Revision 12, 2026-09-20: accepted native run 35492290613 supplies the retained four-cell,
  two-run, 21-signal zero-mismatch Linux corpus result. PC-037 is CURRENT only in that bounded
  scope. Raw bits and synthetic merge provenance remain unchanged and digest-checked; no final-HEAD
  equality or source-digest exception is introduced. Existing Linux exact wiring and all Tier-A
  goldens remain unchanged. macOS/other targets retain the 1e-12 aligned band, with macOS-arm64
  unqualified until M06-PR02. No arbitrary-input, mathematical, whole-executable or Sim qualification,
  runtime/API/state change, dependency change or publication follows.
  Admission with the reviewed selected source boundary uses run 37382761120, preserving its synthetic
  merge identity and eight capture files verbatim, with exactly all 35 enumerated paths/digests
  verified and no bound-source changes. This boundary is not the full compiled dependency closure;
  PC-037 remains an observed-output claim over the pinned corpus, targets and toolchain.
  The earlier receipt remains historical; the ordinary current-qualification test validates the
  newly admitted receipt without a final-HEAD identity requirement or source-map bypass.
- Revision 13, 2026-09-20: owner explicitly chose host-envelope enforcement of compiled-build and
  deployment qualification before snapshot decoding; no OCE build token is introduced. Bounded
  implementation/evidence promotes PC-038 for same-loaded-executable continuation only. Format and
  execution ABI advance to 2 for missing IO compatibility determinants; HostTick v1 and the 15-class
  placement policy remain unchanged. Public portability inspection, baseline/classification and
  authority projection change together. The traceability checker advances its accepted revision and pending
  evidence paths without relaxing earlier sentinels. Revision-1 snapshots intentionally refuse;
  rollback/cold-start policy is host-owned. No replay design, cross-release migration, dependencies,
  CI policy, downstream qualification, host security service or publication is added.
- Revision 14, 2026-09-20: owner selected a single canonical exact per-accepted-frame replay record,
  host-owned ordered envelopes and optional snapshot sidecars. Bounded decoding, independent byte
  construction, hostile mutations, exact stateful continuation and streamed allocation evidence
  promote PC-039 only in that scope. New facade items, public baseline/classification and the
  traceability revision/pending evidence paths advance together; existing contraction sentinels
  remain. Receipt capture now retains accepted inputs; record-capture refusal does not undo execution.
  No Engine replay method, second evaluator, sequence container, tolerance, embedded snapshot, build
  token, dependencies or state/profile revision changes. Cross-architecture replay-byte artifacts
  and real downstream qualification remain pending; the existing strict-bit evidence is not rewritten.
- Revision 15, 2026-09-20: owner froze fail-closed, no-N-1 candidate compatibility. Retained directed
  evidence, source/history identities, hostile checker controls and isolated host fallback fixtures
  promote PC-040 only to that policy. The historical source build is reproducible but unqualified;
  absent producers are not labeled decoder refusals. Current runtime/API, package version, formats,
  dependencies, workflows, strict-bit guard and downstream pins remain unchanged. No publication,
  migration, cross-build restore, M06 ratification or downstream equipment qualification follows.
- Revision 16, 2026-10-26: editorial only (issue #359). Open Control Sim was discontinued, so the
  Sim downstream role and the M05-PR07 Sim adoption note are removed; Library, Studio and Edge keep
  their roles. Historical Sim inventory statements and the PC-037 limitation stay. No requirement,
  status, owner, grounding, evidence link, runtime, API or downstream pin changes. The traceability
  checker advances its accepted revision only.
- Revision 17, 2026-11-08: owner retired the compatibility records pre-1.0 (GitHub #388). The
  public surface baselines, their classification, the package publication record, the retained
  release matrix and the dated stability snapshot are deleted; a surface baseline returns at 1.0.
  PC-002 is narrowed to what is enforced (the facade, compile-time refusal of retired names, the
  private-or-registry-ready closure); the per-crate support roles lived only in the deleted
  records and are no longer claimed. PC-003, PC-028 and PC-035 now cite the facade compiler
  controls; PC-040 keeps the current/current refusal policy on the host refusal tests alone. The
  release-gate nightly toolchain and its surface steps are removed. No runtime, API, state bytes,
  catalog, HostTick or golden changes. The traceability checker advances its accepted revision.
- Revision 18, 2026-11-08: the engine is pure (GitHub #390). `Engine` loses its storage type
  parameter, `with_store`, `store()` and the three load-time storage calls; `oce-api` no longer
  depends on `oce-store` or `oce-store-mem`, and load returns a plain-data `LoadedModel` beside its
  report. PC-005 now claims no external load effect instead of distinguishing Store
  transactionality; PC-014 drops the load-time Store validation note and cites the facade
  storage-isolation tests and `check-default-no-db.sh` pass 4 beside corpus purity; PC-008, PC-013,
  PC-019, PC-020, PC-027, PC-030 and PC-035 replace Store wording with storage-port wording.
  Evidence links follow renamed tests; the Store-refusal, residual-handle and Store-call-count
  tests are removed with the behaviour they covered, PC-016 and PC-027 cite remaining tests of the
  same claims, and PC-028 cites the adapter-free port of the filtered-inventory refusal test. The
  diagnostics schema advances to revision 3; state bytes, catalog, HostTick and goldens are
  unchanged. The traceability checker advances its accepted revision.
- Revision 19, 2026-11-08: new requirement PC-041 for the OCEB compiled-schedule blob (GitHub #438,
  issue #400), approved by the owner's delegate for the review; affected owner Execution
  maintainers. It claims canonical, cross-architecture and cross-codegen identical bytes, decoding
  in `oce-graph` under the exact same engine version only, and typed refusal without panics, with a
  trusted-semantics, hostile-memory trust model and a documented peak-allocation ratio. No existing
  requirement, status, owner or evidence link changes; state bytes, catalog, HostTick and goldens are
  unchanged. The traceability checker advances its accepted revision.
- Revision 20, 2026-11-08: the HostTick v1 frame driver moves from `oce-api` into `oce-graph`
  (`oce_graph::frame`, GitHub #441, issue #401), and the `no_std` blob execution entry calls it.
  Grounding and evidence: PC-006's core link and PC-034's shared-core link now point at the core driver,
  and PC-041's two dual-path evidence links follow their tests' new lines in the extended
  dual-path file (same test names, now also covering the core driver, the blob entry and refusal
  parity). PC-041's limitation adds that a decoded blob executes through the one core driver via
  `oce_graph::blob::Executable`; the frame driver is still not part of the blob's bytes. No
  requirement, status or owner changes; behaviour, refusal order, state bytes, replay records,
  catalog and goldens are unchanged. The traceability checker advances its
  accepted revision.
- Revision 21, 2026-11-08: the bare-metal gate cell and firmware image (GitHub #449, issue #402).
  PC-041's limitation replaces "CI does not yet execute the blob on a bare-metal target" with the
  bounded evidence that now exists: a firmware image runs one golden through the `no_std` entry,
  built per PR for `thumbv7em-none-eabihf` and `riscv32imac-unknown-none-elf` within a size budget,
  with its run code tested on the host against every golden, and executed only by the nightly QEMU
  workflow, outside CI OK, never on silicon. PC-041 gains a grounding link to the bare-metal cell
  and two evidence links to the firmware crate's host tests. The firmware image is the
  workspace's third private member, so PC-002's two package-validator evidence links follow their
  tests two lines down (the private set and the release workflow's byte golden each grew a line).
  No requirement, status or owner
  changes; behaviour, state bytes, catalog and goldens are unchanged. The traceability checker
  advances its accepted revision.
- Revision 22, 2026-11-08: the blob round trip (issue #403). PC-041's limitation adds the bounded
  execution evidence: the decoded blob's outputs, warnings and raw state words equal the facade's
  after every frame of the 46 G36 fixtures, per PR on x86_64, aarch64 and `wasm32-wasip1` under one
  pinned wasmtime, replaying one recorded x86_64 artifact, with no browser or
  `wasm32-unknown-unknown` execution. PC-041 gains grounding links to the round trip and its CI
  legs and evidence links to the suite and its one-bit control; its two dual-path evidence links
  follow their tests six lines down (the dual-path comparison now also ties the new public
  `Engine::state_words` view to the run state). No requirement, status or owner changes; behaviour,
  state bytes, catalog and goldens are unchanged. The traceability checker advances its accepted
  revision.
- Revision 23, 2026-11-09: the canonical content id (issue #470, design note GitHub #471). PC-018
  is reworded: one canonical content id over the loaded graph (SHA-256, `oce:canon1:`) minted only
  by `Engine::content_id`, invariant under re-serialization, reordering and namespace and moved by
  any parameter bit, name, wiring, class or boundary I/O change, with `ExportReport::complete`
  distinguishing a partial export. Its three evidence tests change (the partial-export test checks
  `complete()`, the parameter-edit test is rewritten against `Engine::content_id`, and the
  authored-order test inverts: order no longer moves the id), and the permutation, one-change and
  equal-behaviour tests join. PC-021 names canonical content identity as its own role. PC-036's
  descriptor is revision 2 with a `content` line and two of its tests are renamed with the surface.
  The retired `content_id_complete()`, `content_id()` and `CompleteExportContentId` are removed.
  PC-041 now names a format-2 blob. Blob format 2 and descriptor revision 2 re-bless their goldens; export bytes and every other
  golden are unchanged. The traceability checker advances its accepted revision.
- Revision 24, 2026-11-09: evidence delivery only (issue #502, owner decision of 2026-11-09);
  affected owner Execution maintainers. The determinism matrix's release-codegen cells and its
  debug-against-release comparisons move from the per-PR gate to the release gate, which now runs
  on every merge into `development`; the per-PR gate keeps both architectures in debug codegen.
  PC-041's limitation records where its cross-codegen byte identity is now compared, and that the
  pre-merge release-codegen evidence is the author's local gate run on one host. PC-037 is
  unchanged: all four strict-bit cells and the eight-capture comparison stay per pull request. No
  requirement, runtime behaviour, signature, catalog identity, state byte or golden changed. The
  traceability checker advances its accepted revision.
- Revision 25, 2026-11-09: format and schema revisions reset to 1 (issue #509, owner rulings of
  2026-11-09); affected owners Execution maintainers and Facade maintainers. Every format and
  schema the project defines stays at revision 1 until 1.0.0, with no backwards compatibility: a
  format changes in place and its goldens are re-blessed. Six numbers move to 1: the OCEB blob
  format (PC-041), the state snapshot format and execution-state ABI (PC-038), the compatibility
  descriptor (PC-036), and the diagnostics, assertions and execution-profile descriptor revisions.
  No layout changes. Because the revision fields no longer separate layouts, the workspace version
  moves to 0.5.0 on `development` in the same change, with no release: a blob encoded by release
  0.4.0 is refused by its engine version, and PC-041 and PC-038 gain evidence links to the
  old-layout fixtures. PC-038's limitation records that a snapshot carries no engine version. The
  46 blob goldens, the two descriptor goldens, the content-id pin and the pinned state vectors are
  re-blessed; canonical content ids, the catalog content id, class signature hashes and
  `tools/golden-gen/goldens` are unchanged. The traceability checker advances its accepted revision.
- Revision 26, 2026-11-09: the engine version in the state snapshot header (issue #530, owner
  rulings of 2026-11-09); affected owners Execution maintainers and Facade maintainers. PC-038 is
  reworded: a snapshot names the engine version that wrote it, in six header bytes after the
  execution-state ABI revision, and `EngineStateSnapshot::from_bytes` refuses any other version
  with the new `EngineStateError::EngineVersionMismatch` before it reads the body length, the
  trailer or the body. The execution fingerprint now covers the version bytes, as the trailer
  already covered the header. PC-038's limitation replaces "a snapshot carries no engine version"
  with what the version is and is not: a release version shared with the blob header, not a build
  token, so PC-027's host envelope is unchanged. Of its two old-layout evidence links, the
  structure refusal of the empty-model vector gives way to the unstamped revision-1 fixture (that
  vector is now refused at the version field too) and the format-revision refusal follows its
  test's new line; six engine-version tests join, and its truncation test moves eleven lines.
  State bytes change in place under format revision 1: every snapshot grows by six bytes and the
  three inline state pins are re-blessed. No version bump accompanies it, because `development`
  already carries 0.5.0 and no release wrote the unstamped revision-1 layout; one such snapshot is
  kept as a refused fixture. Blob bytes, canonical content ids, the catalog content id and
  `tools/golden-gen/goldens` are unchanged. The traceability checker advances its accepted
  revision.
- Revision 27, 2026-11-09: traceability and editorial only (issue #531); affected owners Facade
  maintainers and CXF maintainers. The facade migration record is retired, since nothing was
  published to migrate from, and the page is deleted. PC-003's removed-loader grounding moves to
  the compiler controls that refuse the names; PC-028's moves to those controls and the package
  validator; PC-029's moves to the producer-evidence section of the versioned facade contracts.
  The fulfilled-contraction section states the bounded source inspection itself, corrected to
  the tree (three invariant `unreachable!` arms, all in `oce-blocks`; the two the retired record
  listed in the CXF resolver no longer exist), and the typed-identities section points at the
  descriptor contract in place of the retired receipt mapping. No requirement, status, owner,
  limitation, evidence test, runtime behaviour, signature, state byte or golden changed. The
  traceability checker advances its accepted revision and drops the retired page from its
  pending-path list.
- Revision 28, 2026-11-10: evidence delivery only (issue #545, owner decisions of 2026-11-10);
  affected owner Execution maintainers. The run after each merge into `development` is now
  `merge-gate.yml`: the four determinism cells, their debug-against-release and
  cross-architecture comparisons and the Windows cell. The heavy set (the workspace suite in
  debug and release codegen, the doctests, the executed gate script, cargo-deny with advisories)
  runs nightly, on dispatch, on release PRs and on pushes to `main` in `release-gate.yml`, no
  longer on each merge. The local proof before a merge is matched to the lane a change runs, so
  only a change the `determinism` row names owes a release-codegen run. PC-041's limitation
  names the merge gate as the place its cross-codegen byte identity is compared and that
  narrower pre-merge run. PC-037 is unchanged: all four strict-bit cells and the eight-capture
  comparison stay per pull request. No requirement, status, owner, evidence test, runtime
  behaviour, signature, catalog identity, state byte or golden changed. The traceability checker
  advances its accepted revision.
- Revision 29, 2026-11-10: evidence delivery only (issue #556, owner decision of 2026-11-10);
  affected owner Execution maintainers. The determinism matrix's release-codegen cells and its
  debug-against-release comparisons return to the per-PR gate, which runs all four native cells
  on every determinism-lane pull request; `merge-gate.yml` keeps the Windows cell alone, and the
  nightly `release-gate.yml` is unchanged. The local proof no longer has a row that owes a
  release-codegen run. PC-041's limitation records that its cross-architecture and cross-codegen
  byte identity are both compared per pull request. PC-037 is unchanged. No requirement, status,
  owner, evidence test, runtime behaviour, signature, catalog identity, state byte or golden
  changed. The traceability checker advances its accepted revision.
- Revision 30, 2026-12-01: traceability only (issue #846); affected owner Contract maintainers.
  Source citations name an item instead of a line range, which any edit above the cited test had
  moved (GitHub #838 failed the check three times that way). All 124 test links take the test's
  name as their fragment. The 14 line-pinned grounding links become 21 named links: `load_cxf`
  twice, `eval_tick`, `halt`, `content_id`, `complete`, `TrueHoldWithReset`, the facade
  controls' `CASES` list and `check_facade_storage_edges` one for one; PC-015's
  parameter-lifecycle range becomes `halt`, `set_param` and `resume`, and its state-precondition
  range `capture_preconditions` and `restore_preconditions`; PC-004's admission range becomes
  `MAX_CXF_BYTES` and `set_cxf_byte_limit`, and PC-030's those two, `cxf_byte_limit` and the
  pre-parse check in `load_cxf_pipeline`; and the no-DB pass-4 link, which cited a comment header
  with no name, is re-targeted to the `FACADE_STORAGE` pattern pass 4 applies. Two ranges had
  drifted off their items: the evaluator and halt. The checker resolves each name to
  exactly one declaration after blanking comments and literals, refuses a missing or ambiguous
  name and any line-number fragment, and states that it does not tell an ignored or cfg-gated
  test from one that runs. No requirement, status, owner, limitation, evidence test, runtime
  behaviour, signature, state byte or golden changed. The traceability checker advances its
  accepted revision.
- Revision 31, 2026-12-08: wording only (issue #538); affected owners Contract maintainers and
  Facade maintainers. The frame-only facade section states the revision-1 descriptor rule and
  names both complete-frame entry points. The PC-028 source inventory is scoped to `crates/`.
  No requirement, status, evidence test, runtime behaviour or descriptor bytes changed.
- Revision 32, 2026-12-09: evidence delivery only (GitHub #944, issue #903); affected owner
  Execution maintainers. PC-041's limitation now covers `stage_holds` in addition to the 46 G36
  fixtures. The four native determinism cells record its on-grid and off-grid Stage transitions,
  and the native and `wasm32-wasip1` replays compare them with the x86_64 debug recording.
  The G36 catalog stays at 46. No requirement, status, runtime behaviour or existing golden
  changed. The traceability checker advances its accepted revision.
- Revision 33, 2026-12-10: PC-017, PC-039 and PC-041 distinguish executable-local warning
  identity from authored paths (GitHub #523). Affected owners: Facade maintainers and Execution
  maintainers. Exact replay carries the stable cause and index; the blob carries no path map.
- Revision 34, 2026-12-10: Checked becomes the host-facade default (GitHub #968, issue #653).
  Affected owners: Facade maintainers and Execution maintainers. PC-033 records Checked's
  numeric refusal before commit and explicit Reference's in-place execution. PC-034 retains
  one evaluation of the shared equations for an accepted frame. PC-041's blob comparison
  uses explicit Reference on both sides. No snapshot or blob format changes.
- Revision 35, 2026-12-10: PC-017 records the vector selector contract and its exhaustive
  assignment test for issue #523, ruling 4. Affected owner: Facade maintainers. Authors add
  the stable warning code to diagnostic expectations and can select a resolved authored path.
  Receipts record the executable-local index as evidence; it is not a selector.
- Revision 36, 2026-12-12: PC-042 adds process-local run seeds (GitHub #1004, issue #1002).
  PC-011 and PC-020 distinguish a fresh child from continuation and open its startup restore
  window. Affected owners: Facade and Execution maintainers. Hosts may start independent
  runs without repeating a load. No format changes. The traceability checker advances its
  accepted revision.
- Revision 37, 2026-12-15: remove the raw state-word view from `oce-api` (#1068).
  PC-018 and PC-041 retain word-level evidence inside the repository. Facade and Execution
  maintainers own this API change. Hosts use accepted receipts and approved checkpoints or
  snapshots; execution, embedded access and artifact formats do not change.
- Revision 38, 2026-12-16: PC-018, PC-028 and PC-036 evidence follows the approved
  typed I/O inventory design (#1087). Facade and CXF maintainers
  own the change. Bind required inputs separately from opt-in lists; handle endpoint
  loss as an export refusal. Computation identity and runtime revisions are unchanged.
- Revision 39, 2026-12-17: wording only (issue #1197); affected owners Execution and Facade
  maintainers. The execution profile HostTick v1 is renamed EventSettled-v1 in place at revision 1,
  in the compatibility descriptor (`execution-profile:EventSettled-v1`) and every requirement that
  names it. PC-033's evidence link follows its renamed test, now
  `complete_frames_match_the_independent_profile_reference_and_repeat_bit_exactly`; no
  requirement, status or owner changes, no other evidence link changes, and no frame result
  changes. A descriptor of 0.12.0 or earlier now differs in its profile line. The traceability
  checker advances its accepted revision.
- Revision 40, 2026-12-20: wording only (issue #1264); affected owners Execution and Facade
  maintainers. Revision 39's rename is withdrawn: the profile is HostTick v1 again in the
  compatibility descriptor (`execution-profile:HostTick-v1`) and every requirement that names it,
  because no release may carry EventSettled-v1 before event iteration's driver switch (issue
  #1200) lands. PC-033 keeps revision 39's test name; no requirement, status, owner or evidence
  link changes, and no frame result changes. A descriptor of 0.12.0 differs again only in its
  version line. The traceability checker advances its accepted revision.
- Revision 41, 2026-12-24: PC-006 names the four passes of a frame (issue #1212); affected owner
  Execution maintainers. A frame advances the state over the interval that ended, emits, updates
  and commits. The first frame and a frame at the last accepted time have no interval and skip the
  advance. `IntegratorWithReset`, `MovingAverage` and `TimerAccumulating` integrate the input held
  since the last accepted frame, so their outputs, state words and blobs change; the other
  continuous classes follow in #1213 and #1214. PC-006 gains two evidence links, to the order of the
  passes and to a repeated time. No status or owner changes. The traceability checker advances its
  accepted revision.
- Revision 42, 2026-12-24: PC-006 names the two classes that do not advance and commit yet (issue
  #1213); affected owner Execution maintainers. `Derivative`, `LimitSlewRate` and `Ramp` now respond
  exactly to the input held since the last accepted frame, so their outputs, state words and blobs
  change; `PID` and `PIDWithReset` follow in #1214. No requirement, status, owner or evidence link
  changes. The traceability checker advances its accepted revision.
- Revision 43, 2026-12-25: PC-006 no longer names an exception to the four passes (issue #1214);
  affected owner Execution maintainers. `PID` and `PIDWithReset` respond exactly to the error held
  since the last accepted frame, the anti-windup term included, so their outputs, state words and
  blobs change, and the integral is stable behind a limit at any frame period. No requirement,
  status, owner or evidence link changes. The traceability checker advances its accepted revision.
- Revision 44, 2026-12-25: PC-038's snapshot holds an identity of its program instead of the program
  manifest and a key with every value (issue #1261); affected owners Execution and Facade
  maintainers. Every program difference that a restore refused is refused still, now as
  `ProgramMismatch`; the names of what differs come from `Engine::program_manifest`, which a host
  exports and compares. Snapshot bytes change in place at revision 1, and the previous layout is
  refused with a typed error, under this build's version too. The limitation and the grounding name
  the identity, three evidence links are added and one follows its renamed test. No status or owner
  changes. The traceability checker advances its accepted revision.
- Revision 45, 2026-12-25: PC-038's snapshot carries the frame period a host declared for its engine
  (issue #1314); affected owners Execution and Facade maintainers. The field takes the eight bytes that
  revision 44 reserved, so the layout keeps its length, and a snapshot of an engine without a period
  keeps its bytes. Both restores refuse another period, for every program, before they compare the
  program identities. The limitation names the period and one evidence link is added. No requirement,
  status or owner changes. The traceability checker advances its accepted revision.
- Revision 46, 2026-12-30: traceability only (issue #1464); affected owner CXF maintainers. The
  evidence links of PC-018 cite the tests that two of its tests were split into, four each, over
  the same documents and changes. No requirement, status, owner, limitation or grounding text
  changes. Two changes had no record of their own. #1380 (a8768720, 2026-12-26) added the grounding
  link `set_params` to PC-015. #1488 (c77d241e, 2026-12-30) pointed PC-040's grounding link at the
  heading of the host fallback checklist, added the note on the grounding SHA, and reworded the
  sections below the requirements. The traceability checker advances its accepted revision.
