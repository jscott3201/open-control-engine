#![forbid(unsafe_code)]
//! `oce-diag` — the **shared diagnostic vocabulary** for the Open Control Engine's ingest path.
//!
//! `oce-cxf` (the CXF Layer-A→B resolver, which raises resolve-time structural diagnostics),
//! `oce-validate` (the authoritative deep load-conformance gate) and `oce-graph` (whose schedule
//! construction refuses algebraic loops) report problems as
//! [`Diagnostic`]s drawn from one [`Severity`]/[`DiagCode`] vocabulary. Sharing the vocabulary is
//! deliberate: `oce-api`'s `LoadReport.warnings` and the resolver's report are then the **same**
//! shape, so a host never juggles two diagnostic
//! dialects, and CXF resolve diagnostics flow into the validator's output without translation.
//!
//! This is a **Group A** leaf crate with **zero dependencies** (std only): a [`Diagnostic`] is
//! plain reportable data, not an `Error` type — the owning crates wrap `Vec<Diagnostic>` in their
//! own error/report enums. Diagnostics carry an optional `subject` IRI (the connector/instance a
//! problem concerns) so a host can navigate back to the offending CXF node.
//!
//! **Ordering is the producer's responsibility, not this type's.** `oce-diag` imposes no order on
//! a `Vec<Diagnostic>`; a deterministic order (e.g. `oce-validate` emitting in `ConnectorId.0`
//! ascending order per the plan §2 determinism rule) is achieved by the producing crate iterating
//! its own arena in order — `Diagnostic` deliberately carries only a string `subject`, never a
//! structured connector id, so this crate stays a zero-dependency leaf (no `oce-model` dep).
//!
//! Beside the vocabulary it holds what every producer needs to keep a refusal a bounded answer:
//! [`DiagnosticList`], a list held to [`MAX_DIAGNOSTIC_TEXT_BYTES`] of message and subject text
//! that closes with one [`DiagCode::ResourceLimitExceeded`] error (issues #695 and #726), and the
//! quoting its closing error and the producers' messages share: [`identifier_excerpt`] and
//! [`reader_text_excerpt`] include the marker within the field limit, and [`visible`] escapes
//! each CXF invisible character ([`is_cxf_invisible`]).

use std::fmt;
use std::sync::Arc;

mod diagnostic_list;
mod quoting;
mod replaced_value;

pub use diagnostic_list::{DiagnosticList, MAX_DIAGNOSTIC_TEXT_BYTES};
pub use quoting::{
    EXCERPT_BYTES, FORMAT_RANGES, IDENTIFIER_BYTES, identifier_excerpt, is_cxf_invisible,
    is_format, is_format_or_control, quoted_identifier, reader_text_excerpt, visible,
};
pub use replaced_value::ReplacedValue;

/// How severe a [`Diagnostic`] is. Only [`Severity::Error`] fails a load; warnings and info are
/// advisory (e.g. `displayUnit` divergence is a should-warning per §7.10, never a hard error).
///
/// Deliberately exhaustive (#367): a new severity needs an explicit load and authoring policy.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Severity {
    /// A hard `shall`-level violation: the load fails.
    Error,
    /// A `should`-level advisory: the load succeeds, the host is informed.
    Warning,
    /// Purely informational provenance (e.g. a tolerated bridge/normalization).
    Info,
}

impl Severity {
    /// Whether this severity fails a load (only [`Severity::Error`] does).
    #[must_use]
    pub fn is_error(self) -> bool {
        matches!(self, Severity::Error)
    }

