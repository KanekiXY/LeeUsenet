package com.cinebridge.app.ui.screens

import android.os.Build
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.cinebridge.app.CineBridgeViewModel
import com.cinebridge.app.data.Format
import com.cinebridge.app.data.Screen
import com.cinebridge.app.data.SourceStatus
import com.cinebridge.app.ui.CinePanel
import com.cinebridge.app.ui.Badge
import com.cinebridge.app.ui.PrimaryButton
import com.cinebridge.app.ui.SecondaryButton
import com.cinebridge.app.ui.SectionHeading
import com.cinebridge.app.ui.StatusDot
import com.cinebridge.app.ui.theme.Accent
import com.cinebridge.app.ui.theme.Blue
import com.cinebridge.app.ui.theme.DmSans
import com.cinebridge.app.ui.theme.Green
import com.cinebridge.app.ui.theme.Line
import com.cinebridge.app.ui.theme.LineSoft
import com.cinebridge.app.ui.theme.Red
import com.cinebridge.app.ui.theme.TextDim
import com.cinebridge.app.ui.theme.TextMain
import com.cinebridge.app.ui.theme.TextMuted
import com.cinebridge.app.ui.theme.Yellow

@Composable
fun StatusScreen(
    viewModel: CineBridgeViewModel,
    contentPadding: androidx.compose.foundation.layout.PaddingValues,
    header: (@Composable () -> Unit)? = null,
) {
    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = contentPadding,
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        header?.let { headerContent -> item { headerContent() } }
        item {
            CinePanel(modifier = Modifier.fillMaxWidth()) {
                Column {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.Top,
                    ) {
                        Column(Modifier.weight(1f)) {
                            SectionHeading(
                                title = "Application status",
                                subtitle = "Live app health, connectivity, and search-source configuration. Secrets are never shown.",
                            )
                        }
                        Spacer(Modifier.size(12.dp))
                        SecondaryButton(
                            text = "Refresh",
                            onClick = viewModel::refreshStatus,
                            icon = Icons.Rounded.Refresh,
                            compact = true,
                        )
                    }
                    Spacer(Modifier.height(16.dp))
                    StatusGrid(viewModel)
                }
            }
        }

        item {
            CinePanel(modifier = Modifier.fillMaxWidth()) {
                Column {
                    SectionHeading(
                        title = "Search sources",
                        subtitle = "Sources are configured inside this app and queried directly from your device. Unconfigured sources are shown but not used.",
                    )
                    Spacer(Modifier.height(16.dp))
                    SourceGrid(viewModel)
                }
            }
        }

        item {
            CinePanel(modifier = Modifier.fillMaxWidth()) {
                Column {
                    Text(
                        "Setup",
                        color = TextMain,
                        fontFamily = DmSans,
                        fontWeight = FontWeight.Bold,
                        fontSize = 14.sp,
                    )
                    Spacer(Modifier.height(10.dp))
                    SetupLine("Public sources", "Torrentio, EZTV, Internet Archive, Torrents-CSV, Knaben, and APIBay are enabled by default and can be toggled individually in Providers.")
                    SetupLine("Prowlarr (recommended)", "In Providers, enter the Prowlarr base URL and API key. Prowlarr aggregates your indexers (including Cloudflare-gated trackers) behind one API.")
                    SetupLine("Jackett", "In Providers, enter the Jackett base URL and API key. CineBridge queries Jackett's all-indexers Torznab endpoint.")
                    SetupLine("Direct Torznab (advanced)", "Add name|url|apikey lines in Providers. Use HTTPS where possible, especially outside your home network.")
                    Spacer(Modifier.height(10.dp))
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        PrimaryButton("Configure sources", { viewModel.navigate(Screen.Providers) }, compact = true)
                        SecondaryButton("Paste magnet", { viewModel.navigate(Screen.Providers) }, compact = true)
                    }
                }
            }
        }

        item {
            Text(
                "CineBridge does not bypass CAPTCHAs, private tracker access controls, or provider quotas. Indexer and debrid errors are shown exactly as received.",
                color = TextDim,
                fontFamily = DmSans,
                fontSize = 10.5.sp,
                lineHeight = 16.sp,
                modifier = Modifier.padding(vertical = 4.dp),
            )
        }
    }
}

@Composable
private fun StatusGrid(viewModel: CineBridgeViewModel) {
    val appValue = when {
        !viewModel.isOnline -> "Offline"
        !viewModel.engineHealthy && viewModel.healthChecked -> "Engine unavailable"
        !viewModel.storageHealthy -> "Storage degraded"
        else -> "Healthy"
    }
    val appColor = when {
        !viewModel.isOnline -> Yellow
        !viewModel.engineHealthy && viewModel.healthChecked -> Red
        !viewModel.storageHealthy -> Yellow
        else -> Green
    }
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val columns = when {
            maxWidth >= 760.dp -> 4
            else -> 2
        }
        val cards = listOf(
            StatusCardData("App", appValue, if (viewModel.healthChecked) "Native Rust engine" else "Checking…", appColor),
            StatusCardData("Environment", "On-device", "Android ${Build.VERSION.RELEASE} · no database", TextMain),
            StatusCardData("Network", if (viewModel.isOnline) "Online" else "Offline", if (viewModel.isOnline) "Internet available" else "Connect to search", if (viewModel.isOnline) Green else Yellow),
            StatusCardData("Search timeout", "12 s", "Session cache 90 s", TextMain),
        )
        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
            cards.chunked(columns).forEach { rowCards ->
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    rowCards.forEach { card ->
                        StatusCard(card, Modifier.weight(1f))
                    }
                    repeat(columns - rowCards.size) { Spacer(Modifier.weight(1f)) }
                }
            }
        }
    }
}

