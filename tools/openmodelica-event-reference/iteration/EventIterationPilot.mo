// Event-iteration pilot (issue #1193). The composite model: rows A to D and F to I of the note's
// section 13 in one model, beside unrelated time events at 0.5, 1.5, 2.5 s and every second after
// (sh, kept in the model by the counter cSh). s2 is a SampleTrigger of period 2 s (instants 0, 2,
// 4, 6 and 8 s); x is a Boolean pulse that rises at 0.75, 3.75 and 6.75 s and falls at 2.25, 5.25
// and 8.25 s. The rows:
//   A  readers fed directly by s2: Timer(t = 0), TrueDelay(delayTime = 0), TrueFalseHold, Latch,
//      Toggle, and a TriggeredSampler of 10 + 10 t fired by Not(s2)
//   B  the same duration readers fed by Change(x), each with a Latch behind it
//   C  stages behind s2: Pre, Change, Edge and FallingEdge, each into an OnCounter, and a Timer
//      behind Pre(s2)
//   D  ZeroOrderHold, Sampler and UnitDelay of period 2 s on 10 + 10 t
//   -  a Sampler of period 2 s on BooleanToReal(time >= 4), and one behind a Pre of it
//   F  the first instant: Integers.Change on a constant 3 with pre_u_start = 0, and Pre and Change
//      of a constant true with pre_u_start = false, each with a counter
//   G  IntegratorWithReset(u = 0, y_start = 5, y_reset_in = 1) reset by Change(x), and a
//      TriggeredSampler on its output fired by the same trigger
//   H  And(Latch(u = Change(x)).y, Change(x)) into an OnCounter: a firing seen in its own pass
//   I  Or(Change(x), Pre(Pre(Change(x)))) into an OnCounter: two rises in one instant
// Rows E and J are in SampledBehindPrePilot (and its three variants) and PreNotLoopPilot.
// Cited by docs/design/event-iteration.md section 2 ("The phases of an instant" for row H, "When a
// sample falls", "The first frame" for row F), section 3 (row G, the reset), section 4 (rows B, D
// and E), section 5 (row F) and section 13, where it is named EventIterationPilot as here.
model EventIterationPilot
  "Rows A to D and F to I of the event-iteration note's section 13 in one model, with unrelated events midway between the whole seconds: what follows a sample, a pulse, a reset and the first instant"
  package L = Buildings.Controls.OBC.CDL.Logical;
  package D = Buildings.Controls.OBC.CDL.Discrete;
  package I = Buildings.Controls.OBC.CDL.Integers;
  package R = Buildings.Controls.OBC.CDL.Reals;
  package C = Buildings.Controls.OBC.CDL.Conversions;
  L.Sources.SampleTrigger s2(period=2) "Instants at 0, 2, 4, 6 and 8 s";
  L.Sources.SampleTrigger sh(period=1, shift=0.5) "Unrelated events at 0.5, 1.5, 2.5 s, ...";
  I.OnCounter cSh(y_start=0) "Keeps sh in the model";
  L.Sources.Constant fal(k=false);
  L.Sources.Constant tru(k=true);
  L.Sources.Pulse x(width=0.5, period=3, shift=0.75) "Rises at 0.75, 3.75, 6.75 s; falls at 2.25, 5.25, 8.25 s";
  // A. Readers fed directly by a sample.
  L.Timer timS(t=0);
  L.TrueDelay delS(delayTime=0);
  L.TrueFalseHold tfhS(trueHoldDuration=0.25, falseHoldDuration=0.25);
  L.Latch latS;
  L.Toggle togS;
  D.TriggeredSampler trsNotS(y_start=7) "u = 10 + 10 t, trigger = Not(s2)";
  L.Not notS2;
  // B. The same readers fed by a pulse.
  L.Change chX;
  L.Timer timP(t=0);
  L.TrueDelay delP(delayTime=0);
  L.Latch latTimP "u = timP.passed";
  L.Latch latDelP "u = delP.y";
  // C. Stages behind a sample.
  L.Pre preS;
  L.Change chS;
  L.Edge edS;
  L.FallingEdge feS;
  I.OnCounter cPreS(y_start=0);
  I.OnCounter cChS(y_start=0);
  I.OnCounter cEdS(y_start=0);
  I.OnCounter cFeS(y_start=0);
  L.Timer timPreS(t=0);
  // D. ZeroOrderHold, Sampler and UnitDelay at the sample instant.
  Modelica.Blocks.Sources.RealExpression ramp(y=10 + 10*time);
  D.ZeroOrderHold zoh(samplePeriod=2);
  D.Sampler sam(samplePeriod=2);
  D.UnitDelay uni(samplePeriod=2, y_start=-1);
  // A Sampler on a level that changes at a sample instant, and one behind a Pre of it.
  Modelica.Blocks.Sources.BooleanExpression b(y=time >= 4);
  L.Pre preB;
  C.BooleanToReal b2r;
  C.BooleanToReal preB2r;
  D.Sampler samB(samplePeriod=2);
  D.Sampler samPreB(samplePeriod=2);
  // F. The first instant.
  I.Sources.Constant three(k=3);
  I.Change ich(pre_u_start=0);
  I.OnCounter cIchY(y_start=0);
  I.OnCounter cIchUp(y_start=0);
  L.Pre preT(pre_u_start=false) "u true from the start";
  I.OnCounter cPreT(y_start=0);
  L.Latch latPreT;
  L.Change chT(pre_u_start=false) "u true from the start";
  I.OnCounter cChT(y_start=0);
  // G. A reset, and a sampler fired by the same trigger.
  R.Sources.Constant zer(k=0);
  R.Sources.Constant one(k=1);
  R.IntegratorWithReset integ(k=1, y_start=5);
  D.TriggeredSampler capI(y_start=-1) "Captures integ.y when the trigger fires";
  // H. A when-assigned output read in the pass that fires it.
  L.Latch latH "u = Change(x)";
  L.And andH "latH.y and Change(x)";
  I.OnCounter cH(y_start=0);
  // I. Or(Change(x), Pre(Pre(Change(x)))) into a counter: two rises in one instant.
  L.Pre preOnce "u = Change(x)";
  L.Pre preTwice "u = Pre(Change(x))";
  L.Or orI;
  I.OnCounter cI(y_start=0);
