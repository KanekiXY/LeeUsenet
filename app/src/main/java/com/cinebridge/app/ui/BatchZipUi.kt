package com.cinebridge.app.ui

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.FolderZip
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.cinebridge.app.CineBridgeViewModel
import com.cinebridge.app.data.BatchZip
import com.cinebridge.app.data.SearchResult
import com.cinebridge.app.data.Transfer
import com.cinebridge.app.data.TransferZipState
import com.cinebridge.app.ui.theme.Accent
import com.cinebridge.app.ui.theme.Accent2
import com.cinebridge.app.ui.theme.DmSans
import com.cinebridge.app.ui.theme.Line
import com.cinebridge.app.ui.theme.LineSoft
import com.cinebridge.app.ui.theme.TextDim
import com.cinebridge.app.ui.theme.TextMuted

/**
 * Hosts the system "Save as" document picker for completed batch ZIP archives.
 * The archive is written to the app cache by the Rust engine, then copied to
 * the user-chosen document location so no storage permission is required.
 */
@Composable
fun BatchZipSaveHost(viewModel: CineBridgeViewModel) {
    val createDocument = rememberLauncherForActivityResult(
        ActivityResultContracts.CreateDocument(BatchZip.MIME_TYPE),
    ) { uri ->
        if (uri == null) viewModel.cancelZipSave() else viewModel.completeZipSave(uri)
    }
    val pending = viewModel.pendingZipSave
    LaunchedEffect(pending?.id, pending?.launched) {
        val target = pending ?: return@LaunchedEffect
        if (target.launched) return@LaunchedEffect
        viewModel.markZipSaveLaunched(target.id)
        createDocument.launch(target.filename)
    }
}

@Composable
fun BatchCheckBox(
    checked: Boolean,
    enabled: Boolean,
    onCheckedChange: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
    description: String? = null,
) {
    val shape = RoundedCornerShape(6.dp)
    Box(
        modifier = modifier
            .size(22.dp)
            .alpha(if (enabled) 1f else 0.45f)
            .clip(shape)
            .background(if (checked) Accent else Color.White.copy(alpha = 0.04f))
            .border(1.dp, if (checked) Accent2 else Line, shape)
            .toggleable(
                value = checked,
                enabled = enabled,
                role = Role.Checkbox,
                onValueChange = onCheckedChange,
            )
            .then(
                if (description != null) {
                    Modifier.semantics { contentDescription = description }
                } else {
                    Modifier
                },
            ),
        contentAlignment = Alignment.Center,
    ) {
        if (checked) {
            Icon(
                Icons.Rounded.Check,
                contentDescription = null,
                tint = Color(0xFF1A140E),
                modifier = Modifier.size(16.dp),
            )
        }
    }
}

@Composable
fun SearchResultSelect(viewModel: CineBridgeViewModel, result: SearchResult) {
    val canZip = result.id.isNotBlank() && (result.torrentUrl.isNotBlank() || result.magnet.isNotBlank())
    val checked = result.id in viewModel.activeBatchSelection()
    BatchCheckBox(
        checked = checked,
        enabled = canZip && !viewModel.batchZipBusy,
        onCheckedChange = { viewModel.toggleBatchSelection(result) },
        description = if (canZip) "Select for ZIP download" else "No torrent URL or magnet available",
    )
}

