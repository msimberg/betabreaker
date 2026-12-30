use analysis::{CreateError, DisposeError, SessionId, SessionOwner};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct AnalysisOwner {
    owner: SessionOwner,
}

#[wasm_bindgen]
impl AnalysisOwner {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self {
            owner: SessionOwner::new(),
        }
    }

    pub fn create(&mut self) -> Result<String, JsValue> {
        self.owner
            .create()
            .map(|id| id.to_string())
            .map_err(|error| {
                let CreateError::ActiveSession = error;
                JsValue::from_str("session-exists")
            })
    }

    pub fn dispose(&mut self, session_id: &str) -> Result<(), JsValue> {
        let id = session_id
            .parse::<SessionId>()
            .map_err(|_| JsValue::from_str("invalid-session-id"))?;

        self.owner.dispose(id).map_err(|error| {
            let code = match error {
                DisposeError::NoActiveSession => "no-session",
                DisposeError::SessionMismatch => "session-mismatch",
            };
            JsValue::from_str(code)
        })
    }
}

impl Default for AnalysisOwner {
    fn default() -> Self {
        Self::new()
    }
}
