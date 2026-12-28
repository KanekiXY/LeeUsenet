mod batch;
mod debrid;
mod http;
mod model;
mod search;
mod torrent;
mod util;

use jni::objects::{JObject, JString};
use jni::sys::jstring;
use jni::JNIEnv;
use serde_json::{json, Value};
use std::panic::{catch_unwind, AssertUnwindSafe};

fn ok(value: Value) -> String {
    json!({ "ok": true, "data": value }).to_string()
}

fn ok_with(mut value: Value) -> String {
    if let Value::Object(ref mut map) = value {
        map.insert("ok".into(), Value::Bool(true));
    }
    value.to_string()
}

fn err(message: &str) -> String {
    json!({ "ok": false, "error": message }).to_string()
}

fn dispatch(action: &str, request: &str) -> String {
    let req: Value = match serde_json::from_str(request) {
        Ok(v) => v,
        Err(_) => return err("Invalid request data."),
    };

    match action {
        "health" => ok(json!({
            "engine": "cinebridge-rust",
            "version": "1.1.0",
            "status": "healthy"
        })),
        "search" => match search::handle_search(&req) {
            Ok(data) => ok(serde_json::to_value(data).unwrap_or(Value::Null)),
            Err(e) => err(&e),
        },
        "start_search" => match search::handle_start_search(&req) {
            Ok(data) => ok(serde_json::to_value(data).unwrap_or(Value::Null)),
            Err(e) => err(&e),
        },
        "poll_search" => match search::handle_poll_search(&req) {
            Ok(data) => ok(serde_json::to_value(data).unwrap_or(Value::Null)),
            Err(e) => err(&e),
        },
        "cancel_search" => match search::handle_cancel_search(&req) {
            Ok(cancelled) => ok(json!({ "cancelled": cancelled })),
            Err(e) => err(&e),
        },
        "validate" => match debrid::validate(&req) {
            Ok(account) => ok_with(json!({ "account": account })),
            Err(e) => err(&e),
        },
        "submit" => match debrid::submit(&req) {
            Ok(result) => ok_with(json!({ "result": result })),
            Err(e) => err(&e),
        },
        "status" => match debrid::status(&req) {
            Ok(info) => ok_with(json!({ "transfer": info })),
            Err(e) => err(&e),
        },
        "links" => match debrid::links(&req) {
            Ok(links) => ok_with(json!({ "links": links })),
            Err(e) => err(&e),
        },
        "delete" => match debrid::delete(&req) {
            Ok(()) => ok_with(json!({})),
            Err(e) => err(&e),
        },
        "resolve" => match debrid::resolve(&req) {
            Ok((magnet, name)) => ok_with(json!({ "magnet": magnet, "name": name })),
            Err(e) => err(&e),
        },
        "batch_zip" => match batch::handle_batch_zip(&req) {
            Ok(outcome) => ok_with(serde_json::to_value(outcome).unwrap_or(Value::Null)),
            Err(e) => err(&e),
        },
        _ => err("Unknown native action."),
    }
}

#[no_mangle]
pub extern "system" fn Java_com_cinebridge_app_RustBridge_nativeCall(
    mut env: JNIEnv,
    _this: JObject,
    action: JString,
    request: JString,
) -> jstring {
    let action: String = env.get_string(&action).map(Into::into).unwrap_or_default();
    let request: String = env.get_string(&request).map(Into::into).unwrap_or_default();

    let output = catch_unwind(AssertUnwindSafe(|| dispatch(&action, &request)))
        .unwrap_or_else(|_| err("Native engine stopped unexpectedly."));

    env.new_string(output)
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dispatch_health() {
        let out = dispatch("health", "{}");
        assert!(out.contains("\"ok\":true"));
    }

    #[test]
    fn dispatch_bad_json() {
        let out = dispatch("search", "nope");
        assert!(out.contains("\"ok\":false"));
    }
}
