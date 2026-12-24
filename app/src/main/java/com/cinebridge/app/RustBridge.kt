package com.cinebridge.app

import org.json.JSONObject

/**
 * Thin, failure-safe bridge to the Rust engine. All network and business logic
 * runs in Rust; this method only marshals JSON strings across JNI.
 */
object RustBridge {
    private val loaded: Boolean = runCatching {
        System.loadLibrary("cinebridge_rust")
    }.isSuccess

    @JvmStatic
    private external fun nativeCall(action: String, request: String): String

    fun call(action: String, request: String): String {
        if (!loaded) {
            return JSONObject()
                .put("ok", false)
                .put("error", "The native engine could not be loaded on this device.")
                .toString()
        }
        return try {
            nativeCall(action, request)
        } catch (_: Throwable) {
            JSONObject()
                .put("ok", false)
                .put("error", "The native engine stopped unexpectedly.")
                .toString()
        }
    }
}
