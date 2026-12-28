package com.cinebridge.app.data

import com.cinebridge.app.RustBridge
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

class ApiException(message: String) : Exception(message)

class CineBridgeRepository(private val prefs: PrefsStore) {

    suspend fun search(
        query: String,
        category: Category,
        sources: SearchSources,
        bypassCache: Boolean = false,
    ): SearchData = withContext(Dispatchers.IO) {
        val request = buildSearchRequest(query, category, sources, bypassCache)
        parseSearchData(call("search", request).dataObject())
    }

    suspend fun startSearch(
        query: String,
        category: Category,
        sources: SearchSources,
        bypassCache: Boolean = false,
    ): SearchData = withContext(Dispatchers.IO) {
        val request = buildSearchRequest(query, category, sources, bypassCache)
        parseSearchData(call("start_search", request).dataObject())
    }

    suspend fun pollSearch(searchId: String): SearchData = withContext(Dispatchers.IO) {
        val request = JSONObject().put("searchId", searchId)
        parseSearchData(call("poll_search", request).dataObject())
    }

    suspend fun cancelSearch(searchId: String): Boolean = withContext(Dispatchers.IO) {
        if (searchId.isBlank()) return@withContext false
        runCatching {
            val response = call("cancel_search", JSONObject().put("searchId", searchId))
            response.optJSONObject("data")?.optBoolean("cancelled") ?: false
        }.getOrDefault(false)
    }

    private fun buildSearchRequest(
        query: String,
        category: Category,
        sources: SearchSources,
        bypassCache: Boolean,
    ): JSONObject {
        val request = JSONObject()
            .put("query", query)
            .put("category", category.id)
            .put("limit", 80)
            .put("timeoutMs", 12_000)
            .put("bypassCache", bypassCache)
            .put("torrentioUrl", sources.torrentioUrl.trim())
            .put("eztvUrl", sources.eztvUrl.trim())
            .put("internetArchiveUrl", sources.internetArchiveUrl.trim())
            .put("torrentsCsvUrl", sources.torrentsCsvUrl.trim())
            .put("knabenUrl", sources.knabenUrl.trim())
            .put("apibayUrl", sources.apibayUrl.trim())
        if (sources.prowlarrUrl.isNotBlank() || sources.prowlarrKey.isNotBlank()) {
            request.put(
                "prowlarr",
                JSONObject()
                    .put("url", sources.prowlarrUrl.trim())
                    .put("apiKey", sources.prowlarrKey.trim()),
            )
        }
        if (sources.jackettUrl.isNotBlank() || sources.jackettKey.isNotBlank()) {
            request.put(
                "jackett",
                JSONObject()
                    .put("url", sources.jackettUrl.trim())
                    .put("apiKey", sources.jackettKey.trim()),
            )
        }
        val endpoints = JSONArray()
        sources.torznabEndpoints().forEach { endpoint ->
            endpoints.put(
                JSONObject()
                    .put("name", endpoint.name)
                    .put("url", endpoint.url)
                    .put("apiKey", endpoint.apiKey),
            )
        }
        request.put("torznab", endpoints)
        return request
    }

    suspend fun validateProvider(provider: String, apiKey: String): Account =
        withContext(Dispatchers.IO) {
            val response = call(
                "validate",
                JSONObject().put("provider", provider).put("apiKey", apiKey.trim()),
            )
            val account = response.optJSONObject("account") ?: throw ApiException("The provider did not return account details.")
            Account(
                provider = account.optString("provider", provider),
                username = account.optString("username"),
                email = account.optString("email"),
                status = account.optString("status"),
                premium = account.optBoolean("premium"),
                expiresAt = account.optString("expiresAt"),
            )
        }

    suspend fun submit(
        provider: String,
        apiKey: String,
        magnet: String,
        torrentUrl: String,
        name: String,
    ): SubmitResult = withContext(Dispatchers.IO) {
        val request = JSONObject()
            .put("provider", provider)
            .put("apiKey", apiKey.trim())
            .put("name", name.trim())
        if (magnet.isNotBlank()) request.put("magnet", magnet.trim())
        if (torrentUrl.isNotBlank()) request.put("torrentUrl", torrentUrl.trim())
        val response = call("submit", request)
        val result = response.optJSONObject("result") ?: throw ApiException("The provider did not return a transfer.")
        val transferId = result.optString("transferId")
        if (transferId.isBlank()) throw ApiException("The provider did not return a transfer ID.")
        SubmitResult(
            provider = result.optString("provider", provider),
            transferId = transferId,
            name = result.optString("name", name),
            status = result.optString("status", "queued"),
            message = result.optString("message"),
        )
    }

