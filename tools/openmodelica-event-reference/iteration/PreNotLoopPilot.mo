// Event-iteration pilot (issue #1193). Shows an event loop that cannot settle: Pre -> Not -> Pre,
// with nothing else in the model. Every event iteration changes the Pre's stored value, so the
// iteration never comes to rest; OpenModelica stops at initialisation when it reaches its limit of
// event iterations, and the run is expected to end that way, with no result table.
// Cited by docs/design/event-iteration.md section 3 ("A loop that cannot settle"), section 10 (the
// synthetic Pre -> Not -> Pre model) and section 13 (row J).
model PreNotLoopPilot
  "Pre -> Not -> Pre, an event loop that cannot settle; OpenModelica stops at its event-iteration limit (event-iteration note, sections 3 and 13, row J)"
  Buildings.Controls.OBC.CDL.Logical.Pre loopPre "u = Not(loopPre.y)";
  Buildings.Controls.OBC.CDL.Logical.Not loopNot "u = loopPre.y";
equation
  connect(loopPre.y, loopNot.u);
  connect(loopNot.y, loopPre.u);
end PreNotLoopPilot;
