package com.cinebridge.app.data

import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.TimeZone
import kotlin.math.abs

object Format {
    fun bytes(bytes: Long): String {
        if (bytes <= 0) return "—"
        val units = listOf("B", "KB", "MB", "GB", "TB")
        var value = bytes.toDouble()
        var index = 0
        while (value >= 1024 && index < units.lastIndex) {
            value /= 1024
            index++
        }
        val digits = when {
            index == 0 -> 0
            value >= 100 -> 0
            value >= 10 -> 1
            else -> 2
        }
        return String.format(Locale.US, "%.${digits}f %s", value, units[index])
    }

    fun date(epochMillis: Long): String {
        if (epochMillis <= 0) return "—"
        val format = SimpleDateFormat("MMM d, yyyy, h:mm a", Locale.US)
        return format.format(Date(epochMillis))
    }

    fun relative(epochMillis: Long): String {
        if (epochMillis <= 0) return "—"
        val seconds = ((System.currentTimeMillis() - epochMillis) / 1000).coerceAtLeast(0)
        return when {
            seconds < 60 -> "just now"
            seconds < 3600 -> "${seconds / 60}m ago"
            seconds < 86_400 -> "${seconds / 3600}h ago"
            else -> "${seconds / 86_400}d ago"
        }
    }

    fun isoDate(iso: String): String {
        if (iso.isBlank()) return "—"
        val parsed = parseIsoMillis(iso) ?: return iso
        return date(parsed)
    }

    fun isoRelative(iso: String): String {
        if (iso.isBlank()) return ""
        val parsed = parseIsoMillis(iso) ?: return ""
        return relative(parsed)
    }

    private fun parseIsoMillis(iso: String): Long? {
        val patterns = listOf(
            "yyyy-MM-dd'T'HH:mm:ss'Z'",
            "yyyy-MM-dd'T'HH:mm:ssXXX",
            "yyyy-MM-dd'T'HH:mm:ss.SSSXXX",
            "yyyy-MM-dd'T'HH:mm:ss",
            "yyyy-MM-dd",
        )
        for (pattern in patterns) {
            val parsed = runCatching {
                SimpleDateFormat(pattern, Locale.US).apply {
                    timeZone = TimeZone.getTimeZone("UTC")
                }.parse(iso)
            }.getOrNull()
            if (parsed != null) return parsed.time
        }
        return null
    }

    fun statusLabel(status: String): String = when (status) {
        "queued" -> "Queued"
        "processing" -> "Processing"
        "ready" -> "Ready"
        "failed" -> "Failed"
        "cancelled" -> "Cancelled"
        else -> "Unknown"
    }

    fun categoryLabel(category: String): String = when (category) {
        "movie" -> "Movie"
        "tv" -> "TV"
        "anime" -> "Anime"
        else -> "All"
    }

    fun truncate(value: String, max: Int): String {
        if (value.length <= max) return value
        return value.take(max - 1) + "…"
    }

    fun progress(progress: Double): String =
        "${progress.coerceIn(0.0, 100.0).toInt()}%"

    fun plural(count: Int, singular: String, plural: String = "${singular}s"): String =
        "$count ${if (abs(count) == 1) singular else plural}"
}
