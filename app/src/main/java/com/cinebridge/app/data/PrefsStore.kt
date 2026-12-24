package com.cinebridge.app.data

import android.content.Context
import org.json.JSONArray
import org.json.JSONObject

class PrefsStore(context: Context) {
    private val prefs = context.applicationContext.getSharedPreferences("cinebridge.prefs.v2", Context.MODE_PRIVATE)
    private val vault = SecretVault(context)

    @Synchronized
    fun providerKey(providerId: String): String {
        return vault.decrypt(prefs.getString("key.$providerId", "").orEmpty())
    }

    @Synchronized
    fun providerKeys(): Map<String, String> {
        val result = mutableMapOf<String, String>()
        for (provider in DebridProviders) {
            val key = providerKey(provider.id)
            if (key.isNotBlank()) result[provider.id] = key
        }
        return result
    }

    @Synchronized
    fun saveProviderKey(providerId: String, key: String): Boolean {
        if (key.isBlank()) {
            prefs.edit().remove("key.$providerId").apply()
            return true
        }
        val sealed = vault.encrypt(key.trim())
        if (sealed.isBlank()) return false
        prefs.edit().putString("key.$providerId", sealed).apply()
        return true
    }

    @Synchronized
    fun loadSources(): SearchSources {
        return SearchSources(
            torrentioUrl = prefs.getString("source.torrentio", DefaultSourceUrls.TORRENTIO).orEmpty(),
            eztvUrl = prefs.getString("source.eztv", DefaultSourceUrls.EZTV).orEmpty(),
            internetArchiveUrl = prefs.getString("source.internetarchive", DefaultSourceUrls.INTERNET_ARCHIVE).orEmpty(),
            torrentsCsvUrl = prefs.getString("source.torrentscsv", DefaultSourceUrls.TORRENTS_CSV).orEmpty(),
            knabenUrl = prefs.getString("source.knaben", DefaultSourceUrls.KNABEN).orEmpty(),
            apibayUrl = prefs.getString("source.apibay", DefaultSourceUrls.APIBAY).orEmpty(),
            prowlarrUrl = prefs.getString("source.prowlarr.url", "").orEmpty(),
            prowlarrKey = vault.decrypt(prefs.getString("source.prowlarr.key", "").orEmpty()),
            jackettUrl = prefs.getString("source.jackett.url", "").orEmpty(),
            jackettKey = vault.decrypt(prefs.getString("source.jackett.key", "").orEmpty()),
            torznab = vault.decrypt(prefs.getString("source.torznab", "").orEmpty()),
        )
    }

    @Synchronized
    fun saveSources(sources: SearchSources): Boolean {
        val prowlarr = vault.encrypt(sources.prowlarrKey.trim())
        val jackett = vault.encrypt(sources.jackettKey.trim())
        val torznab = vault.encrypt(sources.torznab.trim())
        if (
            (sources.prowlarrKey.isNotBlank() && prowlarr.isBlank()) ||
            (sources.jackettKey.isNotBlank() && jackett.isBlank()) ||
            (sources.torznab.isNotBlank() && torznab.isBlank())
        ) {
            return false
        }
        prefs.edit()
            .putString("source.torrentio", sources.torrentioUrl.trim())
            .putString("source.eztv", sources.eztvUrl.trim())
            .putString("source.internetarchive", sources.internetArchiveUrl.trim())
            .putString("source.torrentscsv", sources.torrentsCsvUrl.trim())
            .putString("source.knaben", sources.knabenUrl.trim())
            .putString("source.apibay", sources.apibayUrl.trim())
            .putString("source.prowlarr.url", sources.prowlarrUrl.trim())
            .putString("source.prowlarr.key", prowlarr)
            .putString("source.jackett.url", sources.jackettUrl.trim())
            .putString("source.jackett.key", jackett)
            .putString("source.torznab", torznab)
            .apply()
        return true
    }

    @Synchronized
    fun lastCategory(): String = prefs.getString("pref.lastCategory", "all").orEmpty()

    @Synchronized
    fun saveLastCategory(category: String) {
        prefs.edit().putString("pref.lastCategory", category).apply()
    }

    @Synchronized
    fun loadTransfers(): List<Transfer> {
        val raw = prefs.getString("transfers.v1", "[]").orEmpty()
        return runCatching {
            val array = JSONArray(raw)
            buildList {
                for (index in 0 until array.length()) {
                    val item = array.optJSONObject(index) ?: continue
                    add(transferFromJson(item))
                }
            }
        }.getOrDefault(emptyList())
    }

    @Synchronized
    fun saveTransfers(transfers: List<Transfer>) {
        val array = JSONArray()
        for (transfer in transfers) {
            array.put(transferToJson(transfer))
        }
        prefs.edit().putString("transfers.v1", array.toString()).apply()
    }

    @Synchronized
    fun storageHealthy(): Boolean {
        val probe = vault.encrypt("ok")
        return probe.isNotBlank() && vault.decrypt(probe) == "ok"
    }

    private fun transferToJson(transfer: Transfer): JSONObject {
        val links = JSONArray()
        transfer.links.forEach { link ->
            links.put(
                JSONObject()
                    .put("url", link.url)
                    .put("name", link.name)
                    .put("sizeBytes", link.sizeBytes),
            )
        }
        return JSONObject()
            .put("localId", transfer.localId)
            .put("provider", transfer.provider)
            .put("transferId", transfer.transferId)
            .put("name", transfer.name)
            .put("status", transfer.status)
            .put("message", transfer.message)
            .put("magnet", transfer.magnet)
            .put("torrentUrl", transfer.torrentUrl)
            .put("infoHash", transfer.infoHash)
            .put("sizeBytes", transfer.sizeBytes)
            .put("source", transfer.source)
            .put("createdAt", transfer.createdAt)
            .put("updatedAt", transfer.updatedAt)
            .put("links", links)
            .put("progress", transfer.progress)
    }

    private fun transferFromJson(json: JSONObject): Transfer {
        val links = mutableListOf<TransferLink>()
        val array = json.optJSONArray("links") ?: JSONArray()
        for (index in 0 until array.length()) {
            val item = array.optJSONObject(index) ?: continue
            links += TransferLink(
                url = item.optString("url"),
                name = item.optString("name"),
                sizeBytes = item.optLong("sizeBytes"),
            )
        }
        return Transfer(
            localId = json.optString("localId"),
            provider = json.optString("provider"),
            transferId = json.optString("transferId"),
            name = json.optString("name", "Untitled transfer"),
            status = json.optString("status", "unknown"),
            message = json.optString("message"),
            magnet = json.optString("magnet"),
            torrentUrl = json.optString("torrentUrl"),
            infoHash = json.optString("infoHash"),
            sizeBytes = json.optLong("sizeBytes"),
            source = json.optString("source"),
            createdAt = json.optLong("createdAt"),
            updatedAt = json.optLong("updatedAt"),
            links = links,
            progress = json.optDouble("progress", 0.0).takeUnless { it.isNaN() } ?: 0.0,
        )
    }
}
