package com.cinebridge.app.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Share
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.cinebridge.app.CineBridgeViewModel
import com.cinebridge.app.data.BatchZip
import com.cinebridge.app.data.Format
import com.cinebridge.app.data.Transfer
import com.cinebridge.app.data.TransferLink
import com.cinebridge.app.data.providerName
import com.cinebridge.app.ui.CinePanel
import com.cinebridge.app.ui.CineTextField
import com.cinebridge.app.ui.EmptyState
import com.cinebridge.app.ui.GhostButton
import com.cinebridge.app.ui.PrimaryButton
import com.cinebridge.app.ui.SecondaryButton
import com.cinebridge.app.ui.StatusBadge
import com.cinebridge.app.ui.TransferLinkSelect
import com.cinebridge.app.ui.TransferZipToolbar
import com.cinebridge.app.ui.copyText
import com.cinebridge.app.ui.openUrl
import com.cinebridge.app.ui.shareText
import com.cinebridge.app.ui.theme.Accent
import com.cinebridge.app.ui.theme.Accent2
import com.cinebridge.app.ui.theme.BgElev2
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
fun DownloadsScreen(
    viewModel: CineBridgeViewModel,
    contentPadding: androidx.compose.foundation.layout.PaddingValues,
    header: (@Composable () -> Unit)? = null,
) {
    val context = LocalContext.current
    val visibleTransfers = viewModel.filteredTransfers()
    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = contentPadding,
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        header?.let { headerContent -> item { headerContent() } }
        item {
            CinePanel(modifier = Modifier.fillMaxWidth()) {
                Column {
                    BoxWithConstraints(Modifier.fillMaxWidth()) {
                        val wide = maxWidth >= 640.dp
                        if (wide) {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.SpaceBetween,
                                verticalAlignment = Alignment.Top,
                            ) {
                                Column(Modifier.weight(1f)) {
                                    Text("Transfers", style = MaterialTheme.typography.titleLarge, color = TextMain)
                                    Spacer(Modifier.height(4.dp))
                                    Text(
                                        "Your on-device transfer history. Status is refreshed from the provider when you open, refresh, or poll an item.",
                                        color = TextMuted,
                                        fontFamily = DmSans,
                                        fontSize = 12.sp,
                                        lineHeight = 18.sp,
                                    )
                                }
                                Spacer(Modifier.width(16.dp))
                                HeaderActions(viewModel, wide = true)
                            }
                        } else {
                            Column {
                                Text("Transfers", style = MaterialTheme.typography.titleLarge, color = TextMain)
                                Spacer(Modifier.height(4.dp))
                                Text(
                                    "Your on-device transfer history. Status is refreshed from the provider when you open, refresh, or poll an item.",
                                    color = TextMuted,
                                    fontFamily = DmSans,
                                    fontSize = 12.sp,
                                    lineHeight = 18.sp,
                                )
                                Spacer(Modifier.height(12.dp))
                                HeaderActions(viewModel, wide = false)
                            }
                        }
                    }
                    Spacer(Modifier.height(16.dp))
                    CineTextField(
                        value = viewModel.downloadsFilter,
                        onValueChange = { viewModel.downloadsFilter = it },
                        modifier = Modifier.fillMaxWidth(),
                        placeholder = "Filter transfers…",
                    )
                }
            }
        }

        if (visibleTransfers.isEmpty()) {
            item {
                EmptyState(
                    icon = Icons.Rounded.Download,
                    title = if (viewModel.transfers.isEmpty()) "No transfers yet" else "No matching transfers",
                    text = if (viewModel.transfers.isEmpty()) {
                        "When you send a torrent to a debrid provider, it appears here and persists across app restarts."
                    } else {
                        "Try a different filter."
                    },
                    modifier = Modifier.fillMaxWidth(),
                    actions = {
                        if (viewModel.transfers.isEmpty()) {
                            SecondaryButton("Find something to watch", { viewModel.goToSearch() })
                        }
                    },
                )
            }
        } else {
            items(visibleTransfers, key = { it.localId }) { transfer ->
                TransferCard(viewModel, transfer)
            }
        }

        item {
            Text(
                "Transfer history is stored only on this device. Removing it here does not delete the transfer from your debrid account.",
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
private fun HeaderActions(viewModel: CineBridgeViewModel, wide: Boolean) {
    FlowRow(
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        SecondaryButton(
            text = if (viewModel.refreshAllBusy) "Refreshing…" else "Refresh all",
            onClick = viewModel::refreshAllTransfers,
            enabled = !viewModel.refreshAllBusy,
            icon = Icons.Rounded.Refresh,
            compact = wide,
        )
        GhostButton(
            text = "Clear history",
            onClick = viewModel::clearHistory,
            compact = wide,
        )
    }
}

@Composable
private fun TransferCard(viewModel: CineBridgeViewModel, transfer: Transfer) {
    val context = LocalContext.current
    val busy = viewModel.transferBusy[transfer.localId] == true
    val zipLinks = transfer.links.filter { BatchZip.isHttpUrl(it.url) }
    val canZip = zipLinks.size > 1
    val zipIndexByLink = mutableMapOf<Int, Int>()
    var nextZipIndex = 0
    transfer.links.forEachIndexed { index, link ->
        if (BatchZip.isHttpUrl(link.url)) {
            zipIndexByLink[index] = nextZipIndex
            nextZipIndex++
        }
    }
    val pct = transfer.progress.coerceIn(0.0, 100.0)
    val showProgress = transfer.status in setOf("processing", "queued") || (pct > 0 && pct < 100)

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(Color.White.copy(alpha = 0.025f))
            .border(1.dp, LineSoft, RoundedCornerShape(14.dp))
            .padding(16.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.Top,
        ) {
            Column(Modifier.weight(1f)) {
                Text(
                    transfer.name.ifBlank { "Untitled transfer" },
                    color = TextMain,
                    fontFamily = DmSans,
                    fontWeight = FontWeight.SemiBold,
                    fontSize = 14.sp,
                    lineHeight = 20.sp,
                    maxLines = 3,
                    overflow = TextOverflow.Ellipsis,
                )
                Spacer(Modifier.height(4.dp))
                Text(
                    "${providerName(transfer.provider)} · ID ${transfer.transferId.ifBlank { "—" }}",
                    color = TextDim,
                    fontFamily = DmSans,
                    fontSize = 10.5.sp,
                )
            }
            Spacer(Modifier.width(12.dp))
            StatusBadge(transfer.status)
        }
        Spacer(Modifier.height(10.dp))
        FlowRow(
            horizontalArrangement = Arrangement.spacedBy(14.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            Meta("Status", transfer.message.ifBlank { Format.statusLabel(transfer.status) })
            Meta("Added", Format.date(transfer.createdAt))
            Meta("Updated", Format.relative(transfer.updatedAt))
            if (transfer.sizeBytes > 0) Meta("Size", Format.bytes(transfer.sizeBytes))
        }
        if (showProgress) {
            Spacer(Modifier.height(11.dp))
            Box(
                Modifier
                    .fillMaxWidth()
                    .height(6.dp)
                    .clip(CircleShape)
                    .background(Color.White.copy(alpha = 0.06f)),
            ) {
                Box(
                    Modifier
                        .fillMaxWidth((pct / 100.0).toFloat())
                        .height(6.dp)
                        .clip(CircleShape)
                        .background(Brush.horizontalGradient(listOf(Color(0xFFC99656), Accent2))),
                )
            }
            Spacer(Modifier.height(4.dp))
            Text(Format.progress(pct), color = TextDim, fontFamily = DmSans, fontSize = 10.5.sp)
        }
        Spacer(Modifier.height(12.dp))
        FlowRow(
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            SecondaryButton(
                text = "Refresh",
                onClick = { viewModel.refreshTransfer(transfer.localId) },
                enabled = !busy,
                icon = Icons.Rounded.Refresh,
                compact = true,
            )
            if (transfer.isReady) {
                PrimaryButton(
                    text = "Get download links",
                    onClick = { viewModel.fetchLinks(transfer.localId) },
                    enabled = !busy,
                    loading = busy && transfer.links.isEmpty(),
                    compact = true,
                )
            } else if (transfer.isActive) {
                SecondaryButton(
                    text = "Check links",
                    onClick = { viewModel.fetchLinks(transfer.localId) },
                    enabled = !busy,
                    loading = busy,
                    compact = true,
                )
            }
            GhostButton(
                text = "Copy magnet",
                onClick = {
                    if (transfer.magnet.isBlank()) {
                        viewModel.toast("No magnet stored for this transfer.")
                    } else {
                        copyText(context, "magnet", transfer.magnet)
                        viewModel.toast("Magnet copied to clipboard.")
                    }
                },
                enabled = transfer.magnet.isNotBlank(),
                icon = Icons.Rounded.ContentCopy,
                compact = true,
            )
            if (transfer.magnet.isNotBlank()) {
                GhostButton(
                    text = "Share",
                    onClick = { shareText(context, transfer.name, transfer.magnet) },
                    icon = Icons.Rounded.Share,
                    compact = true,
                )
            }
            GhostButton(
                text = "Remove from history",
                onClick = { viewModel.removeTransfer(transfer.localId) },
                danger = true,
                compact = true,
            )
        }
        if (canZip) {
            Spacer(Modifier.height(12.dp))
            TransferZipToolbar(viewModel, transfer, zipLinks.size)
        }
        if (transfer.links.isNotEmpty()) {
            Spacer(Modifier.height(12.dp))
            Box(Modifier.fillMaxWidth().height(1.dp).background(LineSoft))
            Spacer(Modifier.height(10.dp))
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                transfer.links.forEachIndexed { index, link ->
                    LinkRow(
                        viewModel = viewModel,
                        transfer = transfer,
                        link = link,
                        index = index,
                        zipIndex = if (canZip) zipIndexByLink[index] else null,
                        zipCount = zipLinks.size,
                    )
                }
            }
        }
    }
}

@Composable
private fun Meta(label: String, value: String) {
    Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        Text(label, color = TextMuted, fontFamily = DmSans, fontWeight = FontWeight.SemiBold, fontSize = 10.5.sp)
        Text(Format.truncate(value, 70), color = TextDim, fontFamily = DmSans, fontSize = 10.5.sp, maxLines = 1)
    }
}

