model TimerAccumulatingPilot
  "CDL.Logical.TimerAccumulating with u falling after the threshold was crossed, and a reset, at 1 s frames with both inputs held (issue #1215)"
  Modelica.Blocks.Sources.CombiTimeTable inputs(
    table=[
      0, 0, 0;
      1, 1, 0;
      2, 1, 0;
      3, 1, 0;
      4, 0, 0;
      5, 1, 0;
      6, 1, 1;
      7, 1, 0;
      8, 0, 0;
      9, 1, 0],
    smoothness=Modelica.Blocks.Types.Smoothness.ConstantSegments,
    extrapolation=Modelica.Blocks.Types.Extrapolation.HoldLastPoint)
    "Columns: u, reset (Boolean columns 1 or 0)";
  Modelica.Blocks.Math.RealToBoolean uB(threshold=0.5);
  Modelica.Blocks.Math.RealToBoolean resetB(threshold=0.5);
  Buildings.Controls.OBC.CDL.Logical.TimerAccumulating timerLong(t=2.5)
    "Crosses its threshold at 3.5 s, in the last interval before u falls at 4 s";
  Buildings.Controls.OBC.CDL.Logical.TimerAccumulating timerShort(t=1.5)
    "Crosses at 2.5 s with u true at both ends, and after the reset at 7.5 s, just before u falls at 8 s";
equation
  connect(inputs.y[1], uB.u);
  connect(inputs.y[2], resetB.u);
  connect(uB.y, timerLong.u);
  connect(uB.y, timerShort.u);
  connect(resetB.y, timerLong.reset);
  connect(resetB.y, timerShort.reset);
end TimerAccumulatingPilot;
