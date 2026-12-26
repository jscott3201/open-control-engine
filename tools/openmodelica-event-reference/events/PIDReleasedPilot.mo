model PIDReleasedPilot
  "CDL.Reals.PID and PIDWithReset, the default PI held at a limit and released, every input held (issue #1216)"
  Modelica.Blocks.Sources.CombiTimeTable inputs(
    table=[
      0, 2.5, 0.5, 0;
      4, 0.5, 0.5, 0;
      8, 0.1, 0, 0;
      10, 0.5, 0.5, 0],
    smoothness=Modelica.Blocks.Types.Smoothness.ConstantSegments,
    extrapolation=Modelica.Blocks.Types.Extrapolation.HoldLastPoint)
    "Columns: u_s, u_m, trigger (Boolean column 1 or 0). The error is 2, then 0, 0.1 and 0. At an error of 0 the output shows the integrator";
  Modelica.Blocks.Math.RealToBoolean trigger(threshold=0.5);
  Buildings.Controls.OBC.CDL.Reals.PID controller
    "every parameter at its default: held at yMax, inside the limits from 4 s, back at yMax just after 8.5 s, inside again from 10 s";
  Buildings.Controls.OBC.CDL.Reals.PIDWithReset resettable(
    reverseActing=false,
    xi_start=1)
    "the mirror of controller about 0.5: held at yMin and released from it";
equation
  connect(inputs.y[1], controller.u_s);
  connect(inputs.y[2], controller.u_m);
  connect(inputs.y[1], resettable.u_s);
  connect(inputs.y[2], resettable.u_m);
  connect(inputs.y[3], trigger.u);
  connect(trigger.y, resettable.trigger);
end PIDReleasedPilot;
