package com.cinebridge.app

import android.content.Context
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import com.cinebridge.app.data.CineBridgeRepository
import com.cinebridge.app.data.Notifications
import com.cinebridge.app.data.PrefsStore
import com.cinebridge.app.data.Transfer
import com.cinebridge.app.data.providerName
import java.util.concurrent.TimeUnit

/**
 * Refreshes active debrid transfers while the app is in the background and
 * posts a notification when one becomes ready. The UI handles its own faster
 * polling while it is in the foreground.
 */
class TransferRefreshWorker(
    appContext: Context,
    params: WorkerParameters,
) : CoroutineWorker(appContext, params) {
    override suspend fun doWork(): Result {
        if (AppForeground.isForeground) return Result.success()
        Notifications.createChannel(applicationContext)
        val prefs = PrefsStore(applicationContext)
        val repository = CineBridgeRepository(prefs)
        val transfers = repository.loadTransfers().toMutableList()
        var changed = false

        for (index in transfers.indices) {
            val transfer = transfers[index]
            if (!transfer.isActive) continue
            val apiKey = runCatching { prefs.providerKey(transfer.provider) }.getOrDefault("")
            if (apiKey.isBlank()) {
                transfers[index] = transfer.copy(
                    message = "No API key saved for ${providerName(transfer.provider)}.",
                    updatedAt = System.currentTimeMillis(),
                )
                changed = true
                continue
            }
            try {
                val snapshot = repository.status(transfer.provider, apiKey, transfer.transferId)
                val updated = transfer.copy(
                    status = snapshot.status.ifBlank { transfer.status },
                    name = snapshot.name.ifBlank { transfer.name },
                    message = snapshot.message.ifBlank { snapshot.rawStatus }.ifBlank { transfer.message },
                    progress = snapshot.progress.coerceIn(0.0, 100.0),
                    sizeBytes = if (snapshot.sizeBytes > 0) snapshot.sizeBytes else transfer.sizeBytes,
                    infoHash = snapshot.infoHash.ifBlank { transfer.infoHash },
                    links = if (snapshot.links.isNotEmpty()) snapshot.links else transfer.links,
                    updatedAt = System.currentTimeMillis(),
                )
                transfers[index] = updated
                changed = true
                if (transfer.status != "ready" && updated.status == "ready") {
                    Notifications.notifyReady(applicationContext, updated)
                }
            } catch (error: Exception) {
                transfers[index] = transfer.copy(
                    message = error.message ?: transfer.message,
                    updatedAt = System.currentTimeMillis(),
                )
                changed = true
            }
        }

        if (changed) repository.saveTransfers(transfers)
        if (transfers.none { it.isActive }) {
            WorkManager.getInstance(applicationContext).cancelUniqueWork(PERIODIC_WORK)
        }
        return Result.success()
    }

    companion object {
        private const val PERIODIC_WORK = "cinebridge-transfer-refresh"
        private const val IMMEDIATE_WORK = "cinebridge-transfer-refresh-now"

        fun schedulePeriodic(context: Context) {
            val request = PeriodicWorkRequestBuilder<TransferRefreshWorker>(15, TimeUnit.MINUTES)
                .setConstraints(
                    Constraints.Builder()
                        .setRequiredNetworkType(NetworkType.CONNECTED)
                        .build(),
                )
                .build()
            WorkManager.getInstance(context).enqueueUniquePeriodicWork(
                PERIODIC_WORK,
                ExistingPeriodicWorkPolicy.UPDATE,
                request,
            )
        }

        fun cancelPeriodic(context: Context) {
            WorkManager.getInstance(context).cancelUniqueWork(PERIODIC_WORK)
        }

        fun refreshSoon(context: Context) {
            val request = OneTimeWorkRequestBuilder<TransferRefreshWorker>()
                .setInitialDelay(1, TimeUnit.MINUTES)
                .setConstraints(
                    Constraints.Builder()
                        .setRequiredNetworkType(NetworkType.CONNECTED)
                        .build(),
                )
                .build()
            WorkManager.getInstance(context).enqueueUniqueWork(
                IMMEDIATE_WORK,
                ExistingWorkPolicy.REPLACE,
                request,
            )
        }
    }
}