    suspend fun status(provider: String, apiKey: String, transferId: String): TransferSnapshot =
        withContext(Dispatchers.IO) {
            val response = call(
                "status",
                JSONObject()
                    .put("provider", provider)
                    .put("apiKey", apiKey.trim())
                    .put("transferId", transferId),
            )
            val transfer = response.optJSONObject("transfer") ?: throw ApiException("The provider returned no transfer details.")
            parseTransferSnapshot(transfer)
        }

    suspend fun links(provider: String, apiKey: String, transferId: String): List<TransferLink> =
        withContext(Dispatchers.IO) {
            val response = call(
                "links",
                JSONObject()
                    .put("provider", provider)
                    .put("apiKey", apiKey.trim())
                    .put("transferId", transferId),
            )
            response.optJSONArray("links").objects().map { link ->
                TransferLink(
                    url = link.optString("url"),
                    name = link.optString("name"),
                    sizeBytes = link.optLong("sizeBytes"),
                )
            }.filter { it.url.isNotBlank() }
        }

    suspend fun deleteTransfer(provider: String, apiKey: String, transferId: String) =
        withContext(Dispatchers.IO) {
            call(
                "delete",
                JSONObject()
                    .put("provider", provider)
                    .put("apiKey", apiKey.trim())
                    .put("transferId", transferId),
            )
            Unit
        }

    suspend fun resolveTorrent(torrentUrl: String): Pair<String, String> =
        withContext(Dispatchers.IO) {
            val response = call("resolve", JSONObject().put("torrentUrl", torrentUrl.trim()))
            val magnet = response.optString("magnet")
            if (magnet.isBlank()) throw ApiException("Could not read a magnet link from that .torrent URL.")
            magnet to response.optString("name")
        }

    suspend fun batchZip(
        outPath: String,
        filename: String,
        items: List<BatchZipItem>,
    ): BatchZipOutcome = withContext(Dispatchers.IO) {
        val request = JSONObject()
            .put("outPath", outPath)
            .put("maxItems", BatchZip.DEFAULT_MAX_ITEMS)
        if (filename.isNotBlank()) request.put("filename", filename.trim())
        val array = JSONArray()
        items.forEach { array.put(it.toJson()) }
        request.put("items", array)
        val response = call("batch_zip", request)
        BatchZipOutcome(
            path = response.optString("path"),
            filename = response.optString("filename"),
            sizeBytes = response.optLong("sizeBytes"),
            entryCount = response.optInt("entryCount"),
            entries = response.optJSONArray("entries").strings(),
            failures = response.optJSONArray("failures").strings(),
            warnings = response.optJSONArray("warnings").strings(),
            itemCount = response.optInt("itemCount"),
        )
    }

    suspend fun health(): Boolean = withContext(Dispatchers.IO) {
        runCatching {
            val response = call("health", JSONObject())
            response.optJSONObject("data")?.optString("status") == "healthy"
        }.getOrDefault(false)
    }

    fun providerKey(providerId: String): String = prefs.providerKey(providerId)

    fun providerKeys(): Map<String, String> = prefs.providerKeys()

    fun saveProviderKey(providerId: String, key: String): Boolean =
        prefs.saveProviderKey(providerId, key)

    fun loadSources(): SearchSources = prefs.loadSources()

    fun saveSources(sources: SearchSources): Boolean = prefs.saveSources(sources)

    fun loadTransfers(): List<Transfer> = prefs.loadTransfers()

    fun saveTransfers(transfers: List<Transfer>) = prefs.saveTransfers(transfers)

    fun lastCategory(): String = prefs.lastCategory()

    fun saveLastCategory(category: String) = prefs.saveLastCategory(category)

    fun storageHealthy(): Boolean = prefs.storageHealthy()

