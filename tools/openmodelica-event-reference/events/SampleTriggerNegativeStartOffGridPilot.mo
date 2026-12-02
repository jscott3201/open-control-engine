model SampleTriggerNegativeStartOffGridPilot
  "The eight SampleTriggers of SampleTriggerNegativeStartPilot and SampleTriggerNegativeStartShiftedPilot into OnCounter and TriggeredSampler, in a run that starts at -4.25 s, an instant of none of them, frames every 1 s from there across t = 0: every instant is a quarter of a frame after or before a frame (issue #835)"
  Modelica.Blocks.Sources.CombiTimeTable inputs(
    table=[
      -4.25, 2.5;
      -4.125, 3.5;
      -3.125, -1.25;
      -2.125, 4.75;
      -1.125, -6.5;
      -0.125, 8.0;
      0.875, -9.25;
      1.875, 10.5;
      2.875, -11.75;
      3.875, 13.0],
    startTime=-4.25,
    shiftTime=0,
    smoothness=Modelica.Blocks.Types.Smoothness.ConstantSegments,
    extrapolation=Modelica.Blocks.Types.Extrapolation.HoldLastPoint)
    "Column: uR. The table's times are model times (shiftTime = 0), and startTime is the run's start (before it CombiTimeTable gives its offset, 0). Frame k's value holds from an eighth of a frame after frame k - 1, so an instant between frames samples the next frame's value";
  Buildings.Controls.OBC.CDL.Logical.Sources.Constant fal(k=false);
  Buildings.Controls.OBC.CDL.Logical.Sources.SampleTrigger s1(period=1);
  Buildings.Controls.OBC.CDL.Logical.Sources.SampleTrigger s15(period=1.5);
  Buildings.Controls.OBC.CDL.Logical.Sources.SampleTrigger s2(period=2);
  Buildings.Controls.OBC.CDL.Logical.Sources.SampleTrigger s3(period=3);
  Buildings.Controls.OBC.CDL.Logical.Sources.SampleTrigger s1h(period=1, shift=0.5);
  Buildings.Controls.OBC.CDL.Logical.Sources.SampleTrigger s1n(period=1, shift=-0.5);
  Buildings.Controls.OBC.CDL.Logical.Sources.SampleTrigger s2h(period=2, shift=0.5);
  Buildings.Controls.OBC.CDL.Logical.Sources.SampleTrigger s2a(period=2, shift=2.5);
  Buildings.Controls.OBC.CDL.Integers.OnCounter c1(y_start=0);
  Buildings.Controls.OBC.CDL.Integers.OnCounter c15(y_start=0);
  Buildings.Controls.OBC.CDL.Integers.OnCounter c2(y_start=0);
  Buildings.Controls.OBC.CDL.Integers.OnCounter c3(y_start=0);
  Buildings.Controls.OBC.CDL.Integers.OnCounter c1h(y_start=0);
  Buildings.Controls.OBC.CDL.Integers.OnCounter c1n(y_start=0);
  Buildings.Controls.OBC.CDL.Integers.OnCounter c2h(y_start=0);
  Buildings.Controls.OBC.CDL.Integers.OnCounter c2a(y_start=0);
  Buildings.Controls.OBC.CDL.Discrete.TriggeredSampler t1(y_start=7);
  Buildings.Controls.OBC.CDL.Discrete.TriggeredSampler t15(y_start=7);
  Buildings.Controls.OBC.CDL.Discrete.TriggeredSampler t2(y_start=7);
  Buildings.Controls.OBC.CDL.Discrete.TriggeredSampler t3(y_start=7);
  Buildings.Controls.OBC.CDL.Discrete.TriggeredSampler t1h(y_start=7);
  Buildings.Controls.OBC.CDL.Discrete.TriggeredSampler t1n(y_start=7);
  Buildings.Controls.OBC.CDL.Discrete.TriggeredSampler t2h(y_start=7);
  Buildings.Controls.OBC.CDL.Discrete.TriggeredSampler t2a(y_start=7);
equation
  connect(s1.y, c1.trigger);
  connect(s15.y, c15.trigger);
  connect(s2.y, c2.trigger);
  connect(s3.y, c3.trigger);
  connect(s1h.y, c1h.trigger);
  connect(s1n.y, c1n.trigger);
  connect(s2h.y, c2h.trigger);
  connect(s2a.y, c2a.trigger);
  connect(fal.y, c1.reset);
  connect(fal.y, c15.reset);
  connect(fal.y, c2.reset);
  connect(fal.y, c3.reset);
  connect(fal.y, c1h.reset);
  connect(fal.y, c1n.reset);
  connect(fal.y, c2h.reset);
  connect(fal.y, c2a.reset);
  connect(inputs.y[1], t1.u);
  connect(inputs.y[1], t15.u);
  connect(inputs.y[1], t2.u);
  connect(inputs.y[1], t3.u);
  connect(inputs.y[1], t1h.u);
  connect(inputs.y[1], t1n.u);
  connect(inputs.y[1], t2h.u);
  connect(inputs.y[1], t2a.u);
  connect(s1.y, t1.trigger);
  connect(s15.y, t15.trigger);
  connect(s2.y, t2.trigger);
  connect(s3.y, t3.trigger);
  connect(s1h.y, t1h.trigger);
  connect(s1n.y, t1n.trigger);
  connect(s2h.y, t2h.trigger);
  connect(s2a.y, t2a.trigger);
end SampleTriggerNegativeStartOffGridPilot;
