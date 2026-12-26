model LimitSlewRatePilot
  "CDL.Reals.LimitSlewRate at its rising and its falling limit, each left for the decay between two frames, at 1 s frames with u held (issue #1215)"
  Modelica.Blocks.Sources.CombiTimeTable inputs(
    table=[
      0, 0;
      1, 2;
      2, 2;
      3, 2;
      4, 2;
      5, 2;
      6, -0.5;
      7, -0.5;
      8, -0.5;
      9, -0.5],
    smoothness=Modelica.Blocks.Types.Smoothness.ConstantSegments,
    extrapolation=Modelica.Blocks.Types.Extrapolation.HoldLastPoint)
    "Column: u";
  Buildings.Controls.OBC.CDL.Reals.LimitSlewRate limiter(
    raisingSlewRate=0.5,
    fallingSlewRate=-0.75,
    Td=0.8)
    "Rises at 0.5/s from 1 s to 4.2 s, then decays; falls at 0.75/s from 6 s to about 8.48 s, then decays";
equation
  connect(inputs.y[1], limiter.u);
end LimitSlewRatePilot;
