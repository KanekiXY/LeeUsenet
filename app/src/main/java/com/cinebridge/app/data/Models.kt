package com.cinebridge.app.data

enum class Screen(val title: String, val eyebrow: String) {
    Search("Find something worth watching", "Discover"),
    Downloads("Your transfers", "Downloads"),
    Providers("Provider settings", "Settings"),
    Status("System status", "Status"),
}

enum class Category(val id: String, val label: String) {
    All("all", "All"),
    Movie("movie", "Movies"),
    Tv("tv", "TV Series"),
    Anime("anime", "Anime");

    companion object {
        fun fromId(id: String?): Category = entries.firstOrNull { it.id == id } ?: All
    }
}

enum class SearchSort(val label: String) {
    Relevance("Best match"),
    Seeders("Seeders"),
    Size("Size"),
    Newest("Newest"),
}

data class ProviderDef(
    val id: String,
    val name: String,
    val keyLabel: String,
    val keyHelp: String,
    val keyUrl: String,
)

val DebridProviders = listOf(
    ProviderDef(
        id = "torbox",
        name = "TorBox",
        keyLabel = "TorBox API Key",
        keyHelp = "TorBox Settings > API Key",
        keyUrl = "https://torbox.app/settings",
    ),
    ProviderDef(
        id = "realdebrid",
        name = "Real-Debrid",
        keyLabel = "Real-Debrid API Token",
        keyHelp = "Real-Debrid API token page",
        keyUrl = "https://real-debrid.com/apitoken",
    ),
    ProviderDef(
        id = "premiumize",
        name = "Premiumize",
        keyLabel = "Premiumize API Key",
        keyHelp = "Premiumize account page",
        keyUrl = "https://www.premiumize.me/account",
    ),
    ProviderDef(
        id = "alldebrid",
        name = "AllDebrid",
        keyLabel = "AllDebrid API Key",
        keyHelp = "AllDebrid API keys page",
        keyUrl = "https://alldebrid.com/apikeys/",
    ),
)

fun providerName(id: String): String =
    DebridProviders.firstOrNull { it.id == id }?.name ?: id

data class SearchResult(
    val id: String,
    val title: String,
    val source: String,
    val sourceId: String,
    val category: String,
    val sizeBytes: Long,
    val seeders: Long?,
    val leechers: Long?,
    val magnet: String,
    val torrentUrl: String,
    val infoUrl: String,
    val infoHash: String,
    val publishedAt: String,
    val year: Int = 0,
    val season: Int = 0,
    val episode: Int = 0,
    val quality: String = "",
    val format: String = "",
    val imdbId: String = "",
    val tmdbId: String = "",
)

data class SourceStatus(
    val name: String,
    val configured: Boolean,
    val ok: Boolean,
    val error: String,
    val elapsedMs: Long,
    val count: Int,
    val pending: Boolean = false,
    val circuitOpen: Boolean = false,
)

data class SearchData(
    val query: String,
    val category: String,
    val results: List<SearchResult>,
    val sources: List<SourceStatus>,
    val partial: Boolean,
    val cached: Boolean,
    val tookMs: Long,
    val searchId: String = "",
    val inProgress: Boolean = false,
    val cancelled: Boolean = false,
    val completedSources: Int = 0,
    val totalSources: Int = 0,
)

data class TransferLink(
    val url: String,
    val name: String,
    val sizeBytes: Long,
)

data class Transfer(
    val localId: String,
    val provider: String,
    val transferId: String,
    val name: String,
    val status: String,
    val message: String,
    val magnet: String,
    val torrentUrl: String,
    val infoHash: String,
    val sizeBytes: Long,
    val source: String,
    val createdAt: Long,
    val updatedAt: Long,
    val links: List<TransferLink>,
    val progress: Double,
) {
    val isActive: Boolean get() = status in setOf("queued", "processing", "unknown")
    val isReady: Boolean get() = status == "ready"
    val isFinished: Boolean get() = status in setOf("ready", "failed", "cancelled")
}

data class TransferUpdate(
    val status: String? = null,
    val name: String? = null,
    val message: String? = null,
    val progress: Double? = null,
    val sizeBytes: Long? = null,
    val infoHash: String? = null,
    val rawStatus: String? = null,
)

