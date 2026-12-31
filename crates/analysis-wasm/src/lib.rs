use analysis::ProtocolHandler;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct AnalysisOwner {
    handler: ProtocolHandler,
}

#[wasm_bindgen]
impl AnalysisOwner {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self {
            handler: ProtocolHandler::new(),
        }
    }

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
