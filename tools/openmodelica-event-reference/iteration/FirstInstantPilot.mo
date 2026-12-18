// Event-iteration pilot (issue #1193). Shows the first instant alone, with no sample and no other
// event in the model: Integers.Change on a constant 3 with pre_u_start = 0, with an OnCounter on
// y and one on up; Pre of a constant true with pre_u_start = false, with an OnCounter and a Latch
// behind it; and Change of a constant true with pre_u_start = false, with an OnCounter. Each input
// starts off its pre_u_start, so each block has an initialisation pulse or rise to show or not.
// The same blocks are row F of EventIterationPilot, beside the other rows' events.
// Cited by docs/design/event-iteration.md section 2 ("The first frame"), section 5 (decision D3),
// section 10 (the synthetic first-frame model) and section 13 (row F).
model FirstInstantPilot
  "The first instant alone: Integers.Change, Pre and Change whose inputs start off pre_u_start, each into a counter (event-iteration note, sections 2, 5 and 13, row F; decision D3)"
  package L = Buildings.Controls.OBC.CDL.Logical;
  package I = Buildings.Controls.OBC.CDL.Integers;
  L.Sources.Constant fal(k=false);
  L.Sources.Constant tru(k=true);
  I.Sources.Constant three(k=3);
  I.Change ich(pre_u_start=0) "u = 3 from the start";
  I.OnCounter cIchY(y_start=0) "trigger = ich.y";
  I.OnCounter cIchUp(y_start=0) "trigger = ich.up";
  L.Pre preT(pre_u_start=false) "u true from the start";
  I.OnCounter cPreT(y_start=0) "trigger = preT.y";
  L.Latch latPreT "u = preT.y, clr = false";
  L.Change chT(pre_u_start=false) "u true from the start";
  I.OnCounter cChT(y_start=0) "trigger = chT.y";
equation
  connect(three.y, ich.u);
  connect(ich.y, cIchY.trigger);
  connect(fal.y, cIchY.reset);
  connect(ich.up, cIchUp.trigger);
  connect(fal.y, cIchUp.reset);
  connect(tru.y, preT.u);
  connect(preT.y, cPreT.trigger);
  connect(fal.y, cPreT.reset);
  connect(preT.y, latPreT.u);
  connect(fal.y, latPreT.clr);
  connect(tru.y, chT.u);
  connect(chT.y, cChT.trigger);
  connect(fal.y, cChT.reset);
end FirstInstantPilot;
