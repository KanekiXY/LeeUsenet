package com.cinebridge.app.data

import org.json.JSONObject
import java.util.Locale

/**
 * Data models and filename helpers for the batch ZIP download feature.
 */
data class BatchZipItem(
    val id: String = "",
    val title: String = "",
    val kind: String = "",
    val torrentUrl: String = "",
    val url: String = "",
    val magnet: String = "",
    val filename: String = "",
    val path: String = "",
) {
    fun toJson(): JSONObject = JSONObject().apply {
        put("id", id)
        put("title", title)
        if (kind.isNotBlank()) put("kind", kind)
        if (torrentUrl.isNotBlank()) put("torrentUrl", torrentUrl)
        if (url.isNotBlank()) put("url", url)
        if (magnet.isNotBlank()) put("magnet", magnet)
        if (filename.isNotBlank()) put("filename", filename)
        if (path.isNotBlank()) put("path", path)
    }
}

data class BatchZipOutcome(
    val path: String,
    val filename: String,
    val sizeBytes: Long,
    val entryCount: Int,
    val entries: List<String>,
    val failures: List<String>,
    val warnings: List<String>,
    val itemCount: Int,
)

data class EpisodeInfo(val season: Int, val episode: Int)

data class SeasonBase(val base: String, val season: Int)

data class PendingZipSave(
    val id: String,
    val cachePath: String,
    val filename: String,
    val successMessage: String,
    val launched: Boolean = false,
)

data class TransferZipState(
    val busy: Boolean = false,
    val mode: String = "all",
    val count: Int = 0,
    val error: String = "",
)

object BatchZip {
    const val DEFAULT_MAX_ITEMS = 20
    const val HARD_MAX_ITEMS = 100
    const val MIME_TYPE = "application/zip"

    private val videoExtension = Regex("\\.(mkv|mp4|avi|mov|m4v|webm|ts)$", RegexOption.IGNORE_CASE)
    private val seasonEpisode = Regex("\\bS(\\d{1,2})[ ._-]*E(\\d{1,3})\\b", RegexOption.IGNORE_CASE)
    private val nxnn = Regex("\\b(\\d{1,2})x(\\d{1,3})\\b", RegexOption.IGNORE_CASE)
    private val episodeOnly = Regex("\\b(?:Episode|Ep|E)[ ._-]*(\\d{1,3})\\b", RegexOption.IGNORE_CASE)
    private val seasonTitle = Regex(
        "^(.+?)[\\s._-]*(?:\\bS(\\d{1,2})\\b|\\bSeason[\\s._-]*(\\d{1,2})\\b)",
        RegexOption.IGNORE_CASE,
    )
    private val nonAlphanumeric = Regex("[^A-Za-z0-9]+")
    private val repeatedDots = Regex("\\.+")
    private val edgeDots = Regex("^\\.+|\\.+$")

    fun maxItems(configured: Int = 0): Int =
        if (configured > 0) configured.coerceAtMost(HARD_MAX_ITEMS) else DEFAULT_MAX_ITEMS

    fun isHttpUrl(value: String): Boolean {
        val trimmed = value.trim()
        return trimmed.startsWith("http://", ignoreCase = true) ||
            trimmed.startsWith("https://", ignoreCase = true)
    }

    fun sanitizeZipBase(raw: String): String =
        raw.replace(videoExtension, "")
            .replace(nonAlphanumeric, ".")
            .replace(repeatedDots, ".")
            .replace(edgeDots, "")

    fun parseEpisodeInfo(name: String): EpisodeInfo {
        seasonEpisode.find(name)?.let { match ->
            return EpisodeInfo(match.groupValues[1].toInt(), match.groupValues[2].toInt())
        }
        nxnn.find(name)?.let { match ->
            return EpisodeInfo(match.groupValues[1].toInt(), match.groupValues[2].toInt())
        }
        episodeOnly.find(name)?.let { match ->
            return EpisodeInfo(0, match.groupValues[1].toInt())
        }
        return EpisodeInfo(0, 0)
    }

    fun deriveSeasonBase(title: String): SeasonBase {
        var raw = title.trim().replace(videoExtension, "")
        var season = 0
        seasonTitle.find(raw)?.let { match ->
            raw = match.groupValues[1]
            val digits = match.groupValues[2].ifBlank { match.groupValues[3] }
            season = digits.toIntOrNull() ?: 0
        }
        return SeasonBase(sanitizeZipBase(raw).ifBlank { "Season" }, season)
    }

    fun padEpisode(number: Int): String =
        String.format(Locale.US, "%02d", number.coerceAtLeast(0))

    fun buildZipFilename(
        transferName: String,
        linkNames: List<String>,
        indices: List<Int>,
        isAll: Boolean,
    ): String {
        val derived = deriveSeasonBase(transferName)
        var season = derived.season
        if (season <= 0) {
            season = indices
                .asSequence()
                .map { parseEpisodeInfo(linkNames.getOrElse(it) { "" }).season }
                .firstOrNull { it > 0 } ?: 0
        }
        val parts = mutableListOf(derived.base)
        if (season > 0) parts += "S${padEpisode(season)}"
        if (isAll) {
            parts += "ALL"
            return parts.joinToString(".") + ".zip"
        }
        val episodes = indices.map { parseEpisodeInfo(linkNames.getOrElse(it) { "" }).episode }
        val unique = episodes.filter { it > 0 }.distinct().sorted()
        val range = when {
            unique.size != indices.size || unique.isEmpty() -> "${indices.size}EP"
            unique.size == 1 -> "E${padEpisode(unique[0])}"
            unique.indices.all { i -> i == 0 || unique[i] == unique[i - 1] + 1 } ->
                "E${padEpisode(unique.first())}-E${padEpisode(unique.last())}"
            unique.size <= 8 -> unique.joinToString(",") { "E${padEpisode(it)}" }
            else -> "${indices.size}EP"
        }
        parts += range
        return parts.joinToString(".") + ".zip"
    }
}
