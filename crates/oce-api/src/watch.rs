//! Stateless, key-selected reads of current output connector values.
//!
//! This module registers no watches, stores no watch state, and has no presence on the tick path.

use oce_model::Value;

use crate::{Engine, OcError};

impl Engine {
    /// Reads selected output point values in caller order.
    ///
    /// This is latest-state, non-receipt inspection, not an immutable execution result. Load,
    /// restore and parameter resume can replace the observed state without executing a frame.
    /// A later accepted frame at the same model time is another transition. Use
    /// [`crate::CompletedFrame`] for correlated boundary outputs and warnings. Exclusive mutable
    /// execution and immutable inspection borrows prevent torn reads.
    ///
    /// Keys name either of two identity spaces: every **output connector path** (the authored
    /// `@id` of the connector's host-visible identity node), and every **driven root-declared
    /// boundary-output IRI** (the top composite's `S231:hasOutput` contract), which resolves as
    /// a read alias to its driving connector's slot — a declared name and its driver are two
    /// distinct keys returning bit-equal values. An undriven declared output resolves nowhere;
    /// its load-time `UndrivenBoundaryOutput` warning is its only representation. Both spellings are expanded against the
    /// document `@context` to canonical absolute form at ingest, so the same key names the same
    /// point across loads of the same document — including a document re-serialized between
    /// compact and expanded spellings. An instance path identifies a block, not a connector,
    /// and is never a valid key.
    ///
    /// Returned pairs echo the supplied keys, including duplicates; on an untainted engine an
    /// empty `points` slice returns `Ok` with an empty vector. If duplicate output paths exist
    /// in the model, the first connector wins, matching [`Engine::get_output`]. Callers with owned
    /// `String` paths can create a key slice with
    /// `paths.iter().map(String::as_str).collect::<Vec<_>>()`.
    ///
    /// ```
    /// use oce_api::{Engine, Value};
    ///
    /// let cxf = br##"{
    ///   "@context": {
    ///     "S231": "http://data.ashrae.org/S231#",
    ///     "base": "http://example.org#"
    ///   },
    ///   "@graph": [
    ///     {
    ///       "@id": "http://example.org#Example",
    ///       "@type": "S231:Block",
    ///       "S231:label": "Example",
    ///       "S231:containsBlock": [
    ///         { "@id": "http://example.org#Example.con" },
    ///         { "@id": "http://example.org#Example.gain" }
    ///       ],
    ///       "S231:hasOutput": { "@id": "http://example.org#Example.y" }
    ///     },
    ///     {
    ///       "@id": "http://example.org#Example.con",
    ///       "@type": "http://example.org#Buildings.Controls.OBC.CDL.Reals.Sources.Constant",
    ///       "S231:label": "con",
    ///       "S231:hasParameter": { "@id": "http://example.org#Example.con.k" },
    ///       "S231:hasOutput": { "@id": "http://example.org#Example.con.y" }
    ///     },
    ///     {
    ///       "@id": "http://example.org#Example.con.k",
    ///       "S231:value": {
    ///         "@value": "2.0",
    ///         "@type": "http://www.w3.org/2001/XMLSchema#double"
    ///       }
    ///     },
    ///     {
    ///       "@id": "http://example.org#Example.con.y",
    ///       "@type": "S231:RealOutput",
    ///       "S231:isOfDataType": { "@id": "S231:Real" },
    ///       "S231:isConnectedTo": { "@id": "http://example.org#Example.gain.u" }
    ///     },
    ///     {
    ///       "@id": "http://example.org#Example.gain",
    ///       "@type": "http://example.org#Buildings.Controls.OBC.CDL.Reals.MultiplyByParameter",
    ///       "S231:label": "gain",
    ///       "S231:hasParameter": { "@id": "http://example.org#Example.gain.k" },
    ///       "S231:hasInput": { "@id": "http://example.org#Example.gain.u" },
    ///       "S231:hasOutput": { "@id": "http://example.org#Example.gain.y" }
    ///     },
    ///     {
    ///       "@id": "http://example.org#Example.gain.k",
    ///       "S231:value": {
    ///         "@value": "3.0",
    ///         "@type": "http://www.w3.org/2001/XMLSchema#double"
    ///       }
    ///     },
    ///     {
    ///       "@id": "http://example.org#Example.gain.u",
    ///       "@type": "S231:RealInput",
    ///       "S231:isOfDataType": { "@id": "S231:Real" }
    ///     },
    ///     {
    ///       "@id": "http://example.org#Example.gain.y",
    ///       "@type": "S231:RealOutput",
    ///       "S231:isOfDataType": { "@id": "S231:Real" },
    ///       "S231:isConnectedTo": { "@id": "http://example.org#Example.y" }
    ///     },
    ///     {
    ///       "@id": "http://example.org#Example.y",
    ///       "@type": "S231:RealOutput",
    ///       "S231:isOfDataType": { "@id": "S231:Real" }
    ///     }
    ///   ]
    /// }"##;
    /// let mut engine = Engine::new();
    /// let _ = engine.load_cxf(cxf)?;
    /// // The multiply's output has an upstream input, so its slot is 0.0 until a tick runs —
    /// // reading it before and after pins that watch returns exactly tick t's values.
    /// let before = engine.watch(&["http://example.org#Example.gain.y"])?;
    /// assert!(before[0].1.bit_eq(&Value::Real(0.0)));
    /// let prepared = engine.prepare_frame(0.0, &[])?;
    /// let _completed = engine.execute_frame(prepared)?;
    /// let after = engine.watch(&["http://example.org#Example.gain.y"])?;
    /// assert!(after[0].1.bit_eq(&Value::Real(6.0)));
    /// # Ok::<(), oce_api::OcError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`crate::EngineStateError::FrameTainted`] inside [`OcError::State`] after an
    /// interrupted frame, even for an empty slice. Otherwise [`OcError::UnknownPoint`] names
    /// the first unresolvable key in caller order. This method never panics.
    pub fn watch(&self, points: &[&str]) -> Result<Vec<(String, Value)>, OcError> {
        self.ensure_frame_untainted()?;
        let connectors = points
            .iter()
            .map(|point| {
                self.io
                    .resolve_output(point)
                    .ok_or_else(|| OcError::UnknownPoint {
                        path: (*point).to_owned(),
                    })
            })
            .collect::<Result<Vec<_>, _>>()?;

        Ok(points
            .iter()
            .zip(connectors)
            .map(|(point, connector)| {
                (
                    (*point).to_owned(),
                    self.state.values[connector.0 as usize].clone(),
                )
            })
            .collect())
    }
}
