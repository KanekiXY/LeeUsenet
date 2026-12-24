package com.cinebridge.app.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
import androidx.compose.material.icons.rounded.Share
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.cinebridge.app.CineBridgeViewModel
import com.cinebridge.app.data.Format
import com.cinebridge.app.data.SearchResult
import com.cinebridge.app.ui.theme.Accent
import com.cinebridge.app.ui.theme.BgElev
import com.cinebridge.app.ui.theme.DmSans
import com.cinebridge.app.ui.theme.LineSoft
import com.cinebridge.app.ui.theme.TextDim
import com.cinebridge.app.ui.theme.TextMain
import com.cinebridge.app.ui.theme.TextMuted

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DetailsSheet(viewModel: CineBridgeViewModel) {
    val result = viewModel.detailsResult ?: return
    val context = LocalContext.current
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)

    ModalBottomSheet(
        onDismissRequest = viewModel::closeDetails,
        sheetState = sheetState,
        containerColor = BgElev,
        contentColor = TextMain,
        dragHandle = {
            HorizontalDivider(
                modifier = Modifier.padding(top = 10.dp, bottom = 6.dp).widthIn(max = 36.dp),
                thickness = 4.dp,
                color = Color.White.copy(alpha = 0.18f),
            )
        },
    ) {
        Box(
            modifier = Modifier.fillMaxWidth(),
            contentAlignment = Alignment.TopCenter,
        ) {
        Column(
            modifier = Modifier
                .widthIn(max = 760.dp)
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(start = 22.dp, end = 22.dp, bottom = 20.dp)
                .navigationBarsPadding(),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.Top,
            ) {
                Column(Modifier.weight(1f)) {
                    Text(
                        "TORRENT DETAILS",
                        color = Accent,
                        fontFamily = DmSans,
                        fontWeight = FontWeight.Bold,
                        fontSize = 9.5.sp,
                        letterSpacing = 1.4.sp,
                    )
                    Spacer(Modifier.height(5.dp))
                    Text(
                        result.title,
                        style = MaterialTheme.typography.titleLarge,
                        color = TextMain,
                        lineHeight = 24.sp,
                    )
                }
                androidx.compose.material3.IconButton(onClick = viewModel::closeDetails) {
                    Icon(Icons.Rounded.Close, contentDescription = "Close", tint = TextMuted)
                }
            }
            Spacer(Modifier.height(16.dp))
            DetailGrid(result)
            Spacer(Modifier.height(16.dp))
            Text(
                "CineBridge does not host or download torrent content. When you continue, the magnet or torrent is sent to the debrid provider you choose, using your API key.",
                color = TextMuted,
                fontFamily = DmSans,
                fontSize = 11.5.sp,
                lineHeight = 18.sp,
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(12.dp))
                    .background(Color.White.copy(alpha = 0.03f))
                    .border(1.dp, LineSoft, RoundedCornerShape(12.dp))
                    .padding(14.dp),
            )
            Spacer(Modifier.height(18.dp))
            FlowRow(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                SecondaryButton(
                    text = if (result.magnet.isNotBlank()) "Copy magnet" else "Copy torrent URL",
                    onClick = {
                        val value = result.magnet.ifBlank { result.torrentUrl }
                        if (value.isBlank()) {
                            viewModel.toast("No magnet or torrent URL is available for this result.")
                        } else {
                            copyText(context, "torrent link", value)
                            viewModel.toast("Link copied to clipboard.")
                        }
                    },
                    icon = Icons.Rounded.ContentCopy,
                    enabled = result.magnet.isNotBlank() || result.torrentUrl.isNotBlank(),
                )
                val shareValue = result.magnet.ifBlank { result.torrentUrl }
                SecondaryButton(
                    text = "Share",
                    onClick = { shareText(context, result.title, shareValue) },
                    icon = Icons.Rounded.Share,
                    enabled = shareValue.isNotBlank(),
                )
                if (result.infoUrl.isNotBlank()) {
                    SecondaryButton(
                        text = "Source page",
                        onClick = { openUrl(context, result.infoUrl) },
                        icon = Icons.AutoMirrored.Rounded.OpenInNew,
                    )
                }
                PrimaryButton(
                    text = "Send to debrid",
                    onClick = { viewModel.openSendForResult(result) },
                    enabled = result.magnet.isNotBlank() || result.torrentUrl.isNotBlank(),
                )
            }
        }
        }
    }
}

@Composable
private fun DetailGrid(result: SearchResult) {
    val rows = listOf(
        "Source" to result.source,
        "Category" to Format.categoryLabel(result.category),
        "Year" to (if (result.year > 0) result.year.toString() else "—"),
        "Season / Episode" to when {
            result.season > 0 && result.episode > 0 -> "S%02dE%02d".format(result.season, result.episode)
            result.season > 0 -> "Season ${result.season}"
            else -> "—"
        },
        "Quality" to result.quality.ifBlank { "—" },
        "Format" to result.format.ifBlank { "—" },
        "Size" to Format.bytes(result.sizeBytes),
        "Seeders" to (result.seeders?.toString() ?: "—"),
        "Leechers" to (result.leechers?.toString() ?: "—"),
        "Published" to Format.isoDate(result.publishedAt),
        "IMDb ID" to result.imdbId.ifBlank { "—" },
        "TMDB ID" to result.tmdbId.ifBlank { "—" },
        "Info hash" to result.infoHash.ifBlank { "—" },
        "Magnet" to result.magnet.ifBlank { "Not provided by source" },
        "Torrent URL" to result.torrentUrl.ifBlank { "—" },
        "Info page" to result.infoUrl.ifBlank { "—" },
    )
    Column(verticalArrangement = Arrangement.spacedBy(9.dp)) {
        rows.forEach { (label, value) ->
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(14.dp),
                verticalAlignment = Alignment.Top,
            ) {
                Text(
                    label,
                    color = TextDim,
                    fontFamily = DmSans,
                    fontSize = 11.sp,
                    modifier = Modifier.widthIn(min = 84.dp, max = 100.dp),
                )
                Text(
                    Format.truncate(value, 160),
                    color = TextMain,
                    fontFamily = if (label == "Info hash" || label == "Magnet" || label == "Torrent URL") {
                        FontFamily.Monospace
                    } else {
                        DmSans
                    },
                    fontSize = 11.5.sp,
                    lineHeight = 17.sp,
                    modifier = Modifier.weight(1f),
                )
            }
        }
    }
}
