// Event-iteration pilot (issue #1193). Shows what the direct readers of a sample do at its fall
// inside the instant, with nothing else in the model: a SampleTrigger s2 of period 2 s (instants
// 0, 2, 4, 6 and 8 s) feeds Timer(t = 0), TrueDelay(delayTime = 0), a Latch and a Toggle, and an
// OnCounter each through Not, FallingEdge and Change.
// Cited by docs/design/event-iteration.md section 2 ("When a sample falls", the table of readers),
// section 10 (the synthetic model of a sample's fall) and section 13 (row A, where it is named
// MinDirectPilot; the model run for the note had no Toggle, which section 10 lists).
model SampleFallPilot
  "Readers fed directly by a SampleTrigger, and nothing else in the model: what each does at the sample's fall (event-iteration note, sections 2 and 13, row A)"
  package L = Buildings.Controls.OBC.CDL.Logical;
  package I = Buildings.Controls.OBC.CDL.Integers;
  L.Sources.SampleTrigger s2(period=2) "Instants at 0, 2, 4, 6 and 8 s";
  L.Sources.Constant fal(k=false);
  L.Timer timS(t=0) "u = s2";
  L.TrueDelay delS(delayTime=0) "u = s2";
  L.Latch latS "u = s2, clr = false";
  L.Toggle togS "u = s2, clr = false";
  L.Not notS2;
  I.OnCounter cNot(y_start=0) "trigger = Not(s2)";
  L.FallingEdge feS;
  I.OnCounter cFeS(y_start=0) "trigger = FallingEdge(s2)";
  L.Change chS;
  I.OnCounter cChS(y_start=0) "trigger = Change(s2)";
equation
  connect(s2.y, timS.u);
  connect(s2.y, delS.u);
  connect(s2.y, latS.u);
  connect(fal.y, latS.clr);
  connect(s2.y, togS.u);
  connect(fal.y, togS.clr);
  connect(s2.y, notS2.u);
  connect(notS2.y, cNot.trigger);
  connect(fal.y, cNot.reset);
  connect(s2.y, feS.u);
  connect(feS.y, cFeS.trigger);
  connect(fal.y, cFeS.reset);
  connect(s2.y, chS.u);
  connect(chS.y, cChS.trigger);
  connect(fal.y, cChS.reset);
end SampleFallPilot;