    /// A stable lowercase label (`"error"`/`"warning"`/`"info"`).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "info",
        }
    }
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A stable, machine-checkable diagnostic code shared across the ingest path. Each maps to a
/// stable kebab-case string ([`DiagCode::as_str`]) for tests, logs, and host display.
///
/// `#[non_exhaustive]`: more codes are added as later ingest passes land; matching from outside
/// this crate must include a wildcard arm.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[non_exhaustive]
pub enum DiagCode {
    // --- Resolve-time `shall`-errors (oce-cxf, doc 04 §9.1) ---
    /// Two `@graph` nodes share an `@id` (§9.1.1). Distinct IDs can still collide in
    /// the flattened local namespace; see [`DiagCode::ArrayFlattenCollision`].
    DuplicateId,
    /// A connector node in a CXF document has no authored `@id`.
    MissingConnectorId,
    /// An `@id` referenced by an edge / `hasInstance` / `containsBlock` / `isConnectedTo` /
    /// `isOfDataType` is absent from both the document and the libraries (§9.1.2).
    UnresolvedReference,
    /// An instance's class IRI did not resolve to a registered block class (§9.1.3): a class the
    /// engine does not implement, such as `CDL.Reals.PID`, or one it cannot tell from the
    /// document. An instance of an extension-block class whose definition the document does not
    /// carry is such a class. A node the document itself marks as an extension block never
    /// reaches the class lookup: it is refused first, with
    /// [`DiagCode::ExtensionBlockUnsupported`]. A type that names no class, its fragment after
    /// the last `#` empty once the `Buildings.Controls.OBC.` package is taken off
    /// (`http://example.org#`), is refused with this code at import too (issue #612).
    ClassNotFound,
    /// The document contains a CDL extension block (OBC §7.13 and §8.7), whose behaviour is a
    /// Functional Mockup Unit; the engine does not execute FMUs, and FMI is out of scope before
    /// 1.0. Raised by the `oce-cxf` resolver, before composite lowering, for every active node
    /// that is typed `S231:ExtensionBlock` (at any position of its `@type` list; the class in the
    /// S231 namespace only, `http://data.ashrae.org/S231#`, in any spelling that expands to it or
    /// as the compact `S231:` form of a document that binds no `S231`), carries
    /// `S231:hasFmuPath` (whose domain is `ExtensionBlock`), or whose `@type` names such a node of
    /// the same document, wherever it sits: the root, a child at any depth, or a node no
    /// `containsBlock` edge reaches. A class named `ExtensionBlock` in another namespace is an
    /// ordinary class. Subject = the node's `@id`. The resolve ends with this refusal, so it
    /// replaces the follow-on diagnostics lowering would raise for the same node
    /// (`class-not-found` for a leaf, `composite/root-count` for an extension-block root), and
    /// nothing lowering or a later stage would find is reported for the document beside it. A
    /// node pruned by a false conditional guard is not refused; a class definition the document
    /// carries is, even when every instance of it is pruned.
    ExtensionBlockUnsupported,
    /// An overlay node's trailing `.member` did not match a member of the owning instance (§9.1.4).
    OverlayTargetNotFound,
    /// Two members share a name in an instance's flattened namespace (§9.1.7): for example,
    /// `u[1]` generates `u_1` beside a parameter named `u_1`. Literal port and parameter
    /// names must also remain distinct in this namespace.
    ArrayFlattenCollision,
    /// A parameter binding could not be ground to a literal in `Ground` mode (§9.1.8) — e.g. an
    /// `oce-expr` evaluation failure or an unresolved symbol, or a typed literal whose datatype
    /// is not `http://www.w3.org/2001/XMLSchema#` followed by a name the engine reads (`double`,
    /// `float`, `decimal`, `integer`, `int`, `long`, `boolean`), written in full (issue #612).
    /// An evaluation failure includes `==` or `<>` on a Boolean, String or Real operand (issue
    /// #1186) or between values of two enumeration types (issue #1192), which the evaluator
    /// refuses naming the operator and both operand kinds or types.
    GroundingFailed,
    /// A declared enumeration type is outside the source-pinned closed-world registry.
    UnknownEnumType,
    /// A declared enumeration literal is not a member of its source-pinned type.
    UnknownEnumLiteral,
    /// A profile supplied a numeric stand-in where a canonical enum literal is required.
    EnumIntegerStandin,
    /// A conditional guard reads a bare name its owner's load-time scope does not ground: a name
    /// the owner does not declare (a connector, `time`, a class parameter left to its default,
    /// since a guard reads no class default), or a parameter it declares with no scalar value at
    /// load (an array, one with no value, one that did not ground), the message saying which.
    /// One finding per occurrence of the name.
    ConditionalGuardUnknownParameter,
    /// A conditional guard the engine cannot decide (issue #1156): it is missing, does not parse
    /// (an `if` expression, a function outside CDL's Table 7.2, a parse bound), reads a dotted
    /// name that is no known enumeration literal (such as another block's connector), compares
    /// values of two enumeration types, evaluates to something other than a Boolean scalar, or
    /// fails to evaluate. Failing to evaluate includes `==` or `<>` on a Boolean, String or Real
    /// operand (issue #1186) or between two enumeration types (issue #1192): the message names
    /// the operator and both operand kinds or types.
    ConditionalGuardUnsupported,
    /// A declared root boundary output whose every connection was dropped because its other end
    /// is an inactive conditional node; an active output of a nested composite whose every
    /// interior driver was (issue #849); or an active input of a nested composite whose every
    /// driver outside it was (issue #855). The subject is that output or input. CDL §7.7.4
    /// removes a disabled conditional instance together with its connections and assumes the
    /// block upstream of an output is present, so the port would hold no value; Modelica's
    /// balanced-model rule holds a nested component's outputs to an equation inside it and its
    /// inputs to a connection outside it. A nested port that never had a driver is not refused
    /// with this code. Any other connection with an inactive end is dropped, not refused, after
    /// its active end is checked (issue #837).
    InactiveConditionalNode,
    /// A connector/component required by the active conditional variant is missing.
    MissingActiveConditionalNode,
    /// `isReplaceable=true` or an unevaluated `conditionalExpression` survived into `Ground` mode
    /// (unresolved polymorphism; §9.1.9).
    UnresolvedPolymorphism,
    /// A construct outside the CDL elementary subset appeared (rejected pre-build; exit #2).
    NonSubsetConstruct,
    /// A block's port list did not bind every declared port on that side exactly once. Each
    /// entry must name the port or use `in{k}` / `out{k}` on its own side at its own index.
    PortNameMismatch,
    /// The JSON-LD document was structurally malformed for CXF (e.g. missing `@graph`, bad shape).
    MalformedDocument,
    /// An instance's `S231:hasInstance` member list disagrees with the node's own declared
    /// interface routes: a class-declared name rides the list while no
    /// `hasInput`/`hasOutput`/`hasParameter`/`hasConstant` route of the node declares it
    /// (Warning — the shape is legal CXF), or one parameter name carries different values on
    /// the two routes (Error — two values for one name state a contradiction). Compared
    /// one-directional, list minus own, over names the resolved class declares.
    ConflictingInterfaceDeclaration,
    /// A root-declared boundary output's IRI is also an existing connector identity — the same
    /// name would answer as two different points (subject = the declared IRI). Two authored
    /// forms produce it: the root's `hasOutput` referencing a child instance's port node, and
    /// one IRI listed in both the root's `hasInput` and `hasOutput`. Refused at load: the
    /// identity-level analogue of [`DiagCode::SingleAssignment`]'s value-level refusal.
    BoundaryOutputShadowsConnector,
    /// An identity token — a node `@id` or a followed structural reference — or a typing token
    /// has no canonical absolute form. Three routes refuse: the token carries no declared
    /// `@context` prefix and no valid RFC 3986 scheme, or a valid scheme whose remainder is empty
    /// or whitespace-bearing (`ab:`, `ab:c d`); its first `:` is followed by `//` — never
    /// CURIE-expanded, even under a declared prefix — and it has no valid scheme
    /// (`2024://x` with `2024` bound); or its declared prefix expands to a joined IRI
    /// failing the same remainder rule (a whitespace-bearing suffix, `ex:c d` with `ex`
    /// bound). The document declares no `@base` to resolve the token against, so it cannot
    /// be expanded to the canonical absolute IRI that keys the model (doc 04 R-3). The
    /// no-`@base` clause holds by construction:
    /// context-shape validation runs before slot expansion, and a document declaring `@base`
    /// is refused there as [`DiagCode::NonSubsetConstruct`] before this code can fire.
    ///
    /// A typing token, a node's `@type` value or its `isOfDataType` reference, is refused with
    /// this code on the same routes (issue #636, owner ruling of 2026-12-01): a bare class path
    /// such as `CDL.Reals.Add`, a word, a prefix that is no scheme and that nothing binds (`2024:x`,
    /// `:x`), a first `:` followed by `//` under a prefix that is no scheme, bound or not
    /// (`2024://x`), or whitespace anywhere in it, surrounding whitespace included. A more
    /// specific refusal of the same token wins, one diagnostic a token: a CXF invisible
    /// character in it, an S231 term or look-alike once its surrounding whitespace is trimmed, a
    /// namespace mismatch ([`DiagCode::VocabularyNamespaceMismatch`]), or a term the S231
    /// vocabulary does not hold. An absolute typing token that names nothing keeps its no-match
    /// paths ([`DiagCode::ClassNotFound`], [`DiagCode::UnresolvedReference`]).
    ///
    /// A typed literal's datatype, the `@type` of a value object under `S231:value`, `S231:min`,
    /// `S231:max`, `S231:nominal`, `S231:unit`, `S231:quantity` or `S231:displayUnit`, is refused
    /// with this code too when it is no absolute IRI (issue #612): `"double"`, `"2024:double"`,
    /// an empty datatype or one with whitespace in it. A value's datatype was read by its last
    /// `#` or `/` segment, so such a literal grounded as if it named an XML Schema type. The
    /// datatype is never expanded against the `@context`; it is held to absolute form as
    /// written, and an absolute one that is no exact XML Schema IRI is
    /// [`DiagCode::GroundingFailed`].
    RelativeIri,
    /// The document spells the S231 vocabulary in a namespace other than the one this engine
    /// reads, `http://data.ashrae.org/S231#`: its `@context` binds the `S231` prefix to another
    /// IRI, binds any prefix to the namespace this engine wrote before release 0.5.0, a node keys
    /// a modeled property by its full IRI in that namespace or in the `https:` spelling of either,
    /// a node's `@type` or `isOfDataType` is a full IRI in that earlier namespace (a type is
    /// otherwise read by its trailing term, so it would be read through the namespace), or a
    /// node's `@type` names the class `ExtensionBlock` in the `https:` spelling of either (that
    /// class is read only in the S231 namespace, so it would be read as an ordinary class). A
    /// `@type` or `isOfDataType` that only resembles the S231 namespace is refused the same way,
    /// whatever its term (issue #636): one in a near miss of it (the scheme, the host or the
    /// path in another letter case, a default port, `https:`, a missing, repeated or wrong
    /// separator) or written with the prefix `S231` in another letter case that the `@context`
    /// does not bind. The message names the IRI found and the IRI expected (subject = the
    /// `@context` term, or the node carrying the key or the type). Refused at load: nothing reads
    /// a document in another namespace.
    ///
    /// The same code refuses the QUDT schema property `hasUnit`, which the engine reads as a
    /// unit in `http://qudt.org/schema/qudt#` and `http://qudt.org/schema/qudt/`, keyed in a
    /// near miss of either (the `https:` spelling, the scheme or the host in another letter
    /// case, a default port, a missing, repeated or wrong separator, the path in another letter
    /// case with any of those) or in the QUDT unit vocabulary, in any letter case there (issues
    /// #675 and #830). The message names the namespace as written and the two read (subject =
    /// the node carrying the key). Passing the key through would leave a declared unit unread.
    VocabularyNamespaceMismatch,

