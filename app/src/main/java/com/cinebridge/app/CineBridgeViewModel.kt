package com.cinebridge.app

import android.app.Application
import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.cinebridge.app.data.Account
import com.cinebridge.app.data.ApiException
import com.cinebridge.app.data.BatchZip
import com.cinebridge.app.data.BatchZipItem
import com.cinebridge.app.data.Category
import com.cinebridge.app.data.CineBridgeRepository
import com.cinebridge.app.data.DebridProviders
import com.cinebridge.app.data.DefaultSourceUrls
import com.cinebridge.app.data.Format
import com.cinebridge.app.data.Notifications
import com.cinebridge.app.data.PendingZipSave
import com.cinebridge.app.data.PrefsStore
import com.cinebridge.app.data.Screen
import com.cinebridge.app.data.SearchData
import com.cinebridge.app.data.SearchPhase
import com.cinebridge.app.data.SearchResult
import com.cinebridge.app.data.SearchSort
import com.cinebridge.app.data.SearchSources
import com.cinebridge.app.data.SearchTarget
import com.cinebridge.app.data.SearchUiState
import com.cinebridge.app.data.SendDialogState
import com.cinebridge.app.data.SourceStatus
import com.cinebridge.app.data.Transfer
import com.cinebridge.app.data.TransferLink
import com.cinebridge.app.data.TransferSnapshot
import com.cinebridge.app.data.TransferZipState
import com.cinebridge.app.data.providerName
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.util.UUID

data class ProviderValidationState(
    val busy: Boolean = false,
    val message: String = "",
    val ok: Boolean = false,
)

data class SourceDraft(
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
    fun toSources(): SearchSources = SearchSources(
        torrentioUrl = torrentioUrl.trim(),
        eztvUrl = eztvUrl.trim(),
        internetArchiveUrl = internetArchiveUrl.trim(),
        torrentsCsvUrl = torrentsCsvUrl.trim(),
        knabenUrl = knabenUrl.trim(),
        apibayUrl = apibayUrl.trim(),
        prowlarrUrl = prowlarrUrl.trim(),
        prowlarrKey = prowlarrKey.trim(),
        jackettUrl = jackettUrl.trim(),
        jackettKey = jackettKey.trim(),
        torznab = torznab.trim(),
    )

    companion object {
        fun from(sources: SearchSources): SourceDraft = SourceDraft(
            torrentioUrl = sources.torrentioUrl,
            eztvUrl = sources.eztvUrl,
            internetArchiveUrl = sources.internetArchiveUrl,
            torrentsCsvUrl = sources.torrentsCsvUrl,
            knabenUrl = sources.knabenUrl,
            apibayUrl = sources.apibayUrl,
            prowlarrUrl = sources.prowlarrUrl,
            prowlarrKey = sources.prowlarrKey,
            jackettUrl = sources.jackettUrl,
            jackettKey = sources.jackettKey,
            torznab = sources.torznab,
        )
    }
}

object SearchResultUtils {
    fun filterAndSort(
        results: List<SearchResult>,
        filterSource: String,
        filterQuality: String,
        sortBy: SearchSort,
    ): List<SearchResult> {
        val filtered = results.filter { item ->
            val sourceOk = filterSource.isBlank() || item.source.equals(filterSource, ignoreCase = true)
            val qualityOk = filterQuality.isBlank() || item.quality.equals(filterQuality, ignoreCase = true)
            sourceOk && qualityOk
        }
        return when (sortBy) {
            SearchSort.Relevance -> filtered
            SearchSort.Seeders -> filtered.sortedWith(
                compareByDescending<SearchResult> { it.seeders ?: -1L }
                    .thenByDescending { it.sizeBytes }
                    .thenBy { it.title },
            )
            SearchSort.Size -> filtered.sortedWith(
                compareByDescending<SearchResult> { it.sizeBytes }
                    .thenByDescending { it.seeders ?: -1L }
                    .thenBy { it.title },
            )
            SearchSort.Newest -> filtered.sortedWith(
                compareByDescending<SearchResult> { it.publishedAt }
                    .thenByDescending { it.year }
                    .thenByDescending { it.seeders ?: -1L },
            )
        }
    }
}

class CineBridgeViewModel(application: Application) : AndroidViewModel(application) {
    private val prefs = PrefsStore(application)
    private val repository = CineBridgeRepository(prefs)
    private val appContext = application.applicationContext

    var screen by mutableStateOf(Screen.Search)
        private set

    var isOnline by mutableStateOf(checkOnline())
        private set
    var engineHealthy by mutableStateOf(true)
        private set
    var healthChecked by mutableStateOf(false)
        private set
    var storageHealthy by mutableStateOf(true)
        private set

    var searchQuery by mutableStateOf("")
    var category by mutableStateOf(Category.fromId(prefs.lastCategory()))
    var searchState by mutableStateOf(SearchUiState())
        private set
    var lastSources by mutableStateOf<List<SourceStatus>>(emptyList())
        private set

    var transfers by mutableStateOf(repository.loadTransfers())
        private set
    var downloadsFilter by mutableStateOf("")
    var refreshAllBusy by mutableStateOf(false)
        private set
    val transferBusy = mutableStateMapOf<String, Boolean>()

    var batchSelected by mutableStateOf<Set<String>>(emptySet())
        private set
    var batchZipBusy by mutableStateOf(false)
        private set
    val transferZipState = mutableStateMapOf<String, TransferZipState>()
    val transferZipSelection = mutableStateMapOf<String, Set<Int>>()
    var pendingZipSave by mutableStateOf<PendingZipSave?>(null)
        private set

