model SampledIntegrandPilot
  "REFERENCE ONLY: a sample converted to Real and integrated by CDL.Reals.IntegratorWithReset stays 0 (issue #1215)"
  // No test compares the engine with this run yet. A sample is true at an instant, so it has no
  // width and its integral is 0. Until event iteration (issue #1166) the engine evaluates a frame
  // in one pass, holds the sample until the next frame and integrates it for that long. The
  // comparison belongs to that issue.
  Buildings.Controls.OBC.CDL.Logical.Sources.SampleTrigger sampler(period=2, shift=1)
    "True at 1, 3, 5, 7 and 9 s";
  Buildings.Controls.OBC.CDL.Conversions.BooleanToReal converted;
  Buildings.Controls.OBC.CDL.Reals.IntegratorWithReset integral(k=1, y_start=0);
  Buildings.Controls.OBC.CDL.Integers.OnCounter samples(y_start=0)
    "Counts the samples, so the table shows that they fired";
equation
  connect(sampler.y, converted.u);
  connect(converted.y, integral.u);
  connect(sampler.y, samples.trigger);
  integral.y_reset_in = 0;
  integral.trigger = false;
  samples.reset = false;
end SampledIntegrandPilot;