    // --- Validate-time `shall`-errors (oce-validate, the deep gate) ---
    /// An input's in-degree was not exactly 1 and it is not an external boundary input
    /// (§9.1.5 / §7.10).
    SingleAssignment,
    /// A connection endpoint or declared boundary-output source has the wrong direction (§9.1.6).
    DirectionMismatch,
    /// A connection joined connectors of different value types — no implicit coercion (§9.1.6).
    TypeMismatch,
    /// A connector's declared value type disagrees with its block class's signature port kind
    /// (§7.8 / AD-8) — distinct from [`DiagCode::TypeMismatch`] (which is connection-endpoint
    /// scoped): this is a connector-vs-block-signature mismatch the resolver cannot catch because
    /// it derives the connector type independently of the class.
    PortKindMismatch,
    /// Connected cluster members declared different units or quantities — §7.10 hard error.
    UnitQuantityMismatch,
    /// Connected cluster members declared different `min`/`max` bounds — §7.10 R13.1
    /// hard error (the bound analogue of [`DiagCode::UnitQuantityMismatch`]).
    BoundMismatch,
    /// A Real connector or boundary declaration carries a NaN or infinite `min`, `max` or
    /// `nominal`. A NaN bound would admit no value at all (every comparison with NaN is false),
    /// so the model would load and then refuse every frame; the load is refused instead.
    NonFiniteBound,
    /// A connector or boundary declaration's `min` exceeds its `max`, or a boundary input's
    /// declaration and the child inputs it drives combine to such a range (issue #378). The
    /// domain is empty, so the model would load and then refuse every frame; the load is refused
    /// instead. `min == max` is legal (one admissible value). An undeclared Integer bound counts
    /// as the CDL Integer default.
    CrossedBounds,
    /// A block instance omitted a parameter that the class requires at build time.
    MissingRequiredParameter,
    /// A block parameter holds a value of a kind its class's catalog type does not admit (a Real,
    /// `2.0` included, on an Integer parameter; a Boolean on a Real one; on an enumeration
    /// parameter anything but a qualified member of that enumeration: an ordinal, a string,
    /// another enumeration's member), which the block would otherwise have replaced with its
    /// default or read as another value (issue #734, rulings R1 and R2). Raised by the load gate for every parameter the catalog types, and by the CXF
    /// resolver on a composite parameter whose value is not of its declared `S231:isOfDataType`
    /// (issue #735).
    ParameterKindMismatch,
    /// One block instance carries the same raw parameter name more than once.
    DuplicateParameter,
    /// A block instance binds a parameter name its registered class does not declare (issue
    /// #748): neither one of the class's scalar parameters nor an element of one of its arrays.
    /// No block reads such a name, so the value would be dropped and the block would run on its
    /// default; the misspelt `amplitud` of a `Pulse` is the worked example. Raised by the load
    /// gate (subject = the block instance); the message names the parameter and, when one is
    /// within a few edits, the declared parameter it probably meant. An element of a declared
    /// array spelled with a sign or a leading zero is [`DiagCode::NonCanonicalElementName`]
    /// instead, and one at index 0 or past the array's extent is
    /// [`DiagCode::ParameterOutOfRange`]. The authoring layer's stage-1 finding has the same
    /// code.
    UnknownParameter,
    /// A bound parameter spells an element of one of its class's array or matrix parameters
    /// (`k_<i>`, `table_<row>_<col>`) with an index in any form other than the canonical one-based
    /// decimal the CXF import writes: a sign (`table_+1_2`) or a leading zero (`k_01`). Two
    /// spellings of one element would otherwise both reach a block that parses indices as
    /// integers, and the later one in table order would win (GitHub #470).
    NonCanonicalElementName,
    /// A block parameter violates a class-level range or ordering rule, or binds an Integer above
    /// 2^53 in magnitude to a Real parameter. The second is raised by the CXF resolver on the
    /// parameter node (issue #683; for a composite parameter declared Real, issue #735) and by
    /// the load gate: an Integer bound to a Real parameter is held as the Real of the same value,
    /// and past 2^53 a binary64 does not hold every integer exactly, so the document is refused
    /// instead of rounded. Also an enumeration value whose ordinal names no member of its class.
    ParameterOutOfRange,
    /// A parameter holds, or its binding expression produced, a non-finite Real value (`NaN`,
    /// `+inf` or `-inf`), or the value that a block works out from it, or runs on in its place,
    /// overflows. Engine-wide: every Real parameter at every level — root, composite and
    /// leaf declarations, each element of a Real array parameter — must be finite regardless of
    /// class, and load-time grounding refuses any non-finite expression intermediate. Raised by
    /// the `oce-cxf` resolver while grounding (subject = the declaring instance) and by the
    /// `oce-validate` backstop on the flattened graph (subject = the block instance).
    NonFiniteParameter,

