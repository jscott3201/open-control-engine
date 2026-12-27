# Run a building control sequence.

Test the logic locally or run it inside your Rust application. You supply time and readings. Open Control Engine computes the outputs.

<a class="start" href="install.md">Start from source <span aria-hidden="true">→</span></a>

<figure>
  <div class="label">Economizer · Cool air</div>
  <svg viewBox="0 0 360 175" role="img" aria-label="The 295 kelvin cutoff minus 290 kelvin outdoors gives a 5 kelvin difference. Above the 1 kelvin upper threshold, hysteresis enables the economizer.">
    <g class="wire">
      <path d="M12 56H112V78H142 M12 134H112V108H142 M188 93H245 M300 93H346"/>
      <circle cx="165" cy="93" r="23"/>
      <rect x="245" y="66" width="55" height="54" rx="4"/>
    </g>
    <path class="symbol" d="M155 93H175 M255 104H278V81H290 M255 104H267V81H290"/>
    <g class="port"><circle cx="12" cy="56" r="4"/><circle cx="12" cy="134" r="4"/><circle cx="346" cy="93" r="5"/></g>
    <g font-size="15">
      <text x="8" y="22">Cutoff</text><text x="8" y="44">295 K</text>
      <text x="8" y="100">Outdoor</text><text x="8" y="122">290 K</text>
      <text x="201" y="81">5 K</text><text x="136" y="151">Subtract</text>
      <text x="234" y="151">Hysteresis</text><text x="312" y="81" font-weight="600">true</text>
    </g>
  </svg>
  <figcaption>The difference exceeds 1 K, so <code>ecoEna</code> turns on. <a href="sequence.md">Check both cases →</a></figcaption>
</figure>

<h2 id="choose-path">Choose a starting point</h2>

<div class="paths">
  <a href="install.md">
    <span class="label">CLI</span>
    <h3>Test an economizer <span aria-hidden="true">→</span></h3>
    <p>Build the command-line tool. Check two temperature inputs and verify the enable signal in warm and cool air.</p>
  </a>
  <a href="rust.md">
    <span class="label">Rust</span>
    <h3>Embed the engine <span aria-hidden="true">→</span></h3>
    <p>Load a model once. Supply five frames of readings and watch a temperature difference fall from 6 to 2.</p>
  </a>
  <a href="design.md">
    <span class="label">Design</span>
    <h3>Trace a frame <span aria-hidden="true">→</span></h3>
    <p>Follow a reading from the host to a scheduled block and back. See who owns time, state and safety.</p>
  </a>
</div>

<h2 id="evidence-not-adjectives">Evidence and reference</h2>

<nav aria-label="Reference">
  <a href="api.md">oce-api by task</a>
  <a href="library.md">Library and ontology</a>
  <a href="../architecture.md">Architecture</a>
  <a href="../verification-evidence.md">Verification evidence</a>
</nav>
