//! Revalidate cold evidence before acquiring slots. Submission never reacquires them.
use super::*;
use oce_api::{FrameSlots, InputDefinition, OcError, SlotFrame, Value};
/// A live selection in original engine slot order. The host owns sampling, quality,
/// recipe execution and suspension on site changes. Never persist or renew this object.
#[derive(Debug)]
pub struct Plan {
    slots: FrameSlots,
    selected: Vec<Json>,
}
impl Report {
    /// Revalidate current site bytes, subject, executable identity, policy, inventory and
    /// ordered evidence against this report. Pass independently refreshed host facts.
    /// A changed request needs a new decision, even when the old choices still work.
    /// Returns an error for a refused report, unready engine or any mismatch.
    pub fn prepare(
        &self,
        engine: &Engine,
        request: &[u8],
        subject: &[u8],
        index: &[u8],
    ) -> Result<Plan> {
        if !self.eligible {
            return Err(invalid("ineligible"));
        }
        let (_, _, reference) = wire::read(request, subject, index)?;
        let mismatch = || invalid("mismatch");
        if hash(request) != self.request_hash
            || reference.content_id().map_err(|_| mismatch())?
                != engine.content_id().map_err(|_| mismatch())?
            || reference.non_finite_input_policy() != engine.non_finite_input_policy()
            || !same_inventory(&reference, engine)
        {
            return Err(mismatch());
        }
        let slots = engine.frame_slots().map_err(|_| mismatch())?;
        let selected = slots
            .inputs()
            .iter()
            .map(|d| {
                self.rows
                    .binary_search_by(|r| r.input.as_ref().cmp(&d.path))
                    .ok()
                    .and_then(|i| self.rows[i].selected.clone())
                    .ok_or_else(mismatch)
            })
            .collect::<Result<_>>()?;
        Ok(Plan { slots, selected })
    }
}
fn same_inventory(a: &Engine, b: &Engine) -> bool {
    let (Some(x), Some(y)) = (a.semantic_interface(), b.semantic_interface()) else {
        return false;
    };
    x.root == y.root
        && x.io == y.io
        && x.endpoints == y.endpoints
        && x.declarations.len() == y.declarations.len()
        && x.declarations.iter().zip(&y.declarations).all(|(a, b)| {
            a.iri == b.iri
                && a.direction == b.direction
                && a.io == b.io
                && a.value_type == b.value_type
                && a.links == b.links
                && a.records == b.records
                && a.projection == b.projection
        })
        && a.io().iter().eq(b.io().iter())
        && a.io()
            .keys()
            .map(|(k, r)| {
                (
                    k,
                    r.direction,
                    r.connector,
                    r.diagnostic_output,
                    r.receipt,
                    r.required,
                    &r.driver,
                    r.domain,
                )
            })
            .eq(b.io().keys().map(|(k, r)| {
                (
                    k,
                    r.direction,
                    r.connector,
                    r.diagnostic_output,
                    r.receipt,
                    r.required,
                    &r.driver,
                    r.domain,
                )
            }))
}
impl Plan {
    /// Input and corresponding selection, in submission order: `{"point": iri}`,
    /// `{"derivation": id}`, or `{"provided": id}` for an input that the host fills from its
    /// own computation.
    pub fn inputs(&self) -> impl Iterator<Item = (&InputDefinition, &Json)> {
        self.slots.inputs().iter().zip(&self.selected)
    }
    /// Submit one complete frame, time in seconds. Readiness and stale-slot errors
    /// are returned by the engine itself before execution; this is not a preflight.
    pub fn execute<'a>(
        &self,
        engine: &'a mut Engine,
        time: f64,
        values: &[Value],
    ) -> std::result::Result<SlotFrame<'a>, OcError> {
        engine.execute_slots(&self.slots, time, values)
    }
}