    // --- Build-time `shall`-errors (oce-graph schedule construction) ---
    /// Connections form a direct-feedthrough cycle that no state-holding block breaks — an
    /// algebraic loop, forbidden by CDL §7.16. One diagnostic per member connector of one
    /// concrete cycle (subject = the connector's authored identity when it has one).
    AlgebraicLoop,
    /// The connector graph is acyclic, but single-pass atomic block firing still cannot order the
    /// blocks: one of a block's outputs feeds back into an input that the block reads when it fires
    /// but that output does not depend on. Every registered class that can do this is stateless
    /// with mixed feedthrough (`CDL.Routing.*ExtractSignal`, `*VectorFilter`, `*VectorReplicator`,
    /// multi-output `CDL.Reals.MatrixMax` / `MatrixMin`, and `CDL.Reals.PIDWithReset` with
    /// `controllerType = P`, whose `trigger` feeds no output); the model may be CDL-legal. One
    /// diagnostic per member block of one concrete block cycle (subject = the block instance's
    /// authored identity when it has one). Distinct from [`DiagCode::AlgebraicLoop`] because the
    /// members are blocks, not connectors, and the cause is the engine's firing granularity rather
    /// than a connector-level cycle.
    BlockAlgebraicLoop,
    /// The connectors are acyclic under feedthrough and the blocks can be ordered, but a feedback
    /// loop closes through the state of a continuous block (`CDL.Reals.IntegratorWithReset`,
    /// `CDL.Reals.MovingAverage`) with no `CDL.Discrete` block on it. CDL allows such a loop; this
    /// engine refuses it until it solves continuous loops (`docs/design/block-wise-hold.md` §8).
    /// The remedy is a `CDL.Discrete.UnitDelay` or a sampler in the loop. One diagnostic per
    /// listed member connector of one concrete cycle, in cycle order from the state edge's input
    /// (subject = the connector's authored identity when it has one); a cycle longer than
    /// `oce_graph::MAX_CONTINUOUS_LOOP_MEMBERS` lists that many and says how many there are.
    /// Distinct from [`DiagCode::AlgebraicLoop`] because the model is CDL-legal and the cycle
    /// runs through a block's state rather than through feedthrough alone.
    ContinuousLoop,

