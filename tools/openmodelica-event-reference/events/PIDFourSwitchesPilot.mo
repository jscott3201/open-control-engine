model PIDFourSwitchesPilot
  "CDL.Reals.PID and PIDWithReset with a derivative term, through four switches of the limiter under one held error (issue #1216)"
  Modelica.Blocks.Sources.CombiTimeTable inputs(
    table=[
      0, 1.5, 0.5, 0;
      48, 1.4375, 0.5, 0],
    smoothness=Modelica.Blocks.Types.Smoothness.ConstantSegments,
    extrapolation=Modelica.Blocks.Types.Extrapolation.HoldLastPoint)
    "Columns: u_s, u_m, trigger (Boolean column 1 or 0). The error is 1, then 0.9375";
  Modelica.Blocks.Math.RealToBoolean trigger(threshold=0.5);
  Buildings.Controls.OBC.CDL.Reals.PID controller(
    controllerType=Buildings.Controls.OBC.CDL.Types.SimpleController.PID,
    Ti=20, Td=10, Ni=1, xi_start=-2.8, yd_start=3)
    "leaves yMax, reaches yMin, leaves it and reaches yMax again, all before 48 s";
  Buildings.Controls.OBC.CDL.Reals.PIDWithReset resettable(
    controllerType=Buildings.Controls.OBC.CDL.Types.SimpleController.PID,
    Ti=20, Td=10, Ni=1, xi_start=3.8, yd_start=-3, reverseActing=false)
    "the mirror of controller about 0.5";
equation
  connect(inputs.y[1], controller.u_s);
  connect(inputs.y[2], controller.u_m);
  connect(inputs.y[1], resettable.u_s);
  connect(inputs.y[2], resettable.u_m);
  connect(inputs.y[3], trigger.u);
  connect(trigger.y, resettable.trigger);
end PIDFourSwitchesPilot;
