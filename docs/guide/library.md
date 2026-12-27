# Library and ontology

The [Open Control Library](https://github.com/jscott3201/open-control-library) supplies rules and test cases.
The engine runs their graphs. The
[Open Control Ontology](https://github.com/jscott3201/open-control-ontology)
describes extensions to Brick vocabulary used to identify points. You don’t
need an ontology server to execute a frame.

## Read a rule before mapping points

Open the [AHU-0016 rule card]({{library.file: faults/ahu/AHU-0016/card.md}}).
This example checks whether heating and cooling **commands** overlap.
Work backwards from that question:

* Find both commands on the same air handler. Valve position feedback answers
  a different question. If two commands could match, resolve the ambiguity
  before running the rule.
* Compare the source units with the card. A fraction of 0.6 becomes 60 percent,
  not 0.6 percent. Show a verdict only while every
  condition on the card holds.
* Use the card’s test cases to understand when a fault is expected. A passing
  test does not show that a physical valve moved.

## Compare evidence

Follow the [bundle walkthrough]({{file: README.md}}#verify-a-library-bundle)
for the exact library revision, content ID and networked fetch command. The
revision selects the files; the ID selects the graph.

* Library: [{{library.tag}}](https://github.com/jscott3201/open-control-library/tree/{{library.commit}})
* Graph: `oce:canon1:6178acd87dbc5ff9e5df103dc8b20f95f96630020c857c31c65a3ae3713fd9dc`

Distinguish the
downloaded receipt’s engine version from a new verification on your engine.
Use the [library verification procedure]({{library.file: SCHEMA.md}}#verification)
if you need the original environment.

For this pin, expect seven scenarios to pass, 216 instants checked
over 217 frames and three mutants caught. The downloaded receipt records engine
0.14.0. Verifying again on another engine version records that version, so the receipt
ID differs. These results cover the tagged bundle, not Library development or a
particular site. Before you judge a building, read the
[host duties of Library v0.4.1]({{library.file: docs/releases/v0.4.1-host-duties.md}}):
some rules give no verdict until the site has entered its own values.

## Decide which point to use

Try the [offline binding exercise](../README.md#choose-a-site-point).
It uses a separate synthetic damper, a pinned equipment hierarchy and a request
with site facts. Compare an eligible selection (exit 0), a missing domain
(exit 1, completed refusal) and a malformed request (exit 2, no result).
Inspect [plan lifetime and revalidation]({{file: crates/leverage/oce-bind/README.md}}#host-lifecycle)
before reusing a decision.

Checking provenance, refreshing site facts and approving use remain
[host responsibilities](design.md).