    // --- Hostile-input resource budgets (any ingest stage) ---
    /// A document or model crossed a documented, deterministic resource budget that bounds
    /// input-derived memory: the per-document array-parameter element budget and its budget of
    /// element-path bytes (`oce-cxf`, issue #710), the bytes `@context` expansion may add to one
    /// document (`oce-cxf`, GitHub issue #709: 8 MiB over every expanded token, an expansion
    /// counted as its length less the token's; the subject is the node the first token that does
    /// not fit is written on), the per-model `[S]` state-word budget or the per-model budget of
    /// words the constructed blocks hold outside their state (both `oce-graph`; GitHub issue #700
    /// for the second). The refusal is typed and happens before the over-budget allocation; the
    /// message names the budget and the requested amount.
    ///
    /// The same code closes a diagnostic list of the `oce-cxf` reader that reached its budget of
    /// text (GitHub issue #695): 8 MiB of messages and subjects, a subject counted for every
    /// diagnostic that carries it. The first diagnostic that does not fit ends the list, and this
    /// error states how many diagnostics were raised and are not listed and names the first of
    /// them, by its code and an excerpt of its subject. It has no subject of its own. It is the
    /// last diagnostic of the reader's list (`CxfError::Validation`, and `OcError::diagnostics`
    /// in the facade); a facade receipt sorts its records by key, where a record with no subject
    /// comes first, so there it is the first import-stage record. It is an error whatever was
    /// left out, so a load is never accepted with warnings missing.
    ResourceLimitExceeded,
    /// One `S231:containsBlock` child — a composite or a leaf block — is listed by more than one
    /// active composite, or more than once by one composite. A CDL component instance has exactly
    /// one parent, so the document is malformed; the lowering refuses the second reach instead of
    /// expanding the shared subtree again (which would duplicate it and, nested, grow the load
    /// exponentially). Subject = the shared child.
    SharedInstance,

    // --- Advisory `should`-warnings (doc 04 §9) ---
    /// Connected cluster members declared divergent `displayUnit`s — non-computational, warning only
    /// (OBC §7.17).
    DisplayUnitDivergence,
    /// An `S231:Analog*` connector was coerced to `Real` (§8.2 coercion policy) — advisory.
    AnalogCoercedToReal,
    /// An unknown `S231:` property key was preserved for forward-compatibility (§9) — advisory.
    UnknownProperty,
    /// A root-declared boundary output's node exists but no internal connector or boundary
    /// input drives it (subject = the declared IRI). Advisory: CDL does not require a top
    /// composite's declared output to be internally driven, but the undriven declaration is
    /// otherwise invisible — it enters no point surface and vanishes from re-export — so the
    /// warning is its only representation.
    UndrivenBoundaryOutput,
    /// A root-declared boundary input's node exists but no connection reads it (subject = the
    /// declared IRI). Advisory: CDL does not require a top composite's declared input to be
    /// read, but the unread declaration is otherwise invisible — it enters neither the frame
    /// contract nor any point surface — so the warning is its only representation.
    UnusedBoundaryInput,
    /// A `CDL.Integers.Stage` instance has `holdDuration = 0` (issue #879). CDL admits the value,
    /// so the load succeeds, but the block's output can then latch for good and stop following
    /// its input, as the pinned `Stage.mo` does in OpenModelica: at `pre_y_start` when `u`
    /// starts above `h` or below `-h`, at the top stage `n`, and at 0 after `u < 0`. At `n = 1`
    /// every change lands on one of them. Raised by `oce-validate`'s parameter pass (subject =
    /// the block instance), once per such instance, for the value as grounded at load: `0.0`,
    /// `-0.0` or an Integer `0`, whether written as a literal or produced by a binding. A
    /// positive hold too small to move the frame clock is refused at frame admission,
    /// not warned at load, when the clock is unknown. This zero-hold warning is advisory.
    StageZeroHold,
    /// A project semantic property is not on a unique active scalar root port.
    SemanticPlacement,
    /// A semantic record is missing a field or has an invalid header or shape.
    SemanticShape,
    /// An embedded semantic object repeats a decoded member.
    SemanticDuplicate,
    /// An embedded string is not valid Unicode JSON text.
    SemanticEncoding,
    /// A known semantic profile violates its closed grammar.
    SemanticProjection,
    /// A planned export would lose imported point identity or source evidence.
    IoIdentityLoss,
    /// Unsupported engineering subject or alias.
    IoPlacement,
    /// Repeated engineering setting.
    IoDuplicate,
    /// Malformed engineering object.
    IoShape,
    /// Engineering value outside its domain.
    IoValue,
    /// Inconsistent engineering requests.
    IoConflict,
    /// Engineering spelling exceeds a byte limit.
    IoLimit,

