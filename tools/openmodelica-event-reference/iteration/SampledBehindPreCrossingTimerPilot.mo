// Event-iteration pilot (issue #1193), one of four variants of one model. Shows that a sampled
// block reads its input in the event iteration that fires it, and what follows a Pre of a sample:
// tog = Toggle(s2), s2 a SampleTrigger of period 2 s, changes in the first event iteration of each
// instant; a Sampler and a ZeroOrderHold read it directly, and a Sampler and a TriggeredSampler
// (trigger = s2) read Pre(tog), which changes one iteration later (row E). Behind Pre(s2) are a
// FallingEdge with an OnCounter, a TrueDelay(delayTime = 0) and a Latch (row C).
// This variant: unrelated state events from a zero crossing, and a Timer(t = 0) behind Pre(s2).
// Otherwise as SampledBehindPreCrossingPilot.
// Cited by docs/design/event-iteration.md section 4 (a sampled block reads its input in the first
// pass, row E), section 10 (the synthetic model of samplers behind Pre(Toggle(SampleTrigger))) and
// section 13 (rows C and E; the note names the four variants SampledBehindPrePilot with and
// without a Timer behind the Pre and with and without a continuous state; the second axis is the
// unrelated events, time events or a zero crossing).
model SampledBehindPreCrossingTimerPilot
  "A sampled block reads its input in the event iteration that fires it, and readers behind Pre(SampleTrigger) (event-iteration note, sections 4 and 13, rows C and E)"
  package L = Buildings.Controls.OBC.CDL.Logical;
  package D = Buildings.Controls.OBC.CDL.Discrete;
  package I = Buildings.Controls.OBC.CDL.Integers;
  package C = Buildings.Controls.OBC.CDL.Conversions;
  L.Sources.SampleTrigger s2(period=2) "Instants at 0, 2, 4, 6 and 8 s";
  Modelica.Blocks.Sources.BooleanExpression crossing(y=sin(6.283185307179586*time + 0.3) > 0)
    "Unrelated state events near 0.452, 0.952, 1.452 s, ...";
  I.OnCounter cCrossing(y_start=0) "Keeps crossing in the model";
  L.Sources.Constant fal(k=false);
  L.Toggle tog "u = s2, clr = false: changes in the first event iteration of each s2 instant";
  L.Pre preTog "u = tog.y";
  C.BooleanToReal togR;
  C.BooleanToReal preTogR;
  D.Sampler samTog(samplePeriod=2) "u = tog";
  D.Sampler samPreTog(samplePeriod=2) "u = Pre(tog)";
  D.ZeroOrderHold zohTog(samplePeriod=2) "u = tog";
  D.TriggeredSampler trsPreTog(y_start=-1) "u = Pre(tog), trigger = s2";
  L.Pre preS "u = s2";
  L.FallingEdge fePreS;
  I.OnCounter cFePreS(y_start=0) "trigger = FallingEdge(Pre(s2))";
  L.TrueDelay delPreS(delayTime=0) "u = Pre(s2)";
  L.Latch latPreS "u = Pre(s2), clr = false";
  L.Timer timPreS(t=0) "u = Pre(s2)";
equation
  connect(crossing.y, cCrossing.trigger); connect(fal.y, cCrossing.reset);
  connect(s2.y, tog.u); connect(fal.y, tog.clr);
  connect(tog.y, preTog.u); connect(tog.y, togR.u); connect(preTog.y, preTogR.u);
  connect(togR.y, samTog.u); connect(preTogR.y, samPreTog.u); connect(togR.y, zohTog.u);
  connect(preTogR.y, trsPreTog.u); connect(s2.y, trsPreTog.trigger);
  connect(s2.y, preS.u); connect(preS.y, fePreS.u);
  connect(fePreS.y, cFePreS.trigger); connect(fal.y, cFePreS.reset);
  connect(preS.y, delPreS.u);
  connect(preS.y, timPreS.u);
  connect(preS.y, latPreS.u); connect(fal.y, latPreS.clr);
end SampledBehindPreCrossingTimerPilot;
