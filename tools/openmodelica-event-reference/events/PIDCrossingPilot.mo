model PIDCrossingPilot
  "CDL.Reals.PID and PIDWithReset, the default PI leaving a limit, crossing the band and reaching the other, and a PID with no parameter at its default, from 8 s, every input held (issue #1216)"
  Modelica.Blocks.Sources.CombiTimeTable inputs(
    table=[
      8, -0.7, 0, 1;
      12, 0.7, 0, 0;
      16, 0.4375, 0.5, 0;
      18, 0.5625, 0.5, 1],
    smoothness=Modelica.Blocks.Types.Smoothness.ConstantSegments,
    extrapolation=Modelica.Blocks.Types.Extrapolation.HoldLastPoint)
    "Columns: u_s, u_m, trigger (Boolean column 1 or 0). u_s - u_m is -0.7, then 0.7, -0.0625 and 0.0625. The trigger is true from the start, which is no reset, and rises at 18 s, where the error changes too";
  Modelica.Blocks.Math.RealToBoolean trigger(threshold=0.5);
  Buildings.Controls.OBC.CDL.Reals.PID controller(
    xi_start=3)
    "leaves yMax at about 8.50 s and reaches yMin at about 9.22 s, both inside the first 2 s";
  Buildings.Controls.OBC.CDL.Reals.PIDWithReset resettable(
    controllerType=Buildings.Controls.OBC.CDL.Types.SimpleController.PID,
    k=2, Ti=1.25, Td=1.5, r=0.5, yMax=1.5, yMin=-0.5, Ni=0.25, Nd=3,
    xi_start=-6, yd_start=3, reverseActing=false, y_reset=0.25)
    "reaches and leaves both of its limits, nine switches in 12 s. Its filter is slower than its anti-windup: Ti*Ni < Td/Nd";
equation
  connect(inputs.y[1], controller.u_s);
  connect(inputs.y[2], controller.u_m);
  connect(inputs.y[1], resettable.u_s);
  connect(inputs.y[2], resettable.u_m);
  connect(inputs.y[3], trigger.u);
  connect(trigger.y, resettable.trigger);
end PIDCrossingPilot;
