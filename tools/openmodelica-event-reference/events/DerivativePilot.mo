model DerivativePilot
  "CDL.Reals.Derivative decaying after a step, with a second step before it has settled, at 1 s frames with every input held (issue #1215)"
  Modelica.Blocks.Sources.CombiTimeTable inputs(
    table=[
      0, 2, 1.5, 1;
      1, 2, 1.5, 3;
      2, 2, 1.5, 3;
      3, 2, 1.5, -1;
      4, 2, 1.5, -1;
      5, 2, 1.5, -1;
      6, 2, 3, -1;
      7, 2, 3, 0.5;
      8, 1, 3, 0.5;
      9, 1, 3, 0.5],
    smoothness=Modelica.Blocks.Types.Smoothness.ConstantSegments,
    extrapolation=Modelica.Blocks.Types.Extrapolation.HoldLastPoint)
    "Columns: k, T, u";
  Buildings.Controls.OBC.CDL.Reals.Derivative filter(y_start=0.25)
    "u steps at 1, 3 and 7 s, T doubles at 6 s and k halves at 8 s, each while the output still decays";
equation
  connect(inputs.y[1], filter.k);
  connect(inputs.y[2], filter.T);
  connect(inputs.y[3], filter.u);
end DerivativePilot;
