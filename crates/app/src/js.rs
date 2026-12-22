//! `web/platform.js` の呼び出し口。
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    /// 次に触るべき場所へフォーカスを移す（読み上げとキーボードのため）
    #[wasm_bindgen(js_namespace = em)]
    pub fn focus(selector: &str);
    /// 手前の面を閉じたら、開く前の場所へ戻す
    #[wasm_bindgen(js_namespace = em)]
    pub fn refocus();
    #[wasm_bindgen(js_namespace = em, catch)]
    pub async fn load() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_namespace = em, catch)]
    pub async fn put(json: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_namespace = em, catch)]
    pub async fn del(key: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_namespace = em)]
    pub fn persist();
    #[wasm_bindgen(js_namespace = em)]
    pub fn get(key: &str) -> Option<String>;
    #[wasm_bindgen(js_namespace = em)]
    pub fn set(key: &str, value: &str);
    #[wasm_bindgen(js_namespace = em)]
    pub fn sfx(name: &str, n: u32);
    #[wasm_bindgen(js_namespace = em)]
    pub fn buzz(ms: u32);
    #[wasm_bindgen(js_namespace = em)]
    pub fn reduced() -> bool;
    #[wasm_bindgen(js_namespace = em)]
    pub fn save(name: &str, text: &str);
    #[wasm_bindgen(js_namespace = em, catch)]
    pub async fn pick() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_namespace = em)]
    pub fn ready();
}
