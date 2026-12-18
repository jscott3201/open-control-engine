// Event-iteration pilot (issue #1193). Shows which event iteration a reset shows in: an
// IntegratorWithReset(k = 1, y_start = 5) integrating u = 0, with y_reset_in = 1 and trigger =
// Change(x), and a TriggeredSampler on its output fired by the same trigger, with nothing else in
// the model. x is a Boolean pulse that rises at 0.75, 3.75 and 6.75 s and falls at 2.25, 5.25 and
// 8.25 s. The specification applies a reinit at the end of the iteration that fires it, so a
// sampler fired by the same trigger captures the value from before the reset (section 3).
// The same blocks are row G of EventIterationPilot, beside the other rows' events.
// Cited by docs/design/event-iteration.md section 3 ("A reset shows one pass after its trigger"),
// section 10 (the synthetic reset models; this is the first of them, the one marked section 13),
// the Decisions table (D5) and section 13 (row G).
model ResetPassPilot
  "IntegratorWithReset reset by Change(x), and a TriggeredSampler on its output fired by the same trigger: which iteration a reset shows in (event-iteration note, sections 3 and 13, row G; decision D5)"
  package L = Buildings.Controls.OBC.CDL.Logical;
  package D = Buildings.Controls.OBC.CDL.Discrete;
  package R = Buildings.Controls.OBC.CDL.Reals;
  L.Sources.Pulse x(width=0.5, period=3, shift=0.75) "Rises at 0.75, 3.75, 6.75 s; falls at 2.25, 5.25, 8.25 s";
  L.Change chX "u = x";
  R.Sources.Constant zer(k=0);
  R.Sources.Constant one(k=1);
  R.IntegratorWithReset integ(k=1, y_start=5) "u = 0, y_reset_in = 1, trigger = Change(x)";
  D.TriggeredSampler capI(y_start=-1) "u = integ.y, trigger = Change(x)";
equation
  connect(x.y, chX.u);
  connect(zer.y, integ.u);
  connect(one.y, integ.y_reset_in);
  connect(chX.y, integ.trigger);
  connect(integ.y, capI.u);
  connect(chX.y, capI.trigger);
end ResetPassPilot;