private data class StatusCardData(
    val label: String,
    val value: String,
    val sub: String,
    val color: Color,
)

@Composable
private fun StatusCard(card: StatusCardData, modifier: Modifier = Modifier) {
    Column(
        modifier = modifier
            .clip(RoundedCornerShape(14.dp))
            .background(Color.Black.copy(alpha = 0.18f))
            .border(1.dp, LineSoft, RoundedCornerShape(14.dp))
            .padding(14.dp),
    ) {
        Text(
            card.label.uppercase(),
            color = TextDim,
            fontFamily = DmSans,
            fontWeight = FontWeight.Bold,
            fontSize = 9.sp,
            letterSpacing = 0.9.sp,
        )
        Spacer(Modifier.height(7.dp))
        Text(
            card.value,
            color = card.color,
            fontFamily = DmSans,
            fontWeight = FontWeight.Bold,
            fontSize = 15.sp,
            lineHeight = 20.sp,
        )
        Spacer(Modifier.height(3.dp))
        Text(
            card.sub,
            color = TextDim,
            fontFamily = DmSans,
            fontSize = 9.5.sp,
            lineHeight = 14.sp,
        )
    }
}

@Composable
private fun SourceGrid(viewModel: CineBridgeViewModel) {
    val sources = viewModel.sourceStatuses()
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val columns = if (maxWidth >= 650.dp) 2 else 1
        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
            sources.chunked(columns).forEach { rowSources ->
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                    verticalAlignment = Alignment.Top,
                ) {
                    rowSources.forEach { (name, configured) ->
                        SourceCard(
                            viewModel = viewModel,
                            name = name,
                            configured = configured,
                            latest = viewModel.latestSourceStatus(name),
                            modifier = Modifier.weight(1f),
                        )
                    }
                    repeat(columns - rowSources.size) { Spacer(Modifier.weight(1f)) }
                }
            }
        }
    }
}

@Composable
private fun SourceCard(
    viewModel: CineBridgeViewModel,
    name: String,
    configured: Boolean,
    latest: SourceStatus?,
    modifier: Modifier = Modifier,
) {
    Column(
        modifier = modifier
            .clip(RoundedCornerShape(14.dp))
            .background(Color.Black.copy(alpha = 0.18f))
            .border(1.dp, LineSoft, RoundedCornerShape(14.dp))
            .padding(14.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                sourceDisplayName(name),
                color = TextMain,
                fontFamily = DmSans,
                fontWeight = FontWeight.Bold,
                fontSize = 13.5.sp,
            )
            Badge(
                text = if (configured) "Configured" else "Not configured",
                color = if (configured) Color(0xFF9DDBB8) else TextDim,
                background = if (configured) Green.copy(alpha = 0.1f) else Color.White.copy(alpha = 0.05f),
                modifier = Modifier.border(
                    1.dp,
                    if (configured) Green.copy(alpha = 0.2f) else LineSoft,
                    CircleShape,
                ),
            )
        }
        Spacer(Modifier.height(6.dp))
        Text(
            if (configured) "Ready to be queried for searches." else "Disabled or missing credentials in Providers.",
            color = TextMuted,
            fontFamily = DmSans,
            fontSize = 10.5.sp,
            lineHeight = 16.sp,
        )
        if (latest != null) {
            Spacer(Modifier.height(9.dp))
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                StatusDot(if (latest.pending) null else latest.ok)
                Text(
                    when {
                        !latest.configured -> "Disabled"
                        latest.pending -> "Searching…"
                        latest.ok -> "Last search: ${Format.plural(latest.count, "result")} in ${latest.elapsedMs} ms"
                        latest.circuitOpen -> "Temporarily paused after repeated failures"
                        else -> latest.error.ifBlank { "Last search failed" }
                    },
                    color = TextDim,
                    fontFamily = DmSans,
                    fontSize = 9.5.sp,
                    lineHeight = 14.sp,
                )
            }
        }
    }
}

private fun sourceDisplayName(name: String): String = when (name.lowercase()) {
    "torrentio" -> "Torrentio"
    "eztv" -> "EZTV"
    "internetarchive" -> "Internet Archive"
    "torrents-csv" -> "Torrents-CSV"
    "knaben" -> "Knaben"
    "apibay" -> "APIBay"
    "prowlarr" -> "Prowlarr"
    "jackett" -> "Jackett"
    else -> name.replaceFirstChar { if (it.isLowerCase()) it.titlecase() else it.toString() }
}

@Composable
private fun SetupLine(title: String, body: String) {
    Row(
        modifier = Modifier.fillMaxWidth().padding(vertical = 3.dp),
        horizontalArrangement = Arrangement.spacedBy(10.dp),
        verticalAlignment = Alignment.Top,
    ) {
        Box(Modifier.padding(top = 7.dp).size(4.dp).clip(CircleShape).background(Accent))
        Column(Modifier.weight(1f)) {
            Text(
                title,
                color = TextMain,
                fontFamily = DmSans,
                fontWeight = FontWeight.SemiBold,
                fontSize = 11.5.sp,
            )
            Text(
                body,
                color = TextMuted,
                fontFamily = DmSans,
                fontSize = 10.5.sp,
                lineHeight = 16.sp,
            )
        }
    }
}
