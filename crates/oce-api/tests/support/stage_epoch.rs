//! Shared scenario inputs and frame drivers.

use oce_api::{Engine, ExecutionMode};
pub(crate) const P: f64 = 9_007_199_254_740_992.0;
pub(crate) const MODES: [ExecutionMode; 2] = [ExecutionMode::Reference, ExecutionMode::Checked];
pub(crate) fn load(mode: ExecutionMode, doc: &str) -> Engine {
    let mut engine = Engine::with_execution_mode(mode);
    let _ = engine.load_cxf(doc.as_bytes()).unwrap();
    engine
}