    private fun call(action: String, request: JSONObject): JSONObject {
        val raw = RustBridge.call(action, request.toString())
        val response = try {
            JSONObject(raw)
        } catch (_: Exception) {
            throw ApiException("The native engine returned an unreadable response.")
        }
        if (!response.optBoolean("ok")) {
            val message = response.optString("error").ifBlank { "The request failed." }
            throw ApiException(message)
        }
        return response
    }

    private fun JSONObject.dataObject(): JSONObject =
        optJSONObject("data") ?: throw ApiException("The native engine returned no data.")

    private fun JSONArray?.strings(): List<String> {
        val array = this ?: return emptyList()
        return buildList {
            for (index in 0 until array.length()) {
                val value = array.optString(index)
                if (value.isNotBlank()) add(value)
            }
        }
    }

    private fun JSONArray?.objects(): List<JSONObject> {
        val array = this ?: return emptyList()
        return buildList {
            for (index in 0 until array.length()) {
                array.optJSONObject(index)?.let(::add)
            }
        }
    }

    private fun parseSearchData(data: JSONObject): SearchData {
        return SearchData(
            query = data.optString("query"),
            category = data.optString("category", "all"),
            results = data.optJSONArray("results").objects().map(::parseSearchResult),
            sources = data.optJSONArray("sources").objects().map(::parseSourceStatus),
            partial = data.optBoolean("partial"),
            cached = data.optBoolean("cached"),
            tookMs = data.optLong("tookMs"),
            searchId = data.optString("searchId"),
            inProgress = data.optBoolean("inProgress"),
            cancelled = data.optBoolean("cancelled"),
            completedSources = data.optInt("completedSources"),
            totalSources = data.optInt("totalSources"),
        )
    }

    private fun parseSearchResult(json: JSONObject): SearchResult {
        return SearchResult(
            id = json.optString("id"),
            title = json.optString("title", "Untitled"),
            source = json.optString("source", "unknown"),
            sourceId = json.optString("sourceId"),
            category = json.optString("category", "all"),
            sizeBytes = json.optLong("sizeBytes"),
            seeders = json.optionalLong("seeders"),
            leechers = json.optionalLong("leechers"),
            magnet = json.optString("magnet"),
            torrentUrl = json.optString("torrentUrl"),
            infoUrl = json.optString("infoUrl"),
            infoHash = json.optString("infoHash"),
            publishedAt = json.optString("publishedAt"),
            year = json.optInt("year"),
            season = json.optInt("season"),
            episode = json.optInt("episode"),
            quality = json.optString("quality"),
            format = json.optString("format"),
            imdbId = json.optString("imdbId"),
            tmdbId = json.optString("tmdbId"),
        )
    }

    private fun parseSourceStatus(json: JSONObject): SourceStatus {
        return SourceStatus(
            name = json.optString("name"),
            configured = json.optBoolean("configured"),
            ok = json.optBoolean("ok"),
            error = json.optString("error"),
            elapsedMs = json.optLong("elapsedMs"),
            count = json.optInt("count"),
            pending = json.optBoolean("pending"),
            circuitOpen = json.optBoolean("circuitOpen"),
        )
    }

    private fun parseTransferSnapshot(json: JSONObject): TransferSnapshot {
        val links = mutableListOf<TransferLink>()
        json.optJSONArray("links")?.objects()?.forEach { link ->
            val url = link.optString("url")
            if (url.isNotBlank()) {
                links += TransferLink(
                    url = url,
                    name = link.optString("name"),
                    sizeBytes = link.optLong("sizeBytes"),
                )
            }
        }
        return TransferSnapshot(
            status = json.optString("status", "unknown"),
            name = json.optString("name"),
            message = json.optString("message"),
            progress = json.optDouble("progress", 0.0).takeUnless { it.isNaN() } ?: 0.0,
            sizeBytes = json.optLong("sizeBytes"),
            infoHash = json.optString("infoHash"),
            rawStatus = json.optString("rawStatus"),
            links = links,
        )
    }

    private fun JSONObject.optionalLong(key: String): Long? {
        if (!has(key) || isNull(key)) return null
        return optLong(key)
    }
}

data class TransferSnapshot(
    val status: String,
    val name: String,
    val message: String,
    val progress: Double,
    val sizeBytes: Long,
    val infoHash: String,
    val rawStatus: String,
    val links: List<TransferLink>,
)
