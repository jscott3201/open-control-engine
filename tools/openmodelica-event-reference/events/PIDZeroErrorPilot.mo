model PIDZeroErrorPilot
  "CDL.Reals.PID and PIDWithReset with a derivative term, an error of 0 after a derivative kick, at any frame period, every input held (issue #1216)"
  parameter Modelica.Units.SI.Time framePeriod
    "The time between two frames";
  discrete Integer restarts(start=0, fixed=true)
    "Restarts of the solver between frames. It gives up after 1000 steps without an output or an event, which a frame of 5 s or longer needs at tolerance 1e-12";
  Modelica.Blocks.Sources.CombiTimeTable inputs(
    table=[
      0, 0.5, 0.5, 0;
      1, 0.5, 0.5, 0;
      2, 1, 0.5, 0;
      3, 0.5, 0.5, 0;
      4, 0.5, 0.5, 0;
      5, 0.375, 0.5, 0;
      6, 0.5, 0.5, 0;
      7, 0.5, 0.5, 0;
      8, 0.625, 0.5, 0;
      9, 0.5, 0.5, 0;
      10, 0.5, 0.5, 0],
    timeScale=framePeriod,
    smoothness=Modelica.Blocks.Types.Smoothness.ConstantSegments,
    extrapolation=Modelica.Blocks.Types.Extrapolation.HoldLastPoint)
    "Columns: u_s, u_m, trigger (Boolean column 1 or 0), a row per frame. The error is 0 but for 0.5 at frame 2, -0.125 at frame 5 and 0.125 at frame 8";
  Modelica.Blocks.Math.RealToBoolean trigger(threshold=0.5);
  Buildings.Controls.OBC.CDL.Reals.PID controller(
    controllerType=Buildings.Controls.OBC.CDL.Types.SimpleController.PID,
    xi_start=0.5, yd_start=1)
    "starts at yMax with an error of 0, kicked there by the derivative term; each return of the error to 0 kicks it to a limit again";
  Buildings.Controls.OBC.CDL.Reals.PIDWithReset resettable(
    controllerType=Buildings.Controls.OBC.CDL.Types.SimpleController.PID,
    xi_start=0.5, yd_start=-1, reverseActing=false)
    "the mirror of controller about 0.5";
equation
  when sample(min(2, framePeriod/2), framePeriod) then
    restarts = pre(restarts) + 1;
  end when;
  connect(inputs.y[1], controller.u_s);
  connect(inputs.y[2], controller.u_m);
  connect(inputs.y[1], resettable.u_s);
  connect(inputs.y[2], resettable.u_m);
  connect(inputs.y[3], trigger.u);
  connect(trigger.y, resettable.trigger);
end PIDZeroErrorPilot;
