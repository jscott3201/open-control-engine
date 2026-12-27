# Release scope

These guides target **Engine {{version}}**, commit **{{commit}}**.
Use the [matching checkout](install.md).
There is no crates.io installation, release schedule or support commitment.

## What you can use today

Run local checks and verification with `oce`, or embed the synchronous Rust
facade. The engine accepts a [supported CXF subset](../cxf-composite-subset.md),
not arbitrary Modelica source. See [CDL coverage](../cdl-coverage.md)
for class-level detail. An example passing isn’t a claim of full standard
conformance or equipment qualification.

In Engine 0.14.0, averages, integrators,
accumulating timers, ramps and PID loops
[hold each input over its frame](../execution-profile.md#inputs-held-between-frames)
and answer it exactly. A host can declare its frame period, and verification also runs in
Checked execution. Engine 0.13.0 added helpers for the host:
[nominal frame instants and the frame-continuity flag](../host-responsibilities.md#frame-continuity-is-host-computed),
the model time of the last accepted frame and a schema for binding requests.
Engine 0.12.0 added
[ordered semantic records and inventory reports](../README.md#inspect-the-interface)
and [offline binding decisions](../README.md#choose-a-site-point).
A matching execution ID does not establish which sensor serves the equipment.
The host verifies site facts, converts values and enforces safety policy. Python
and WebAssembly bindings are paused until after the facade pass planned for 0.19.0
([roadmap](../status-and-roadmap.md)).

## Changing versions

Read the [changelog]({{file: CHANGELOG.md}}) before upgrading.
**Upgrading from 0.13.0:** rebuild compiled blobs from source, start with fresh state and
rerun the verification. Content IDs stay, and every receipt ID changes. A matching format revision alone
doesn’t make artifacts interchangeable. See the
[state compatibility chapter](../state-compatibility.md).

Follow the [migration checklist](../status-and-roadmap.md#move-from-0130-to-0140)
for changed results, refused state and bundles, Rust code, binding requests and
replay records.
