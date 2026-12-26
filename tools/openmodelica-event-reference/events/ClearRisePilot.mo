model ClearRisePilot
  "Latch and Toggle whose clr is Xor(SampleTrigger(2 s, shift 0.5), a): true between instants while a is true, so clr's value before a frame decides whether when clr fires (issue #810). Frames at 1.5 + k s; the instants 2.5, 4.5, ... s are frames 1, 3, ..."
  parameter Boolean seq[10]={false,true,true,false,false,true,false,true,true,false}
    "a at frames 0 to 9";
  Boolean aS(start=false, fixed=true)
    "a, changing inside the frame's own sample event: the same event iteration as the SampleTrigger's instant";
  Integer n(start=1, fixed=true) "The frame's index into seq";
  Modelica.Blocks.Sources.CombiTimeTable inputs(
    table=[
      1.5, 0;
      2.5, 1;
      3.5, 1;
      4.5, 0;
      5.5, 0;
      6.5, 1;
      7.5, 0;
      8.5, 1;
      9.5, 1;
      10.5, 0],
    smoothness=Modelica.Blocks.Types.Smoothness.ConstantSegments,
    extrapolation=Modelica.Blocks.Types.Extrapolation.HoldLastPoint)
    "Column: a again, from a held table: each change is a time event of the table at the frame's instant, which OpenModelica 1.27.1 takes inside the sample's event; 1.25.1 took it a little later, in an event of its own";
  Modelica.Blocks.Math.RealToBoolean aT(threshold=0.5);
  Buildings.Controls.OBC.CDL.Logical.Sources.SampleTrigger s2(period=2, shift=0.5);
  Buildings.Controls.OBC.CDL.Logical.Not notS2;
  Buildings.Controls.OBC.CDL.Logical.Xor xorS "Xor(SampleTrigger(2 s, shift 0.5), aS)";
  Buildings.Controls.OBC.CDL.Logical.Xor xorT "Xor(SampleTrigger(2 s, shift 0.5), aT)";
  Buildings.Controls.OBC.CDL.Logical.Latch latS "u = Not(SampleTrigger(2 s, shift 0.5)), clr = Xor(SampleTrigger(2 s, shift 0.5), aS)";
  Buildings.Controls.OBC.CDL.Logical.Toggle togS "u = Not(SampleTrigger(2 s, shift 0.5)), clr = Xor(SampleTrigger(2 s, shift 0.5), aS)";
  Buildings.Controls.OBC.CDL.Logical.Latch latT "u = Not(SampleTrigger(2 s, shift 0.5)), clr = Xor(SampleTrigger(2 s, shift 0.5), aT)";
  Buildings.Controls.OBC.CDL.Logical.Toggle togT "u = Not(SampleTrigger(2 s, shift 0.5)), clr = Xor(SampleTrigger(2 s, shift 0.5), aT)";
equation
  when sample(2.5, 1) then
    n = pre(n) + 1;
    aS = seq[min(pre(n) + 1, 10)];
  end when;
  connect(inputs.y[1], aT.u);
  connect(s2.y, notS2.u);
  connect(s2.y, xorS.u1);
  xorS.u2 = aS;
  connect(s2.y, xorT.u1);
  connect(aT.y, xorT.u2);
  connect(notS2.y, latS.u);
  connect(xorS.y, latS.clr);
  connect(notS2.y, togS.u);
  connect(xorS.y, togS.clr);
  connect(notS2.y, latT.u);
  connect(xorT.y, latT.clr);
  connect(notS2.y, togT.u);
  connect(xorT.y, togT.clr);
end ClearRisePilot;