    // --- Export-time `shall`-errors (oce-cxf exporter) ---
    /// CXF export was requested but the exporter has not landed; the whole operation is rejected,
    /// so the diagnostic's `subject` is `None` — no individual node is at fault.
    ExportUnsupported,
    /// An export subsetting deferral: an enum-carrying block (and, by cascade, its downstream
    /// consumers) was omitted from the emitted document so the enum-free remainder could still
    /// export. NOT an error — the export succeeds with this diagnostic carried out as a warning
    /// (see `oce_cxf::export_with_report`); `export()` discards it.
    ExportDeferred,
}

impl DiagCode {
    /// A stable kebab-case identifier for this code.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            DiagCode::DuplicateId => "duplicate-id",
            DiagCode::MissingConnectorId => "missing-connector-id",
            DiagCode::UnresolvedReference => "unresolved-reference",
            DiagCode::ClassNotFound => "class-not-found",
            DiagCode::ExtensionBlockUnsupported => "extension-block-unsupported",
            DiagCode::OverlayTargetNotFound => "overlay-target-not-found",
            DiagCode::ArrayFlattenCollision => "array-flatten-collision",
            DiagCode::GroundingFailed => "grounding-failed",
            DiagCode::UnknownEnumType => "unknown-enum-type",
            DiagCode::UnknownEnumLiteral => "unknown-enum-literal",
            DiagCode::EnumIntegerStandin => "enum-integer-standin",
            DiagCode::ConditionalGuardUnknownParameter => "conditional-guard-unknown-parameter",
            DiagCode::ConditionalGuardUnsupported => "conditional-guard-unsupported",
            DiagCode::InactiveConditionalNode => "inactive-conditional-node",
            DiagCode::MissingActiveConditionalNode => "missing-active-conditional-node",
            DiagCode::UnresolvedPolymorphism => "unresolved-polymorphism",
            DiagCode::NonSubsetConstruct => "non-subset-construct",
            DiagCode::MalformedDocument => "malformed-document",
            DiagCode::ConflictingInterfaceDeclaration => "conflicting-interface-declaration",
            DiagCode::BoundaryOutputShadowsConnector => "boundary-output-shadows-connector",
            DiagCode::RelativeIri => "relative-iri",
            DiagCode::VocabularyNamespaceMismatch => "vocabulary-namespace-mismatch",
            DiagCode::SingleAssignment => "single-assignment",
            DiagCode::DirectionMismatch => "direction-mismatch",
            DiagCode::TypeMismatch => "type-mismatch",
            DiagCode::PortNameMismatch => "port-name-mismatch",
            DiagCode::PortKindMismatch => "port-kind-mismatch",
            DiagCode::UnitQuantityMismatch => "unit-quantity-mismatch",
            DiagCode::BoundMismatch => "bound-mismatch",
            DiagCode::NonFiniteBound => "non-finite-bound",
            DiagCode::CrossedBounds => "crossed-bounds",
            DiagCode::MissingRequiredParameter => "missing-required-parameter",
            DiagCode::ParameterKindMismatch => "parameter-kind-mismatch",
            DiagCode::DuplicateParameter => "duplicate-parameter",
            DiagCode::UnknownParameter => "unknown-parameter",
            DiagCode::NonCanonicalElementName => "non-canonical-element-name",
            DiagCode::ParameterOutOfRange => "parameter-out-of-range",
            DiagCode::NonFiniteParameter => "non-finite-parameter",
            DiagCode::AlgebraicLoop => "algebraic-loop",
            DiagCode::BlockAlgebraicLoop => "block-algebraic-loop",
            DiagCode::ContinuousLoop => "continuous-loop",
            DiagCode::ResourceLimitExceeded => "resource-limit-exceeded",
            DiagCode::SharedInstance => "shared-instance",
            DiagCode::DisplayUnitDivergence => "display-unit-divergence",
            DiagCode::AnalogCoercedToReal => "analog-coerced-to-real",
            DiagCode::UnknownProperty => "unknown-property",
            DiagCode::UndrivenBoundaryOutput => "undriven-boundary-output",
            DiagCode::UnusedBoundaryInput => "unused-boundary-input",
            DiagCode::StageZeroHold => "stage-zero-hold",
            DiagCode::ExportUnsupported => "export-unsupported",
            DiagCode::SemanticPlacement => "semantic-placement",
            DiagCode::SemanticShape => "semantic-shape",
            DiagCode::SemanticDuplicate => "semantic-duplicate",
            DiagCode::SemanticEncoding => "semantic-encoding",
            DiagCode::SemanticProjection => "semantic-projection",
            DiagCode::IoIdentityLoss => "io-identity-loss",
            DiagCode::IoPlacement => "io-placement",
            DiagCode::IoDuplicate => "io-duplicate",
            DiagCode::IoShape => "io-shape",
            DiagCode::IoValue => "io-value",
            DiagCode::IoConflict => "io-conflict",
            DiagCode::IoLimit => "io-limit",
            DiagCode::ExportDeferred => "export-deferred",
        }
    }
}

