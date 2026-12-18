// Event-iteration pilot (issue #1193). Shows what one event iteration sees of another, with
// nothing else in the model. x is a Boolean pulse that rises at 0.75, 3.75 and 6.75 s and falls
// at 2.25, 5.25 and 8.25 s, so Change(x) pulses six times.
//   H  And(Latch(u = Change(x)).y, Change(x)) into an OnCounter: the counter moves only if the
//      latch's when-assigned output is seen in the iteration that fires it (section 13 measured
//      one count per change of x in the composite model).
//   I  Or(Change(x), Pre(Pre(Change(x)))) into an OnCounter: the Or can rise in the first
//      iteration and again two iterations later (section 13 measured two counts per change).
// The same blocks are rows H and I of EventIterationPilot, beside the other rows' events.
// Cited by docs/design/event-iteration.md section 2 ("The phases of an instant": a firing is
// visible in the pass that fires it), section 10 (the synthetic models of rows H and I, the second
// a loop-free chain that takes R + 2 = 5 passes) and section 13 (rows H and I).
model PassVisibilityPilot
  "A firing seen in its own iteration, And(Latch(u = Change(x)).y, Change(x)), and two rises of one counter in one instant, Or(Change(x), Pre(Pre(Change(x)))) (event-iteration note, sections 2 and 13, rows H and I)"
  package L = Buildings.Controls.OBC.CDL.Logical;
  package I = Buildings.Controls.OBC.CDL.Integers;
  L.Sources.Constant fal(k=false);
  L.Sources.Pulse x(width=0.5, period=3, shift=0.75) "Rises at 0.75, 3.75, 6.75 s; falls at 2.25, 5.25, 8.25 s";
  L.Change chX "u = x";
  // H. A when-assigned output read in the iteration that fires it.
  L.Latch latH "u = Change(x), clr = false";
  L.And andH "latH.y and Change(x)";
  I.OnCounter cH(y_start=0) "trigger = andH.y";
  // I. Two rises of one trigger in one instant.
  L.Pre preOnce "u = Change(x)";
  L.Pre preTwice "u = Pre(Change(x))";
  L.Or orI "Change(x) or Pre(Pre(Change(x)))";
  I.OnCounter cI(y_start=0) "trigger = orI.y";
equation
  connect(x.y, chX.u);
  connect(chX.y, latH.u);
  connect(fal.y, latH.clr);
  connect(latH.y, andH.u1);
  connect(chX.y, andH.u2);
  connect(andH.y, cH.trigger);
  connect(fal.y, cH.reset);
  connect(chX.y, preOnce.u);
  connect(preOnce.y, preTwice.u);
  connect(chX.y, orI.u1);
  connect(preTwice.y, orI.u2);
  connect(orI.y, cI.trigger);
  connect(fal.y, cI.reset);
end PassVisibilityPilot;