equation
  connect(sh.y, cSh.trigger); connect(fal.y, cSh.reset);
  connect(s2.y, timS.u); connect(s2.y, delS.u); connect(s2.y, tfhS.u);
  connect(s2.y, latS.u); connect(fal.y, latS.clr);
  connect(s2.y, togS.u); connect(fal.y, togS.clr);
  connect(s2.y, notS2.u); connect(notS2.y, trsNotS.trigger); connect(ramp.y, trsNotS.u);
  connect(x.y, chX.u);
  connect(chX.y, timP.u); connect(chX.y, delP.u);
  connect(timP.passed, latTimP.u); connect(fal.y, latTimP.clr);
  connect(delP.y, latDelP.u); connect(fal.y, latDelP.clr);
  connect(s2.y, preS.u); connect(s2.y, chS.u); connect(s2.y, edS.u); connect(s2.y, feS.u);
  connect(preS.y, cPreS.trigger); connect(fal.y, cPreS.reset);
  connect(chS.y, cChS.trigger); connect(fal.y, cChS.reset);
  connect(edS.y, cEdS.trigger); connect(fal.y, cEdS.reset);
  connect(feS.y, cFeS.trigger); connect(fal.y, cFeS.reset);
  connect(preS.y, timPreS.u);
  connect(ramp.y, zoh.u); connect(ramp.y, sam.u); connect(ramp.y, uni.u);
  connect(b.y, preB.u); connect(b.y, b2r.u); connect(preB.y, preB2r.u);
  connect(b2r.y, samB.u); connect(preB2r.y, samPreB.u);
  connect(three.y, ich.u);
  connect(ich.y, cIchY.trigger); connect(fal.y, cIchY.reset);
  connect(ich.up, cIchUp.trigger); connect(fal.y, cIchUp.reset);
  connect(tru.y, preT.u); connect(preT.y, cPreT.trigger); connect(fal.y, cPreT.reset);
  connect(preT.y, latPreT.u); connect(fal.y, latPreT.clr);
  connect(tru.y, chT.u); connect(chT.y, cChT.trigger); connect(fal.y, cChT.reset);
  connect(zer.y, integ.u); connect(one.y, integ.y_reset_in); connect(chX.y, integ.trigger);
  connect(integ.y, capI.u); connect(chX.y, capI.trigger);
  connect(chX.y, latH.u); connect(fal.y, latH.clr);
  connect(latH.y, andH.u1); connect(chX.y, andH.u2);
  connect(andH.y, cH.trigger); connect(fal.y, cH.reset);
  connect(chX.y, preOnce.u); connect(preOnce.y, preTwice.u);
  connect(chX.y, orI.u1); connect(preTwice.y, orI.u2);
  connect(orI.y, cI.trigger); connect(fal.y, cI.reset);
end EventIterationPilot;