impl fmt::Display for DiagCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One diagnostic: a [`Severity`], a stable [`DiagCode`], a human-readable `message`, and an
/// optional `subject` — the IRI of the CXF node/connector the diagnostic concerns, so a host can
/// navigate back to the source.
///
/// ```compile_fail,E0639
/// use oce_diag::Diagnostic;
/// fn rebuild(row: Diagnostic) { let _ = Diagnostic { ..row }; }
/// ```
///
/// ```
/// use oce_diag::Diagnostic;
/// fn inspect(row: Diagnostic) { let Diagnostic { .. } = row; }
/// ```
#[non_exhaustive]
#[derive(Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// How severe this diagnostic is.
    pub severity: Severity,
    /// The stable code classifying this diagnostic.
    pub code: DiagCode,
    /// A human-readable explanation.
    pub message: String,
    /// The subject supplied by the producer, often the offending node or connector IRI.
    /// In reader, validator and export findings, subjects and identifiers fit 512 bytes
    /// before escaping and free text fits 64.
    /// A truncated field ends on a UTF-8 boundary and includes `…` within that limit.
    /// Escaping controls and format characters can then lengthen the displayed text.
    /// Displayed subjects need not be unique.
    pub subject: Option<Arc<str>>,
    // Boxed, because few findings have one and a list can hold a great many findings.
    replaced: Option<Box<ReplacedValue>>,
}

impl Diagnostic {
    /// Construct a diagnostic with an explicit severity.
    #[must_use]
    pub fn new(severity: Severity, code: DiagCode, message: impl Into<String>) -> Self {
        Self {
            severity,
            code,
            message: message.into(),
            subject: None,
            replaced: None,
        }
    }

    /// Construct an [`Severity::Error`] diagnostic.
    #[must_use]
    pub fn error(code: DiagCode, message: impl Into<String>) -> Self {
        Self::new(Severity::Error, code, message)
    }

    /// Construct a [`Severity::Warning`] diagnostic.
    #[must_use]
    pub fn warning(code: DiagCode, message: impl Into<String>) -> Self {
        Self::new(Severity::Warning, code, message)
    }

    /// Construct a [`Severity::Info`] diagnostic.
    #[must_use]
    pub fn info(code: DiagCode, message: impl Into<String>) -> Self {
        Self::new(Severity::Info, code, message)
    }

    /// Attach the IRI of the offending node/connector (builder style).
    #[must_use]
    pub fn with_subject(mut self, subject: impl Into<Arc<str>>) -> Self {
        self.subject = Some(subject.into());
        self
    }

    /// Attach the value that the block does not run on, and the one that it uses (builder style).
    #[must_use]
    pub fn with_replaced(mut self, replaced: ReplacedValue) -> Self {
        self.replaced = Some(Box::new(replaced));
        self
    }

    /// The two numbers of a finding about a value that the block does not run on: the value that
    /// the model gives, and the value that the block uses in its place. `None` for every other
    /// finding. [`Self::message`] names both and the parameter.
    #[must_use]
    pub fn replaced(&self) -> Option<ReplacedValue> {
        self.replaced.as_deref().copied()
    }

    /// Whether this diagnostic is an error (fails a load).
    #[must_use]
    pub fn is_error(&self) -> bool {
        self.severity.is_error()
    }
}

/// The derived text, but `replaced` is shown only on a finding that has it. The text of every other
/// finding is so the same as without the field, and recorded import outcomes stay valid.
impl fmt::Debug for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            severity,
            code,
            message,
            subject,
            replaced,
        } = self;
        let mut text = f.debug_struct("Diagnostic");
        text.field("severity", severity)
            .field("code", code)
            .field("message", message)
            .field("subject", subject);
        if let Some(replaced) = replaced {
            text.field("replaced", replaced);
        }
        text.finish()
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}: {}", self.severity, self.code, self.message)?;
        if let Some(subject) = &self.subject {
            write!(f, " (at {subject})")?;
        }
        Ok(())
    }
}

