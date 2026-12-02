model SampleTriggerNegativeStartPilot
  "CDL.Logical.Sources.SampleTrigger at periods 1, 1.5, 2 and 3 s (shift 0) into OnCounter and TriggeredSampler, in a run that starts at -6 s, an instant of every one, frames every 1 s from there across t = 0 (issue #835)"
  Modelica.Blocks.Sources.CombiTimeTable inputs(
    table=[
      -6.0, 2.5;
      -5.875, 3.5;
      -4.875, -1.25;
      -3.875, 4.75;
      -2.875, -6.5;
      -1.875, 8.0;
      -0.875, -9.25;
      0.125, 10.5;
      1.125, -11.75;
      2.125, 13.0],
    startTime=-6,
    shiftTime=0,
    smoothness=Modelica.Blocks.Types.Smoothness.ConstantSegments,
    extrapolation=Modelica.Blocks.Types.Extrapolation.HoldLastPoint)
    "Column: uR. The table's times are model times (shiftTime = 0), and startTime is the run's start (before it CombiTimeTable gives its offset, 0). Frame k's value holds from an eighth of a frame after frame k - 1, so an instant between frames samples the next frame's value";
  Buildings.Controls.OBC.CDL.Logical.Sources.Constant fal(k=false);
  Buildings.Controls.OBC.CDL.Logical.Sources.SampleTrigger s1(period=1);
  Buildings.Controls.OBC.CDL.Logical.Sources.SampleTrigger s15(period=1.5) "instants -6, -4.5, -3, -1.5, 0, 1.5 and 3 s: every other one between frames";
  Buildings.Controls.OBC.CDL.Logical.Sources.SampleTrigger s2(period=2);
  Buildings.Controls.OBC.CDL.Logical.Sources.SampleTrigger s3(period=3);
  Buildings.Controls.OBC.CDL.Integers.OnCounter c1(y_start=0);
  Buildings.Controls.OBC.CDL.Integers.OnCounter c15(y_start=0);
  Buildings.Controls.OBC.CDL.Integers.OnCounter c2(y_start=0);
  Buildings.Controls.OBC.CDL.Integers.OnCounter c3(y_start=0);
  Buildings.Controls.OBC.CDL.Discrete.TriggeredSampler t1(y_start=7);
  Buildings.Controls.OBC.CDL.Discrete.TriggeredSampler t15(y_start=7);
  Buildings.Controls.OBC.CDL.Discrete.TriggeredSampler t2(y_start=7);
  Buildings.Controls.OBC.CDL.Discrete.TriggeredSampler t3(y_start=7);
equation
  connect(s1.y, c1.trigger);
  connect(s15.y, c15.trigger);
  connect(s2.y, c2.trigger);
  connect(s3.y, c3.trigger);
  connect(fal.y, c1.reset);
  connect(fal.y, c15.reset);
  connect(fal.y, c2.reset);
  connect(fal.y, c3.reset);
  connect(inputs.y[1], t1.u);
  connect(inputs.y[1], t15.u);
  connect(inputs.y[1], t2.u);
  connect(inputs.y[1], t3.u);
  connect(s1.y, t1.trigger);
  connect(s15.y, t15.trigger);
  connect(s2.y, t2.trigger);
  connect(s3.y, t3.trigger);
end SampleTriggerNegativeStartPilot;