    var detailsResult by mutableStateOf<SearchResult?>(null)
        private set
    var sendDialog by mutableStateOf<SendDialogState?>(null)
        private set

    var sources by mutableStateOf(repository.loadSources())
        private set
    var sourceDraft by mutableStateOf(SourceDraft.from(sources))
        private set

    var providerKeys by mutableStateOf(repository.providerKeys())
        private set
    val providerDrafts = mutableStateMapOf<String, String>().apply {
        DebridProviders.forEach { put(it.id, "") }
        providerKeys.forEach { (id, key) -> put(id, key) }
    }
    val validationStates = mutableStateMapOf<String, ProviderValidationState>()

    val events = MutableSharedFlow<String>(
        extraBufferCapacity = 16,
        onBufferOverflow = BufferOverflow.DROP_OLDEST,
    )

    private val searchCache = mutableMapOf<String, Pair<Long, SearchData>>()
    private var searchJob: Job? = null
    private var activeSearchId: String = ""
    private val pollJobs = mutableMapOf<String, Job>()
    private val refreshingIds = mutableSetOf<String>()
    private var backgroundWorkScheduled = false
    private val mainHandler = Handler(Looper.getMainLooper())
    private var lastResumeRefresh = 0L

    private val connectivity = application.getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
    private val networkCallback = object : ConnectivityManager.NetworkCallback() {
        override fun onAvailable(network: Network) {
            mainHandler.post { isOnline = true }
        }

        override fun onLost(network: Network) {
            mainHandler.post { isOnline = checkOnline() }
        }

        override fun onCapabilitiesChanged(network: Network, capabilities: NetworkCapabilities) {
            val online = capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
            mainHandler.post { isOnline = online }
        }
    }