data class Account(
    val provider: String,
    val username: String,
    val email: String,
    val status: String,
    val premium: Boolean,
    val expiresAt: String,
) {
    fun displayIdentity(): String = username.ifBlank { email }.ifBlank { "account" }
}

data class SubmitResult(
    val provider: String,
    val transferId: String,
    val name: String,
    val status: String,
    val message: String,
)

data class NamedEndpoint(
    val name: String,
    val url: String,
    val apiKey: String,
)

object DefaultSourceUrls {
    const val TORRENTIO = "https://torrentio.strem.fun"
    const val EZTV = "https://eztvx.to"
    const val INTERNET_ARCHIVE = "https://archive.org"
    const val TORRENTS_CSV = "https://torrents-csv.com"
    const val KNABEN = "https://api.knaben.org/v1"
    const val APIBAY = "https://apibay.org"
}

data class SearchSources(
    val torrentioUrl: String = DefaultSourceUrls.TORRENTIO,
    val eztvUrl: String = DefaultSourceUrls.EZTV,
    val internetArchiveUrl: String = DefaultSourceUrls.INTERNET_ARCHIVE,
    val torrentsCsvUrl: String = DefaultSourceUrls.TORRENTS_CSV,
    val knabenUrl: String = DefaultSourceUrls.KNABEN,
    val apibayUrl: String = DefaultSourceUrls.APIBAY,
    val prowlarrUrl: String = "",
    val prowlarrKey: String = "",
    val jackettUrl: String = "",
    val jackettKey: String = "",
    val torznab: String = "",
) {
    val torrentioConfigured: Boolean get() = torrentioUrl.isNotBlank()
    val eztvConfigured: Boolean get() = eztvUrl.isNotBlank()
    val internetArchiveConfigured: Boolean get() = internetArchiveUrl.isNotBlank()
    val torrentsCsvConfigured: Boolean get() = torrentsCsvUrl.isNotBlank()
    val knabenConfigured: Boolean get() = knabenUrl.isNotBlank()
    val apibayConfigured: Boolean get() = apibayUrl.isNotBlank()
    val prowlarrConfigured: Boolean get() = prowlarrUrl.isNotBlank() && prowlarrKey.isNotBlank()
    val jackettConfigured: Boolean get() = jackettUrl.isNotBlank() && jackettKey.isNotBlank()

    fun torznabEndpoints(): List<NamedEndpoint> {
        return torznab.split(';', '\n')
            .map { it.trim() }
            .filter { it.isNotEmpty() }
            .mapNotNull { line ->
                val parts = line.split('|')
                if (parts.size < 3) return@mapNotNull null
                val name = parts[0].trim().ifBlank { "torznab" }
                val url = parts[1].trim()
                val key = parts[2].trim()
                val validUrl = url.startsWith("http://", ignoreCase = true) ||
                    url.startsWith("https://", ignoreCase = true)
                if (!validUrl || key.isBlank()) null
                else NamedEndpoint(name = name, url = url, apiKey = key)
            }
    }

    fun configuredSourceNames(): List<Pair<String, Boolean>> {
        val sources = mutableListOf<Pair<String, Boolean>>()
        sources += "torrentio" to torrentioConfigured
        sources += "eztv" to eztvConfigured
        sources += "internetarchive" to internetArchiveConfigured
        sources += "torrents-csv" to torrentsCsvConfigured
        sources += "knaben" to knabenConfigured
        sources += "apibay" to apibayConfigured
        sources += "prowlarr" to prowlarrConfigured
        sources += "jackett" to jackettConfigured
        torznabEndpoints().forEach { sources += it.name to true }
        return sources
    }
}

data class SearchTarget(
    val title: String,
    val magnet: String,
    val torrentUrl: String,
    val infoHash: String,
    val sizeBytes: Long,
    val source: String,
    val manual: Boolean,
)

data class SendDialogState(
    val target: SearchTarget,
    val providerId: String = "",
    val confirmed: Boolean = false,
    val submitting: Boolean = false,
    val phase: String = "",
    val error: String = "",
)

enum class SearchPhase { Idle, Loading, Success, Error }

data class SearchUiState(
    val phase: SearchPhase = SearchPhase.Idle,
    val data: SearchData? = null,
    val error: String = "",
    val filterSource: String = "",
    val filterQuality: String = "",
    val sortBy: SearchSort = SearchSort.Relevance,
)
