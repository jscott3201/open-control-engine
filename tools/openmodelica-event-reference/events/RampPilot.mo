model RampPilot
  "CDL.Reals.Ramp with active toggling and u stepping while the output still moves, at 1 s frames with both inputs held (issue #1215)"
  Modelica.Blocks.Sources.CombiTimeTable inputs(
    table=[
      0, 1, 0;
      1, 1, 1;
      2, 3, 1;
      3, 4, 1;
      4, 4, 0;
      5, 2.5, 1;
      6, 1, 1;
      7, 1, 1;
      8, 1.9, 1;
      9, 1.9, 1],
    smoothness=Modelica.Blocks.Types.Smoothness.ConstantSegments,
    extrapolation=Modelica.Blocks.Types.Extrapolation.HoldLastPoint)
    "Columns: u, active (Boolean column 1 or 0)";
  Modelica.Blocks.Math.RealToBoolean active(threshold=0.5);
  Buildings.Controls.OBC.CDL.Reals.Ramp limiter(
    raisingSlewRate=0.6,
    fallingSlewRate=-0.8,
    Td=0.5)
    "active rises at 1 s, falls at 4 s while the output is short of u, and rises at 5 s with a new u; the limits are left for the decay at 7.375 s and about 8.81 s";
equation
  connect(inputs.y[1], limiter.u);
  connect(inputs.y[2], active.u);
  connect(active.y, limiter.active);
end RampPilot;