    init {
        runCatching {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
                connectivity.registerDefaultNetworkCallback(networkCallback)
            } else {
                connectivity.registerNetworkCallback(
                    NetworkRequest.Builder()
                        .addCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
                        .build(),
                    networkCallback,
                )
            }
        }
        Notifications.createChannel(appContext)
        viewModelScope.launch {
            storageHealthy = withContext(Dispatchers.IO) { repository.storageHealthy() }
            engineHealthy = repository.health()
            healthChecked = true
            syncBackgroundWork(forceCancel = true)
            refreshActiveTransfers()
        }
    }

    private fun checkOnline(): Boolean {
        return runCatching {
            val network = connectivity.activeNetwork ?: return false
            val capabilities = connectivity.getNetworkCapabilities(network) ?: return false
            capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
        }.getOrDefault(false)
    }

    fun navigate(destination: Screen) {
        if (sendDialog?.submitting == true) return
        detailsResult = null
        if (sendDialog != null) sendDialog = null
        screen = destination
        if (destination == Screen.Status) refreshStatus()
    }

    fun goToSearch() {
        screen = Screen.Search
    }

    fun onAppResumed() {
        isOnline = checkOnline()
        val fromDisk = repository.loadTransfers()
        if (fromDisk != transfers) {
            transfers = fromDisk
        }
        syncBackgroundWork(forceCancel = true)
        val now = System.currentTimeMillis()
        if (now - lastResumeRefresh > 20_000) {
            lastResumeRefresh = now
            viewModelScope.launch {
                engineHealthy = repository.health()
                healthChecked = true
                refreshActiveTransfers()
            }
        } else {
            viewModelScope.launch { refreshActiveTransfers() }
        }
    }

    fun onAppPaused() {
        pollJobs.values.forEach { it.cancel() }
        pollJobs.clear()
    }

    // -------------------- Search --------------------

    fun updateSearchQuery(value: String) {
        searchQuery = value.take(200)
    }

    fun updateCategory(value: Category) {
        category = value
    }

    fun clearSearchInput() {
        searchQuery = ""
    }

    fun setResultSourceFilter(source: String) {
        val next = if (searchState.filterSource.equals(source, ignoreCase = true)) "" else source
        searchState = searchState.copy(filterSource = next)
    }

    fun setResultQualityFilter(quality: String) {
        val next = if (searchState.filterQuality.equals(quality, ignoreCase = true)) "" else quality
        searchState = searchState.copy(filterQuality = next)
    }

    fun setResultSort(sort: SearchSort) {
        searchState = searchState.copy(sortBy = sort)
    }

    fun resetResultFilters() {
        searchState = searchState.copy(
            filterSource = "",
            filterQuality = "",
            sortBy = SearchSort.Relevance,
        )
    }

    fun visibleResults(data: SearchData): List<SearchResult> {
        return SearchResultUtils.filterAndSort(
            results = data.results,
            filterSource = searchState.filterSource,
            filterQuality = searchState.filterQuality,
            sortBy = searchState.sortBy,
        )
    }

    fun runSearch(forceRefresh: Boolean = false) {
        val query = searchQuery.trim()
        if (query.isEmpty()) {
            searchState = SearchUiState(phase = SearchPhase.Error, error = "Enter a title, IMDb ID, or release name to search.")
            return
        }
        if (!isOnline) {
            searchState = SearchUiState(phase = SearchPhase.Error, error = "You're offline. Reconnect to search your sources.")
            return
        }
        val selectedCategory = category
        batchSelected = emptySet()
        val cacheKey = "${query.lowercase()}|${selectedCategory.id}"
        if (!forceRefresh) {
            val cached = searchCache[cacheKey]
            if (cached != null && System.currentTimeMillis() - cached.first < 90_000) {
                val data = cached.second.copy(cached = true)
                searchState = SearchUiState(phase = SearchPhase.Success, data = data)
                lastSources = data.sources
                return
            }
        }

        val previousId = activeSearchId
        activeSearchId = ""
        searchJob?.cancel()
        if (previousId.isNotBlank()) {
            viewModelScope.launch { repository.cancelSearch(previousId) }
        }

        searchState = SearchUiState(phase = SearchPhase.Loading)
        prefs.saveLastCategory(selectedCategory.id)

        searchJob = viewModelScope.launch {
            try {
                var snapshot = repository.startSearch(query, selectedCategory, sources, bypassCache = forceRefresh)
                if (searchQuery.trim() != query) {
                    repository.cancelSearch(snapshot.searchId)
                    return@launch
                }
                activeSearchId = snapshot.searchId
                lastSources = snapshot.sources

                if (!snapshot.inProgress) {
                    activeSearchId = ""
                    val anyOk = snapshot.sources.any { it.configured && it.ok }
                    if (anyOk && !snapshot.partial && !snapshot.cancelled) {
                        searchCache[cacheKey] = System.currentTimeMillis() to snapshot
                    }
                    searchState = SearchUiState(phase = SearchPhase.Success, data = snapshot)
                    return@launch
                }

                searchState = SearchUiState(phase = SearchPhase.Loading, data = snapshot)
                while (snapshot.inProgress) {
                    delay(120)
                    if (searchQuery.trim() != query) {
                        repository.cancelSearch(snapshot.searchId)
                        return@launch
                    }
                    snapshot = repository.pollSearch(snapshot.searchId)
                    lastSources = snapshot.sources
                    if (snapshot.inProgress) {
                        searchState = searchState.copy(phase = SearchPhase.Loading, data = snapshot)
                    }
                }

                activeSearchId = ""
                if (searchQuery.trim() != query) return@launch
                val anyOk = snapshot.sources.any { it.configured && it.ok }
                if (anyOk && !snapshot.partial && !snapshot.cancelled) {
                    searchCache[cacheKey] = System.currentTimeMillis() to snapshot
                }
                searchState = searchState.copy(phase = SearchPhase.Success, data = snapshot)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                activeSearchId = ""
                if (searchQuery.trim() != query) return@launch
                searchState = searchState.copy(
                    phase = SearchPhase.Error,
                    error = error.message ?: "Search failed. Check your sources and connection.",
                )
            }
        }
    }

    fun cancelSearch() {
        val id = activeSearchId
        activeSearchId = ""
        searchJob?.cancel()
        searchJob = null
        if (id.isNotBlank()) {
            viewModelScope.launch { repository.cancelSearch(id) }
        }
        val currentData = searchState.data
        if (currentData != null && currentData.results.isNotEmpty()) {
            searchState = searchState.copy(
                phase = SearchPhase.Success,
                data = currentData.copy(inProgress = false, cancelled = true),
            )
            toast("Search cancelled. Showing ${Format.plural(currentData.results.size, "partial result")}.")
        } else {
            searchState = SearchUiState(phase = SearchPhase.Idle)
            toast("Search cancelled.")
        }
    }

    fun retrySearch() = runSearch(forceRefresh = true)

    // -------------------- Details / Send --------------------

    fun openDetails(result: SearchResult) {
        detailsResult = result
    }

    fun closeDetails() {
        detailsResult = null
    }

    private fun defaultProviderId(): String =
        providerKeys.keys.firstOrNull() ?: DebridProviders.first().id

    fun openSendForResult(result: SearchResult) {
        if (result.magnet.isBlank() && result.torrentUrl.isBlank()) {
            toast("This result has no magnet or torrent URL to send.")
            return
        }
        detailsResult = null
        sendDialog = SendDialogState(
            target = SearchTarget(
                title = result.title,
                magnet = result.magnet,
                torrentUrl = result.torrentUrl,
                infoHash = result.infoHash,
                sizeBytes = result.sizeBytes,
                source = result.source,
                manual = false,
            ),
            providerId = defaultProviderId(),
        )
    }

    fun openSendManual(title: String, value: String) {
        if (sendDialog?.submitting == true) {
            toast("Finish the current submission before starting another.")
            return
        }
        detailsResult = null
        val raw = value.trim()
        if (raw.isEmpty()) {
            toast("Paste a magnet link or an http(s) .torrent URL first.")
            return
        }
        val isMagnet = raw.startsWith("magnet:?", ignoreCase = true)
        val isUrl = raw.startsWith("http://", ignoreCase = true) || raw.startsWith("https://", ignoreCase = true)
        if (!isMagnet && !isUrl) {
            toast("Enter a valid magnet link or http(s) .torrent URL.")
            return
        }
        sendDialog = SendDialogState(
            target = SearchTarget(
                title = title.ifBlank { "Manual transfer" },
                magnet = if (isMagnet) raw else "",
                torrentUrl = if (isUrl) raw else "",
                infoHash = "",
                sizeBytes = 0,
                source = "manual",
                manual = true,
            ),
            providerId = defaultProviderId(),
        )
    }

    fun handleIncomingMagnet(magnet: String) {
        if (!magnet.startsWith("magnet:?", ignoreCase = true)) return
        openSendManual("Shared magnet", magnet)
        toast("Magnet received. Choose a debrid provider.")
    }

    fun dismissSend() {
        if (sendDialog?.submitting == true) return
        sendDialog = null
    }

    fun selectSendProvider(providerId: String) {
        val state = sendDialog ?: return
        if (state.submitting) return
        sendDialog = state.copy(providerId = providerId, error = "")
    }

    fun setSendConfirmed(confirmed: Boolean) {
        val state = sendDialog ?: return
        if (state.submitting) return
        sendDialog = state.copy(confirmed = confirmed, error = "")
    }

    fun submitSend() {
        val state = sendDialog ?: return
        if (state.submitting) return
        if (state.providerId.isBlank()) {
            sendDialog = state.copy(error = "Select a provider.")
            return
        }
        if (!state.confirmed) {
            sendDialog = state.copy(error = "Please confirm you have the right to access this content.")
            return
        }
        val apiKey = providerKeys[state.providerId].orEmpty().ifBlank {
            runCatching { repository.providerKey(state.providerId) }.getOrDefault("")
        }
        if (apiKey.isBlank()) {
            sendDialog = state.copy(error = "No API key saved for this provider. Open Providers to add one.")
            return
        }

        sendDialog = state.copy(
            submitting = true,
            phase = if (state.target.magnet.isBlank() && state.target.torrentUrl.isNotBlank()) {
                "Fetching torrent metadata…"
            } else {
                "Submitting to provider…"
            },
            error = "",
        )
        val target = state.target
        val provider = state.providerId
        viewModelScope.launch {
            try {
                var magnet = target.magnet
                var torrentUrl = target.torrentUrl
                if (magnet.isBlank() && torrentUrl.isNotBlank()) {
                    runCatching { repository.resolveTorrent(torrentUrl) }
                        .onSuccess { (resolved, _) ->
                            magnet = resolved
                            torrentUrl = ""
                        }
                }
                if (magnet.isBlank() && torrentUrl.isBlank()) {
                    throw ApiException("This result has no magnet or torrent URL to send.")
                }
                sendDialog = sendDialog?.copy(phase = "Submitting to provider…")
                val result = repository.submit(provider, apiKey, magnet, torrentUrl, target.title)
                val now = System.currentTimeMillis()
                val transfer = Transfer(
                    localId = UUID.randomUUID().toString(),
                    provider = provider,
                    transferId = result.transferId,
                    name = result.name.ifBlank { target.title.ifBlank { "Untitled transfer" } },
                    status = result.status.ifBlank { "queued" },
                    message = result.message,
                    magnet = magnet,
                    torrentUrl = torrentUrl,
                    infoHash = target.infoHash,
                    sizeBytes = target.sizeBytes,
                    source = target.source,
                    createdAt = now,
                    updatedAt = now,
                    links = emptyList(),
                    progress = 0.0,
                )
                transfers = listOf(transfer) + transfers
                repository.saveTransfers(transfers)
                syncBackgroundWork()
                sendDialog = null
                screen = Screen.Downloads
                toast("Transfer submitted. Tracking status in Downloads.")
                schedulePolling(transfer.localId)
                TransferRefreshWorker.refreshSoon(appContext)
                transferBusy.remove(transfer.localId)
            } catch (error: Exception) {
                sendDialog = sendDialog?.copy(
                    submitting = false,
                    phase = "",
                    error = error.message ?: "Failed to submit the transfer.",
                )
            }
        }
    }

    fun missingKeyProvider(): String? {
        val state = sendDialog ?: return null
        return state.providerId.takeIf { providerKeys[it].isNullOrBlank() }
    }

    // -------------------- Transfers --------------------

    val activeTransferCount: Int
        get() = transfers.count { it.isActive }

    fun filteredTransfers(): List<Transfer> {
        val filter = downloadsFilter.trim().lowercase()
        if (filter.isEmpty()) return transfers
        return transfers.filter { transfer ->
            transfer.name.lowercase().contains(filter) ||
                transfer.provider.lowercase().contains(filter) ||
                transfer.status.lowercase().contains(filter) ||
                transfer.transferId.lowercase().contains(filter)
        }
    }

    private fun updateTransfer(localId: String, transform: (Transfer) -> Transfer) {
        val index = transfers.indexOfFirst { it.localId == localId }
        if (index < 0) return
        val next = transfers.toMutableList()
        next[index] = transform(next[index])
        transfers = next
        repository.saveTransfers(transfers)
        syncBackgroundWork()
    }

    private suspend fun refreshTransferNow(
        localId: String,
        silent: Boolean,
        notify: Boolean = true,
    ): Boolean {
        if (!refreshingIds.add(localId)) return false
        try {
            val transfer = transfers.firstOrNull { it.localId == localId } ?: return false
            val apiKey = providerKeys[transfer.provider].orEmpty().ifBlank {
                runCatching { repository.providerKey(transfer.provider) }.getOrDefault("")
            }
            if (apiKey.isBlank()) {
                if (!silent) toast("No API key saved for ${providerName(transfer.provider)}. Add it in Providers.")
                return false
            }
            val snapshot: TransferSnapshot = try {
                repository.status(transfer.provider, apiKey, transfer.transferId)
            } catch (error: Exception) {
                updateTransfer(localId) {
                    it.copy(
                        message = error.message ?: it.message,
                        updatedAt = System.currentTimeMillis(),
                    )
                }
                if (!silent) toast(error.message ?: "Failed to refresh the transfer.")
                return false
            }
            val wasReady = transfer.status == "ready"
            updateTransfer(localId) { current ->
                current.copy(
                    status = snapshot.status.ifBlank { current.status },
                    name = snapshot.name.ifBlank { current.name },
                    message = snapshot.message.ifBlank { snapshot.rawStatus }.ifBlank { current.message },
                    progress = snapshot.progress.coerceIn(0.0, 100.0),
                    sizeBytes = if (snapshot.sizeBytes > 0) snapshot.sizeBytes else current.sizeBytes,
                    infoHash = snapshot.infoHash.ifBlank { current.infoHash },
                    links = if (snapshot.links.isNotEmpty()) snapshot.links else current.links,
                    updatedAt = System.currentTimeMillis(),
                )
            }
            val updated = transfers.firstOrNull { it.localId == localId }
            if (notify && updated != null && !wasReady && updated.status == "ready") {
                Notifications.notifyReady(appContext, updated)
            }
            return true
        } finally {
            refreshingIds.remove(localId)
        }
    }

    fun refreshTransfer(localId: String) {
        if (transferBusy[localId] == true) return
        transferBusy[localId] = true
        viewModelScope.launch {
            try {
                if (refreshTransferNow(localId, silent = false)) {
                    toast("Transfer status refreshed.")
                }
            } finally {
                transferBusy.remove(localId)
            }
        }
    }

    fun refreshAllTransfers() {
        if (refreshAllBusy) return
        val active = transfers.filter { it.isActive }
        if (active.isEmpty()) {
            toast("No active transfers to refresh.")
            return
        }
        refreshAllBusy = true
        viewModelScope.launch {
            try {
                for (transfer in active) {
                    refreshTransferNow(transfer.localId, silent = true)
                }
                toast("Active transfers refreshed.")
            } finally {
                refreshAllBusy = false
            }
        }
    }

    fun fetchLinks(localId: String) {
        if (transferBusy[localId] == true) return
        transferBusy[localId] = true
        viewModelScope.launch {
            try {
                refreshTransferNow(localId, silent = true)
                val transfer = transfers.firstOrNull { it.localId == localId } ?: return@launch
                if (!transfer.isReady) {
                    toast("Transfer is not ready yet (${Format.statusLabel(transfer.status)}).")
                    return@launch
                }
                val apiKey = providerKeys[transfer.provider].orEmpty().ifBlank {
                    runCatching { repository.providerKey(transfer.provider) }.getOrDefault("")
                }
                if (apiKey.isBlank()) {
                    toast("No API key saved for ${providerName(transfer.provider)}.")
                    navigate(Screen.Providers)
                    return@launch
                }
                val links = repository.links(transfer.provider, apiKey, transfer.transferId)
                if (links.isEmpty()) {
                    toast("No download links were returned by the provider.")
                    return@launch
                }
                updateTransfer(localId) { it.copy(links = links, status = "ready", updatedAt = System.currentTimeMillis()) }
                toast("Got ${Format.plural(links.size, "download link")}.")
            } catch (error: Exception) {
                toast(error.message ?: "Failed to get download links.")
            } finally {
                transferBusy.remove(localId)
            }
        }
    }

    fun removeTransfer(localId: String) {
        pollJobs.remove(localId)?.cancel()
        transfers = transfers.filterNot { it.localId == localId }
        repository.saveTransfers(transfers)
        syncBackgroundWork()
        transferBusy.remove(localId)
        transferZipState.remove(localId)
        transferZipSelection.remove(localId)
        toast("Transfer removed from local history.")
    }

    fun clearHistory() {
        val before = transfers.size
        transfers = transfers.filter { it.isActive }
        pollJobs.keys.retainAll(transfers.map { it.localId }.toSet())
        val remainingIds = transfers.map { it.localId }.toSet()
        transferZipState.keys.retainAll(remainingIds)
        transferZipSelection.keys.retainAll(remainingIds)
        repository.saveTransfers(transfers)
        syncBackgroundWork()
        val removed = before - transfers.size
        toast(if (removed > 0) "Cleared $removed finished or failed item(s)." else "No finished items to clear.")
    }

    private fun schedulePolling(localId: String) {
        pollJobs[localId]?.cancel()
        pollJobs[localId] = viewModelScope.launch {
            var delayMs = 3_000L
            var attempts = 0
            while (attempts < 120) {
                val transfer = transfers.firstOrNull { it.localId == localId } ?: return@launch
                if (!transfer.isActive) return@launch
                delay(delayMs)
                if (!isOnline) {
                    delay(2_000)
                    continue
                }
                refreshTransferNow(localId, silent = true)
                attempts++
                delayMs = (delayMs * 1.35).toLong().coerceAtMost(15_000)
            }
        }
    }

    private suspend fun refreshActiveTransfers() {
        val active = transfers.filter { it.isActive }
        for (transfer in active) {
            refreshTransferNow(transfer.localId, silent = true)
            schedulePolling(transfer.localId)
        }
    }

    // -------------------- Batch ZIP --------------------

    fun batchMax(): Int = BatchZip.maxItems()

    private fun currentResults(): List<SearchResult> = searchState.data?.results.orEmpty()

    fun activeBatchSelection(): Set<String> {
        val selected = batchSelected
        if (selected.isEmpty()) return emptySet()
        val ids = currentResults().mapTo(HashSet()) { it.id }
        return selected.filterTo(LinkedHashSet()) { it in ids }
    }

    fun selectableBatchResults(): List<SearchResult> =
        currentResults().filter { it.id.isNotBlank() && (it.torrentUrl.isNotBlank() || it.magnet.isNotBlank()) }

    fun toggleBatchSelection(result: SearchResult) {
        if (batchZipBusy) return
        if (result.id.isBlank() || (result.torrentUrl.isBlank() && result.magnet.isBlank())) return
        val selected = activeBatchSelection().toMutableSet()
        if (result.id in selected) {
            selected.remove(result.id)
        } else {
            if (selected.size >= batchMax()) {
                toast("You can select up to ${batchMax()} items in one ZIP.")
                return
            }
            selected.add(result.id)
        }
        batchSelected = selected
    }

    fun selectAllBatch() {
        if (batchZipBusy) return
        val selectable = selectableBatchResults()
        if (selectable.isEmpty()) {
            toast("No results can be downloaded (no torrent URL or magnet).")
            return
        }
        val max = batchMax()
        batchSelected = selectable.take(max).map { it.id }.toSet()
        if (selectable.size > max) {
            toast("Selected the first $max of ${selectable.size} results (batch limit $max).")
        }
    }

    fun clearBatchSelection() {
        if (batchZipBusy) return
        batchSelected = emptySet()
    }

    fun downloadBatchZip() {
        if (batchZipBusy) return
        if (pendingZipSave != null) {
            toast("Save or cancel the current ZIP first.")
            return
        }
        val selected = activeBatchSelection()
        val items = currentResults()
            .filter { it.id in selected }
            .map { BatchZipItem(id = it.id, title = it.title, torrentUrl = it.torrentUrl, magnet = it.magnet) }
        if (items.isEmpty()) {
            toast("Select at least one result first.")
            return
        }
        if (items.size > batchMax()) {
            toast("You can select up to ${batchMax()} items in one ZIP.")
            return
        }
        batchZipBusy = true
        viewModelScope.launch {
            try {
                val outPath = newZipCachePath()
                val outcome = repository.batchZip(outPath, filename = "", items = items)
                pendingZipSave = PendingZipSave(
                    id = UUID.randomUUID().toString(),
                    cachePath = outcome.path.ifBlank { outPath },
                    filename = outcome.filename.ifBlank { "cinebridge-batch.zip" },
                    successMessage = "ZIP downloaded (${items.size} ${if (items.size == 1) "item" else "items"}).",
                )
            } catch (error: Exception) {
                toast(error.message ?: "Could not create ZIP.")
            } finally {
                batchZipBusy = false
            }
        }
    }

    private fun transferById(localId: String): Transfer? =
        transfers.firstOrNull { it.localId == localId }

    private fun transferZipLinks(transfer: Transfer): List<TransferLink> =
        transfer.links.filter { BatchZip.isHttpUrl(it.url) }

    fun selectedTransferZipIndices(localId: String, zipCount: Int): Set<Int> =
        (transferZipSelection[localId] ?: emptySet()).filter { it in 0 until zipCount }.toSet()

    fun toggleTransferZipIndex(localId: String, index: Int, zipCount: Int) {
        if (transferZipState[localId]?.busy == true) return
        if (index < 0 || index >= zipCount) return
        val selected = selectedTransferZipIndices(localId, zipCount).toMutableSet()
        if (index in selected) {
            selected.remove(index)
        } else {
            if (selected.size >= batchMax()) {
                toast("You can select up to ${batchMax()} episodes in one ZIP.")
                return
            }
            selected.add(index)
        }
        transferZipSelection[localId] = selected
    }

    fun selectAllTransferZip(localId: String) {
        val transfer = transferById(localId) ?: return
        if (transferZipState[localId]?.busy == true) return
        val count = transferZipLinks(transfer).size
        if (count < 2) return
        val max = batchMax()
        transferZipSelection[localId] = (0 until minOf(count, max)).toSet()
        if (count > max) {
            toast("Selected the first $max of $count episodes (batch limit $max).")
        }
    }

    fun clearTransferZipSelection(localId: String) {
        if (transferZipState[localId]?.busy == true) return
        transferZipSelection[localId] = emptySet()
    }

    fun downloadTransferZip(localId: String, indices: List<Int>? = null, requestedMode: String = "all") {
        val transfer = transferById(localId) ?: return
        if (transferZipState[localId]?.busy == true) return
        if (pendingZipSave != null) {
            toast("Save or cancel the current ZIP first.")
            return
        }
        val links = transferZipLinks(transfer)
        val mode = if (requestedMode == "selected") "selected" else "all"
        val chosen = (indices ?: links.indices.toList())
            .filter { it in links.indices }
            .distinct()
            .sorted()
        if (chosen.isEmpty()) {
            val message = "Select at least one episode first."
            transferZipState[localId] = TransferZipState(error = message)
            toast(message)
            return
        }
        if (links.size < 2) {
            val message = "This transfer does not have multiple download links."
            transferZipState[localId] = TransferZipState(error = message)
            toast(message)
            return
        }
        if (chosen.size > batchMax()) {
            val message = if (mode == "all") {
                "This season has ${links.size} files, above the batch limit of ${batchMax()}."
            } else {
                "You selected ${chosen.size} episodes, above the batch limit of ${batchMax()}."
            }
            transferZipState[localId] = TransferZipState(error = message)
            toast(message)
            return
        }
        val items = chosen.mapIndexed { position, linkIndex ->
            val link = links[linkIndex]
            BatchZipItem(
                id = "${transfer.localId.ifBlank { transfer.transferId.ifBlank { "transfer" } }}-${linkIndex + 1}",
                kind = "file",
                title = link.name.ifBlank { "${transfer.name.ifBlank { "Episode" }} ${position + 1}" },
                filename = link.name,
                url = link.url,
            )
        }
        val requestedFilename = BatchZip.buildZipFilename(
            transferName = transfer.name,
            linkNames = links.map { it.name },
            indices = chosen,
            isAll = mode == "all",
        )
        transferZipState[localId] = TransferZipState(busy = true, mode = mode, count = items.size)
        viewModelScope.launch {
            try {
                val outPath = newZipCachePath()
                val outcome = repository.batchZip(outPath, filename = requestedFilename, items = items)
                pendingZipSave = PendingZipSave(
                    id = UUID.randomUUID().toString(),
                    cachePath = outcome.path.ifBlank { outPath },
                    filename = outcome.filename.ifBlank { requestedFilename },
                    successMessage = "ZIP downloaded (${items.size} ${if (items.size == 1) "file" else "files"}).",
                )
                transferZipState[localId] = TransferZipState()
            } catch (error: Exception) {
                val message = error.message ?: "Could not create ZIP."
                transferZipState[localId] = TransferZipState(error = message)
                toast(message)
            }
        }
    }

    private fun newZipCachePath(): String {
        val dir = File(appContext.cacheDir, "batch-zips").apply { mkdirs() }
        return File(dir, "batch-${UUID.randomUUID()}.zip").absolutePath
    }

    fun markZipSaveLaunched(id: String) {
        val current = pendingZipSave ?: return
        if (current.id == id && !current.launched) pendingZipSave = current.copy(launched = true)
    }

    fun cancelZipSave() {
        val current = pendingZipSave ?: return
        pendingZipSave = null
        viewModelScope.launch {
            withContext(Dispatchers.IO) { runCatching { File(current.cachePath).delete() } }
        }
        toast("ZIP save cancelled.")
    }

    fun completeZipSave(uri: Uri) {
        val current = pendingZipSave ?: return
        pendingZipSave = null
        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) {
                try {
                    val source = File(current.cachePath)
                    val output = appContext.contentResolver.openOutputStream(uri)
                        ?: error("Could not open the selected file.")
                    output.use { out ->
                        source.inputStream().use { input -> input.copyTo(out) }
                        out.flush()
                    }
                    source.delete()
                    true to ""
                } catch (error: Exception) {
                    runCatching { File(current.cachePath).delete() }
                    false to (error.message ?: "Could not save ZIP.")
                }
            }
            if (result.first) toast(current.successMessage) else toast(result.second)
        }
    }

    // -------------------- Providers --------------------

    fun setProviderDraft(providerId: String, value: String) {
        providerDrafts[providerId] = value
    }

    fun saveProviderKey(providerId: String) {
        val key = providerDrafts[providerId].orEmpty().trim()
        viewModelScope.launch {
            val (ok, keys) = withContext(Dispatchers.IO) {
                val saved = repository.saveProviderKey(providerId, key)
                saved to repository.providerKeys()
            }
            if (!ok) {
                toast("Secure storage failed. The key was not saved.")
                return@launch
            }
            providerKeys = keys
            providerDrafts[providerId] = key
            validationStates.remove(providerId)
            toast(
                if (key.isBlank()) "${providerName(providerId)} key removed."
                else "${providerName(providerId)} key saved locally.",
            )
        }
    }

    fun validateProvider(providerId: String) {
        val key = providerDrafts[providerId].orEmpty().trim()
        if (key.isEmpty()) {
            validationStates[providerId] = ProviderValidationState(
                message = "Enter an API key first.",
                ok = false,
            )
            return
        }
        validationStates[providerId] = ProviderValidationState(busy = true)
        viewModelScope.launch {
            try {
                val account: Account = repository.validateProvider(providerId, key)
                val (saved, keys) = withContext(Dispatchers.IO) {
                    repository.saveProviderKey(providerId, key) to repository.providerKeys()
                }
                if (!saved) {
                    throw ApiException("The key is valid, but secure storage failed. It was not saved.")
                }
                providerKeys = keys
                providerDrafts[providerId] = key
                val who = account.displayIdentity()
                val tier = if (account.premium) "premium" else "free"
                val expires = if (account.expiresAt.isNotBlank()) ", expires ${Format.isoDate(account.expiresAt)}" else ""
                validationStates[providerId] = ProviderValidationState(
                    message = "Valid ($who, $tier$expires)",
                    ok = true,
                )
                toast("${providerName(providerId)} key validated and saved.")
            } catch (error: Exception) {
                validationStates[providerId] = ProviderValidationState(
                    message = error.message ?: "Validation failed.",
                    ok = false,
                )
            }
        }
    }

    fun removeProviderKey(providerId: String) {
        viewModelScope.launch {
            val keys = withContext(Dispatchers.IO) {
                repository.saveProviderKey(providerId, "")
                repository.providerKeys()
            }
            providerKeys = keys
            providerDrafts[providerId] = ""
            validationStates.remove(providerId)
            toast("${providerName(providerId)} key removed.")
        }
    }

    fun setTorrentioUrl(value: String) {
        sourceDraft = sourceDraft.copy(torrentioUrl = value)
    }

    fun setEztvUrl(value: String) {
        sourceDraft = sourceDraft.copy(eztvUrl = value)
    }

    fun setInternetArchiveUrl(value: String) {
        sourceDraft = sourceDraft.copy(internetArchiveUrl = value)
    }

    fun setTorrentsCsvUrl(value: String) {
        sourceDraft = sourceDraft.copy(torrentsCsvUrl = value)
    }

    fun setKnabenUrl(value: String) {
        sourceDraft = sourceDraft.copy(knabenUrl = value)
    }

    fun setApibayUrl(value: String) {
        sourceDraft = sourceDraft.copy(apibayUrl = value)
    }

    fun setProwlarrUrl(value: String) {
        sourceDraft = sourceDraft.copy(prowlarrUrl = value)
    }

    fun setProwlarrKey(value: String) {
        sourceDraft = sourceDraft.copy(prowlarrKey = value)
    }

    fun setJackettUrl(value: String) {
        sourceDraft = sourceDraft.copy(jackettUrl = value)
    }

    fun setJackettKey(value: String) {
        sourceDraft = sourceDraft.copy(jackettKey = value)
    }

    fun setTorznab(value: String) {
        sourceDraft = sourceDraft.copy(torznab = value)
    }

    fun resetTorrentioUrl() {
        sourceDraft = sourceDraft.copy(torrentioUrl = DefaultSourceUrls.TORRENTIO)
    }

    fun resetPublicSourceDefaults() {
        sourceDraft = sourceDraft.copy(
            torrentioUrl = DefaultSourceUrls.TORRENTIO,
            eztvUrl = DefaultSourceUrls.EZTV,
            internetArchiveUrl = DefaultSourceUrls.INTERNET_ARCHIVE,
            torrentsCsvUrl = DefaultSourceUrls.TORRENTS_CSV,
            knabenUrl = DefaultSourceUrls.KNABEN,
            apibayUrl = DefaultSourceUrls.APIBAY,
        )
    }

    fun saveSources() {
        val draft = sourceDraft
        for ((label, url) in listOf(
            "Torrentio" to draft.torrentioUrl,
            "EZTV" to draft.eztvUrl,
            "Internet Archive" to draft.internetArchiveUrl,
            "Torrents-CSV" to draft.torrentsCsvUrl,
            "Knaben" to draft.knabenUrl,
            "APIBay" to draft.apibayUrl,
            "Prowlarr" to draft.prowlarrUrl,
            "Jackett" to draft.jackettUrl,
        )) {
            if (url.isNotBlank() && !isHttpUrl(url.trim())) {
                toast("$label URL must start with http:// or https://.")
                return
            }
        }
        val torznabLines = draft.torznab.split(';', '\n').map { it.trim() }.filter { it.isNotEmpty() }
        for (line in torznabLines) {
            val parts = line.split('|')
            if (parts.size < 3 || parts[1].trim().isEmpty() || parts[2].trim().isEmpty() || !isHttpUrl(parts[1].trim())) {
                toast("Torznab format is name|url|apikey; check each line.")
                return
            }
        }
        val newSources = draft.toSources()
        viewModelScope.launch {
            val (saved, loaded) = withContext(Dispatchers.IO) {
                val ok = repository.saveSources(newSources)
                ok to repository.loadSources()
            }
            if (!saved) {
                toast("Secure storage failed. Search source keys were not saved.")
                return@launch
            }
            sources = loaded
            sourceDraft = SourceDraft.from(loaded)
            searchCache.clear()
            toast("Search sources saved.")
        }
    }

    private fun isHttpUrl(value: String): Boolean =
        value.startsWith("http://", ignoreCase = true) || value.startsWith("https://", ignoreCase = true)

    fun sourceStatuses(): List<Pair<String, Boolean>> = sources.configuredSourceNames()

    fun latestSourceStatus(name: String): SourceStatus? =
        lastSources.firstOrNull { it.name == name }

    // -------------------- Status --------------------

    fun refreshStatus() {
        viewModelScope.launch {
            isOnline = checkOnline()
            storageHealthy = withContext(Dispatchers.IO) { repository.storageHealthy() }
            engineHealthy = repository.health()
            healthChecked = true
            val loaded = withContext(Dispatchers.IO) { repository.loadSources() }
            sources = loaded
            sourceDraft = SourceDraft.from(loaded)
        }
    }

    // -------------------- Back --------------------

    fun handleBack(): Boolean {
        val send = sendDialog
        if (send != null) {
            if (!send.submitting) sendDialog = null
            return true
        }
        if (detailsResult != null) {
            detailsResult = null
            return true
        }
        if (screen != Screen.Search) {
            screen = Screen.Search
            return true
        }
        return false
    }

    private fun syncBackgroundWork(forceCancel: Boolean = false) {
        val needed = transfers.any { it.isActive }
        if (needed && !backgroundWorkScheduled) {
            TransferRefreshWorker.schedulePeriodic(appContext)
            backgroundWorkScheduled = true
        } else if (!needed && (forceCancel || backgroundWorkScheduled)) {
            TransferRefreshWorker.cancelPeriodic(appContext)
            backgroundWorkScheduled = false
        }
    }

    fun toast(message: String) {
        events.tryEmit(message)
    }

    override fun onCleared() {
        runCatching { connectivity.unregisterNetworkCallback(networkCallback) }
        val id = activeSearchId
        activeSearchId = ""
        searchJob?.cancel()
        if (id.isNotBlank()) {
            // Fire-and-forget native cancellation on VM teardown.
            RustBridge.call("cancel_search", """{"searchId":"$id"}""")
        }
        pollJobs.values.forEach { it.cancel() }
        super.onCleared()
    }
}
