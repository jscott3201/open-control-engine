model SampleTriggerNegativeStartShiftedPilot
  "CDL.Logical.Sources.SampleTrigger at phase 0.5 s (period 1 s with shift 0.5 and -0.5, period 2 s with shift 0.5 and 2.5, a shift above the period) into OnCounter and TriggeredSampler, in a run that starts at -5.5 s, an instant of every one, frames every 1 s from there across t = 0 (issue #835)"
  Modelica.Blocks.Sources.CombiTimeTable inputs(
    table=[
      -5.5, 2.5;
      -5.375, 3.5;
      -4.375, -1.25;
      -3.375, 4.75;
      -2.375, -6.5;
      -1.375, 8.0;
      -0.375, -9.25;
      0.625, 10.5;
      1.625, -11.75;
      2.625, 13.0],
    startTime=-5.5,
    shiftTime=0,
    smoothness=Modelica.Blocks.Types.Smoothness.ConstantSegments,
    extrapolation=Modelica.Blocks.Types.Extrapolation.HoldLastPoint)
    "Column: uR. The table's times are model times (shiftTime = 0), and startTime is the run's start (before it CombiTimeTable gives its offset, 0). Frame k's value holds from an eighth of a frame after frame k - 1, so an instant between frames samples the next frame's value";
  Buildings.Controls.OBC.CDL.Logical.Sources.Constant fal(k=false);
  Buildings.Controls.OBC.CDL.Logical.Sources.SampleTrigger s1h(period=1, shift=0.5);
  Buildings.Controls.OBC.CDL.Logical.Sources.SampleTrigger s1n(period=1, shift=-0.5) "the same lattice as s1h: mod(-0.5, 1) = 0.5";
  Buildings.Controls.OBC.CDL.Logical.Sources.SampleTrigger s2h(period=2, shift=0.5);
  Buildings.Controls.OBC.CDL.Logical.Sources.SampleTrigger s2a(period=2, shift=2.5) "a shift above the period: the same lattice as s2h";
  Buildings.Controls.OBC.CDL.Integers.OnCounter c1h(y_start=0);
  Buildings.Controls.OBC.CDL.Integers.OnCounter c1n(y_start=0);
  Buildings.Controls.OBC.CDL.Integers.OnCounter c2h(y_start=0);
  Buildings.Controls.OBC.CDL.Integers.OnCounter c2a(y_start=0);
  Buildings.Controls.OBC.CDL.Discrete.TriggeredSampler t1h(y_start=7);
  Buildings.Controls.OBC.CDL.Discrete.TriggeredSampler t1n(y_start=7);
  Buildings.Controls.OBC.CDL.Discrete.TriggeredSampler t2h(y_start=7);
  Buildings.Controls.OBC.CDL.Discrete.TriggeredSampler t2a(y_start=7);
equation
  connect(s1h.y, c1h.trigger);
  connect(s1n.y, c1n.trigger);
  connect(s2h.y, c2h.trigger);
  connect(s2a.y, c2a.trigger);
  connect(fal.y, c1h.reset);
  connect(fal.y, c1n.reset);
  connect(fal.y, c2h.reset);
  connect(fal.y, c2a.reset);
  connect(inputs.y[1], t1h.u);
  connect(inputs.y[1], t1n.u);
  connect(inputs.y[1], t2h.u);
  connect(inputs.y[1], t2a.u);
  connect(s1h.y, t1h.trigger);
  connect(s1n.y, t1n.trigger);
  connect(s2h.y, t2h.trigger);
  connect(s2a.y, t2a.trigger);
end SampleTriggerNegativeStartShiftedPilot;