@Composable
private fun LinkRow(
    viewModel: CineBridgeViewModel,
    transfer: Transfer,
    link: TransferLink,
    index: Int,
    zipIndex: Int? = null,
    zipCount: Int = 0,
) {
    val context = LocalContext.current
    BoxWithConstraints(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(10.dp))
            .background(Color.Black.copy(alpha = 0.18f))
            .border(1.dp, Color.White.copy(alpha = 0.04f), RoundedCornerShape(10.dp))
            .padding(10.dp),
    ) {
        val wide = maxWidth >= 500.dp
        val name = link.name.ifBlank { transfer.name.ifBlank { "File ${index + 1}" } }
        val info: @Composable () -> Unit = {
            Text(
                buildString {
                    append(name)
                    if (link.sizeBytes > 0) append(" · ${Format.bytes(link.sizeBytes)}")
                },
                color = TextMuted,
                fontFamily = DmSans,
                fontSize = 11.sp,
                lineHeight = 16.sp,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
        if (wide) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (zipIndex != null) {
                    TransferLinkSelect(viewModel, transfer, zipIndex, zipCount)
                    Spacer(Modifier.width(8.dp))
                }
                Box(Modifier.weight(1f)) { info() }
                Spacer(Modifier.width(10.dp))
                LinkActions(viewModel, link)
            }
        } else {
            Column {
                Row(verticalAlignment = Alignment.Top) {
                    if (zipIndex != null) {
                        TransferLinkSelect(viewModel, transfer, zipIndex, zipCount)
                        Spacer(Modifier.width(8.dp))
                    }
                    Box(Modifier.weight(1f)) { info() }
                }
                Spacer(Modifier.height(8.dp))
                LinkActions(viewModel, link)
            }
        }
    }
}

@Composable
private fun LinkActions(viewModel: CineBridgeViewModel, link: TransferLink) {
    val context = LocalContext.current
    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        PrimaryButton(
            text = "Download",
            onClick = { openUrl(context, link.url) },
            compact = true,
            icon = Icons.AutoMirrored.Rounded.OpenInNew,
        )
        SecondaryButton(
            text = "Copy link",
            onClick = {
                copyText(context, "download link", link.url)
                viewModel.toast("Download link copied.")
            },
            compact = true,
            icon = Icons.Rounded.ContentCopy,
        )
    }
}