@Composable
fun SearchBatchBar(viewModel: CineBridgeViewModel) {
    val selected = viewModel.activeBatchSelection()
    val count = selected.size
    val max = viewModel.batchMax()
    val busy = viewModel.batchZipBusy
    val selectableCount = viewModel.selectableBatchResults().size
    val shape = RoundedCornerShape(12.dp)
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(shape)
            .background(Color.Black.copy(alpha = 0.16f))
            .border(1.dp, LineSoft, shape)
            .padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Row(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Badge(
                    text = "Batch ZIP",
                    color = Accent2,
                    background = Accent.copy(alpha = 0.10f),
                )
                Text(
                    "$count selected · max $max",
                    color = TextMuted,
                    fontFamily = DmSans,
                    fontWeight = FontWeight.SemiBold,
                    fontSize = 11.sp,
                )
            }
        }
        FlowRow(
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            SecondaryButton(
                text = "Select All",
                onClick = { viewModel.selectAllBatch() },
                enabled = !busy && selectableCount > 0,
                compact = true,
            )
            GhostButton(
                text = "Clear",
                onClick = { viewModel.clearBatchSelection() },
                enabled = !busy && count > 0,
                compact = true,
            )
            PrimaryButton(
                text = if (busy) "Preparing ZIP…" else "Download ZIP",
                onClick = { viewModel.downloadBatchZip() },
                enabled = !busy && count > 0,
                loading = busy,
                icon = if (busy) null else Icons.Rounded.FolderZip,
                compact = true,
            )
        }
    }
}

@Composable
fun TransferLinkSelect(
    viewModel: CineBridgeViewModel,
    transfer: Transfer,
    zipIndex: Int,
    zipCount: Int,
) {
    val busy = viewModel.transferZipState[transfer.localId]?.busy == true
    val selected = zipIndex in viewModel.selectedTransferZipIndices(transfer.localId, zipCount)
    BatchCheckBox(
        checked = selected,
        enabled = !busy,
        onCheckedChange = { viewModel.toggleTransferZipIndex(transfer.localId, zipIndex, zipCount) },
        description = "Select episode for ZIP",
    )
}

@Composable
fun TransferZipToolbar(viewModel: CineBridgeViewModel, transfer: Transfer, zipCount: Int) {
    val localId = transfer.localId
    val state = viewModel.transferZipState[localId] ?: TransferZipState()
    val selected = viewModel.selectedTransferZipIndices(localId, zipCount)
    val selectedCount = selected.size
    val busy = state.busy
    val shape = RoundedCornerShape(12.dp)
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(shape)
            .background(Color.Black.copy(alpha = 0.18f))
            .border(1.dp, LineSoft, shape)
            .padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                "$selectedCount of $zipCount selected",
                color = TextMuted,
                fontFamily = DmSans,
                fontWeight = FontWeight.SemiBold,
                fontSize = 11.sp,
            )
            Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                SecondaryButton(
                    text = "Select All",
                    onClick = { viewModel.selectAllTransferZip(localId) },
                    enabled = !busy && selectedCount < zipCount,
                    compact = true,
                )
                GhostButton(
                    text = "Clear",
                    onClick = { viewModel.clearTransferZipSelection(localId) },
                    enabled = !busy && selectedCount > 0,
                    compact = true,
                )
            }
        }
        FlowRow(
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            PrimaryButton(
                text = if (busy && state.mode == "selected") "Preparing ZIP…" else "Download Selected (ZIP)",
                onClick = { viewModel.downloadTransferZip(localId, selected.sorted(), "selected") },
                enabled = !busy && selectedCount > 0,
                loading = busy && state.mode == "selected",
                icon = if (busy && state.mode == "selected") null else Icons.Rounded.FolderZip,
                compact = true,
            )
            SecondaryButton(
                text = if (busy && state.mode == "all") "Preparing ZIP…" else "Download All (ZIP)",
                onClick = { viewModel.downloadTransferZip(localId, null, "all") },
                enabled = !busy,
                loading = busy && state.mode == "all",
                compact = true,
            )
        }
        if (busy) {
            Text(
                "Building ZIP from ${state.count} files…",
                color = TextDim,
                fontFamily = DmSans,
                fontSize = 10.5.sp,
            )
        }
        if (state.error.isNotBlank()) {
            Text(
                state.error,
                color = Color(0xFFFFB4AE),
                fontFamily = DmSans,
                fontSize = 10.5.sp,
                lineHeight = 16.sp,
            )
        }
    }
}
