// Event-iteration pilot (issue #1193). Shows a Latch set by a sample and cleared by its fall,
// Latch(u = s2, clr = Not(s2)), s2 a SampleTrigger of period 2 s, with nothing else in the model
// but an OnCounter on the latch's output, which shows whether the latch was set at an instant even
// where the row after the instant reads it cleared.
// Cited by docs/design/event-iteration.md section 2 ("When a sample falls", the Latch row, whose
// OpenModelica 1.27.1 column reads "not run") and section 14 (the same model, not among those run
// for the note).
model LatchSampleFallPilot
  "Latch(u = SampleTrigger, clr = Not(SampleTrigger)), with a counter on its output: set by the sample, cleared by its fall (event-iteration note, sections 2 and 14)"
  package L = Buildings.Controls.OBC.CDL.Logical;
  package I = Buildings.Controls.OBC.CDL.Integers;
  L.Sources.SampleTrigger s2(period=2) "Instants at 0, 2, 4, 6 and 8 s";
  L.Sources.Constant fal(k=false);
  L.Not notS2;
  L.Latch latS "u = s2, clr = Not(s2)";
  I.OnCounter cLatS(y_start=0) "trigger = latS.y: counts the rises of the latch";
equation
  connect(s2.y, latS.u);
  connect(s2.y, notS2.u);
  connect(notS2.y, latS.clr);
  connect(latS.y, cLatS.trigger);
  connect(fal.y, cLatS.reset);
end LatchSampleFallPilot;
