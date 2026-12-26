model MovingAveragePilot
  "CDL.Reals.MovingAverage in its warm-up and over a full window that steps enter and leave, at 1 s frames with u held (issue #1215)"
  Modelica.Blocks.Sources.CombiTimeTable inputs(
    table=[
      0, 1;
      1, 1;
      2, 4;
      3, 4;
      4, 4;
      5, 4;
      6, -2;
      7, -2;
      8, -2;
      9, 0.5],
    smoothness=Modelica.Blocks.Types.Smoothness.ConstantSegments,
    extrapolation=Modelica.Blocks.Types.Extrapolation.HoldLastPoint)
    "Column: u";
  Buildings.Controls.OBC.CDL.Reals.MovingAverage meanWhole(delta=3)
    "The window starts at a frame: the step of 2 s leaves it at 5 s, a frame";
  Buildings.Controls.OBC.CDL.Reals.MovingAverage meanSplit(delta=2.5)
    "The window starts midway between two frames: the step of 2 s leaves it at 4.5 s";
equation
  connect(inputs.y[1], meanWhole.u);
  connect(inputs.y[1], meanSplit.u);
end MovingAveragePilot;