/// Whether any diagnostic in `diagnostics` is an [`Severity::Error`] — the shared "did the load
/// fail?" predicate, so `oce-cxf` and `oce-validate` agree on pass/fail.
#[must_use]
pub fn has_errors(diagnostics: &[Diagnostic]) -> bool {
    diagnostics.iter().any(Diagnostic::is_error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn severity_error_predicate_and_labels() {
        assert!(Severity::Error.is_error());
        assert!(!Severity::Warning.is_error());
        assert!(!Severity::Info.is_error());
        assert_eq!(Severity::Error.as_str(), "error");
        assert_eq!(Severity::Warning.to_string(), "warning");
    }

    /// Single source of truth for the pin table: expands to both the `PINNED_CODES` list the
    /// test iterates and a wildcard-free `match` over `DiagCode`. In-crate, the match is checked
    /// exhaustively despite `#[non_exhaustive]`, so adding a variant without pinning its string
    /// here — or dropping an entry from this list — fails to compile before any test runs, and a
    /// duplicated entry dies as an unreachable match arm.
    macro_rules! pinned_diag_code_strings {
        ($($variant:ident => $string:literal,)+) => {
            /// Every `DiagCode` variant, derived from the same list as the exhaustive match.
            pub(crate) const PINNED_CODES: &[DiagCode] = &[$(DiagCode::$variant,)+];

            /// The pinned kebab-case string for `code` — the compile-time exhaustiveness guard.
            fn pinned_str(code: DiagCode) -> &'static str {
                match code {
                    $(DiagCode::$variant => $string,)+
                }
            }
        };
    }

    pinned_diag_code_strings! {
        DuplicateId => "duplicate-id",
        MissingConnectorId => "missing-connector-id",
        UnresolvedReference => "unresolved-reference",
        ClassNotFound => "class-not-found",
        ExtensionBlockUnsupported => "extension-block-unsupported",
        OverlayTargetNotFound => "overlay-target-not-found",
        ArrayFlattenCollision => "array-flatten-collision",
        GroundingFailed => "grounding-failed",
        UnknownEnumType => "unknown-enum-type",
        UnknownEnumLiteral => "unknown-enum-literal",
        EnumIntegerStandin => "enum-integer-standin",
        ConditionalGuardUnknownParameter => "conditional-guard-unknown-parameter",
        ConditionalGuardUnsupported => "conditional-guard-unsupported",
        InactiveConditionalNode => "inactive-conditional-node",
        MissingActiveConditionalNode => "missing-active-conditional-node",
        UnresolvedPolymorphism => "unresolved-polymorphism",
        NonSubsetConstruct => "non-subset-construct",
        PortNameMismatch => "port-name-mismatch",
        MalformedDocument => "malformed-document",
        ConflictingInterfaceDeclaration => "conflicting-interface-declaration",
        BoundaryOutputShadowsConnector => "boundary-output-shadows-connector",
        RelativeIri => "relative-iri",
        VocabularyNamespaceMismatch => "vocabulary-namespace-mismatch",
        SingleAssignment => "single-assignment",
        DirectionMismatch => "direction-mismatch",
        TypeMismatch => "type-mismatch",
        PortKindMismatch => "port-kind-mismatch",
        UnitQuantityMismatch => "unit-quantity-mismatch",
        BoundMismatch => "bound-mismatch",
        NonFiniteBound => "non-finite-bound",
        CrossedBounds => "crossed-bounds",
        MissingRequiredParameter => "missing-required-parameter",
        ParameterKindMismatch => "parameter-kind-mismatch",
        DuplicateParameter => "duplicate-parameter",
        UnknownParameter => "unknown-parameter",
        NonCanonicalElementName => "non-canonical-element-name",
        ParameterOutOfRange => "parameter-out-of-range",
        NonFiniteParameter => "non-finite-parameter",
        AlgebraicLoop => "algebraic-loop",
        BlockAlgebraicLoop => "block-algebraic-loop",
        ContinuousLoop => "continuous-loop",
        ResourceLimitExceeded => "resource-limit-exceeded",
        SharedInstance => "shared-instance",
        DisplayUnitDivergence => "display-unit-divergence",
        AnalogCoercedToReal => "analog-coerced-to-real",
        UnknownProperty => "unknown-property",
        UndrivenBoundaryOutput => "undriven-boundary-output",
        UnusedBoundaryInput => "unused-boundary-input",
        StageZeroHold => "stage-zero-hold",
        ExportUnsupported => "export-unsupported",
        SemanticPlacement => "semantic-placement",
        SemanticShape => "semantic-shape",
        SemanticDuplicate => "semantic-duplicate",
        SemanticEncoding => "semantic-encoding",
        SemanticProjection => "semantic-projection",
        IoIdentityLoss => "io-identity-loss",
        IoPlacement => "io-placement",
        IoDuplicate => "io-duplicate",
        IoShape => "io-shape",
        IoValue => "io-value",
        IoConflict => "io-conflict",
        IoLimit => "io-limit",
        ExportDeferred => "export-deferred",
    }

    #[test]
    fn diag_codes_have_stable_unique_strings() {
        // Every code emits exactly its pinned kebab-case string, and all strings are distinct.
        let mut seen = Vec::new();
        for &code in PINNED_CODES {
            let s = code.as_str();
            assert_eq!(s, pinned_str(code), "{code:?} must keep its pinned string");
            assert!(!s.is_empty() && s.chars().all(|ch| ch.is_ascii_lowercase() || ch == '-'));
            assert!(!seen.contains(&s), "duplicate code string {s:?}");
            seen.push(s);
        }
    }

    #[test]
    fn diagnostic_builders_and_display() {
        let d = Diagnostic::error(DiagCode::SingleAssignment, "input has in-degree 2")
            .with_subject("http://example.org#Seq.gt.u2");
        assert!(d.is_error());
        assert_eq!(d.code, DiagCode::SingleAssignment);
        assert_eq!(
            d.to_string(),
            "[error] single-assignment: input has in-degree 2 (at http://example.org#Seq.gt.u2)"
        );

        let w = Diagnostic::warning(DiagCode::DisplayUnitDivergence, "degC vs K");
        assert!(!w.is_error());
        assert_eq!(w.subject, None);
        assert_eq!(
            w.to_string(),
            "[warning] display-unit-divergence: degC vs K"
        );
    }

    #[test]
    fn has_errors_predicate() {
        let none: Vec<Diagnostic> = Vec::new();
        assert!(!has_errors(&none));

        let warnings_only = vec![Diagnostic::warning(DiagCode::DisplayUnitDivergence, "x")];
        assert!(!has_errors(&warnings_only));

        let with_error = vec![
            Diagnostic::info(DiagCode::ClassNotFound, "bridged"),
            Diagnostic::error(DiagCode::TypeMismatch, "Real vs Integer"),
        ];
        assert!(has_errors(&with_error));
    }
}
