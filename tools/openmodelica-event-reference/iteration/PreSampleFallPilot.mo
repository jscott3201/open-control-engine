// Event-iteration pilot (issue #1193). Shows the same readers behind a Pre of a sample, with
// nothing else in the model: Pre(s2), s2 a SampleTrigger of period 2 s, feeds an OnCounter,
// Timer(t = 0), TrueDelay(delayTime = 0) and a FallingEdge with an OnCounter. Under the
// specification the Pre rises in the second event iteration of an instant and falls in the third
// (section 2), so the row after the instant reads it false; the counter on it shows that it rose.
// SampleTrigger -> Pre -> FallingEdge -> OnCounter is the chain section 10 names as the worked
// pass bound.
// Cited by docs/design/event-iteration.md section 2 ("When a sample falls", the rows behind
// Pre(s)), section 10 (the synthetic model behind a Pre) and section 13 (row C, where it is named
// MinPrePilot).
model PreSampleFallPilot
  "Readers behind Pre(SampleTrigger), and nothing else in the model: what each does when the Pre rises and falls inside the instant (event-iteration note, sections 2 and 13, row C)"
  package L = Buildings.Controls.OBC.CDL.Logical;
  package I = Buildings.Controls.OBC.CDL.Integers;
  L.Sources.SampleTrigger s2(period=2) "Instants at 0, 2, 4, 6 and 8 s";
  L.Sources.Constant fal(k=false);
  L.Pre preS "u = s2";
  I.OnCounter cPreS(y_start=0) "trigger = Pre(s2)";
  L.Timer timPreS(t=0) "u = Pre(s2)";
  L.TrueDelay delPreS(delayTime=0) "u = Pre(s2)";
  L.FallingEdge fePreS;
  I.OnCounter cFePreS(y_start=0) "trigger = FallingEdge(Pre(s2))";
equation
  connect(s2.y, preS.u);
  connect(preS.y, cPreS.trigger);
  connect(fal.y, cPreS.reset);
  connect(preS.y, timPreS.u);
  connect(preS.y, delPreS.u);
  connect(preS.y, fePreS.u);
  connect(fePreS.y, cFePreS.trigger);
  connect(fal.y, cFePreS.reset);
end PreSampleFallPilot;
