//! Adapts the canonical protocol handler to WebAssembly.
//! `AnalysisOwner` owns only a `ProtocolHandler` and no additional session state.
use analysis::ProtocolHandler;
use wasm_bindgen::prelude::*;

/// Owns the protocol handler for one worker.
/// The handler owns the only mutable analysis session.
#[wasm_bindgen]
pub struct AnalysisOwner {
    handler: ProtocolHandler,
}

#[wasm_bindgen]
impl AnalysisOwner {
    /// Creates an owner with no active session and a zero request high-water mark.
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self {
            handler: ProtocolHandler::new(),
        }
    }

    /// Handles JSON request text with the owned `ProtocolHandler`.
    /// Returns response JSON text on success.
    /// Maps an unidentifiable protocol fault to `Err(JsValue)` containing the
    /// string `"invalid-request"`. The worker lets this thrown string reach its
    /// fatal error path.
    pub fn handle(&mut self, request: &str) -> Result<String, JsValue> {
        self.handler
            .handle(request)
            .map_err(|error| JsValue::from_str(error.code()))
    }
}

impl Default for AnalysisOwner {
    fn default() -> Self {
        Self::new()
    }
}
