package com.cinebridge.app.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.automirrored.rounded.Send
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.RadioButton
import androidx.compose.material3.RadioButtonDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.cinebridge.app.CineBridgeViewModel
import com.cinebridge.app.data.DebridProviders
import com.cinebridge.app.data.Screen
import com.cinebridge.app.data.SendDialogState
import com.cinebridge.app.data.providerName
import com.cinebridge.app.ui.theme.Accent
import com.cinebridge.app.ui.theme.Accent2
import com.cinebridge.app.ui.theme.BgElev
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

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SendSheet(viewModel: CineBridgeViewModel) {
    val state = viewModel.sendDialog ?: return
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val savedProviders = DebridProviders.count { viewModel.providerKeys[it.id].orEmpty().isNotBlank() }
    val selectedHasKey = viewModel.providerKeys[state.providerId].orEmpty().isNotBlank()

    ModalBottomSheet(
        onDismissRequest = viewModel::dismissSend,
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
                .padding(start = 22.dp, end = 22.dp, bottom = 18.dp)
                .navigationBarsPadding(),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.Top,
            ) {
                Column(Modifier.weight(1f)) {
                    Text(
                        "SEND TO DEBRID",
                        color = Accent,
                        fontFamily = DmSans,
                        fontWeight = FontWeight.Bold,
                        fontSize = 9.5.sp,
                        letterSpacing = 1.4.sp,
                    )
                    Spacer(Modifier.height(5.dp))
                    Text(
                        "Choose provider",
                        style = MaterialTheme.typography.titleLarge,
                        color = TextMain,
                    )
                }
                IconButton(onClick = viewModel::dismissSend, enabled = !state.submitting) {
                    Icon(Icons.Rounded.Close, contentDescription = "Close", tint = TextMuted)
                }
            }
            Spacer(Modifier.height(12.dp))
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(12.dp))
                    .background(Color.Black.copy(alpha = 0.18f))
                    .border(1.dp, LineSoft, RoundedCornerShape(12.dp))
                    .padding(14.dp),
            ) {
                Column(Modifier.weight(1f)) {
                    Text("Title", color = TextDim, fontFamily = DmSans, fontSize = 10.5.sp)
                    Spacer(Modifier.height(3.dp))
                    Text(
                        state.target.title.ifBlank { "Untitled transfer" },
                        color = TextMain,
                        fontFamily = DmSans,
                        fontWeight = FontWeight.SemiBold,
                        fontSize = 13.sp,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                Spacer(Modifier.width(14.dp))
                Column {
                    Text("Source", color = TextDim, fontFamily = DmSans, fontSize = 10.5.sp)
                    Spacer(Modifier.height(3.dp))
                    Text(
                        if (state.target.magnet.isNotBlank()) "Magnet link" else "Torrent URL",
                        color = TextMuted,
                        fontFamily = DmSans,
                        fontSize = 11.5.sp,
                    )
                }
            }
            Spacer(Modifier.height(18.dp))
            FieldLabel("Provider")
            Spacer(Modifier.height(8.dp))
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                DebridProviders.forEach { provider ->
                    val selected = state.providerId == provider.id
                    val hasKey = viewModel.providerKeys[provider.id].orEmpty().isNotBlank()
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(12.dp))
                            .background(if (selected) Accent.copy(alpha = 0.08f) else Color.White.copy(alpha = 0.02f))
                            .border(
                                1.dp,
                                if (selected) Accent.copy(alpha = 0.35f) else Line,
                                RoundedCornerShape(12.dp),
                            )
                            .clickable(enabled = !state.submitting) { viewModel.selectSendProvider(provider.id) }
                            .padding(horizontal = 12.dp, vertical = 11.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        RadioButton(
                            selected = selected,
                            onClick = { viewModel.selectSendProvider(provider.id) },
                            enabled = !state.submitting,
                            colors = RadioButtonDefaults.colors(
                                selectedColor = Accent,
                                unselectedColor = TextDim,
                            ),
                        )
                        Spacer(Modifier.width(6.dp))
                        Column(Modifier.weight(1f)) {
                            Text(
                                provider.name,
                                color = TextMain,
                                fontFamily = DmSans,
                                fontWeight = FontWeight.SemiBold,
                                fontSize = 13.sp,
                            )
                            Text(
                                if (hasKey) "Key saved on device" else "No key saved",
                                color = if (hasKey) Green else Yellow,
                                fontFamily = DmSans,
                                fontSize = 10.5.sp,
                            )
                        }
                    }
                }
            }
            Spacer(Modifier.height(16.dp))
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.Top,
            ) {
                Checkbox(
                    checked = state.confirmed,
                    onCheckedChange = viewModel::setSendConfirmed,
                    enabled = !state.submitting,
                    colors = CheckboxDefaults.colors(
                        checkedColor = Accent,
                        checkmarkColor = Color(0xFF1A140E),
                        uncheckedColor = TextDim,
                    ),
                )
                Text(
                    "I confirm I have the legal right to access this content and I'm using my own debrid account.",
                    color = TextMuted,
                    fontFamily = DmSans,
                    fontSize = 11.5.sp,
                    lineHeight = 18.sp,
                    modifier = Modifier.padding(top = 10.dp),
                )
            }
            if (state.phase.isNotBlank()) {
                Spacer(Modifier.height(10.dp))
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    CircularProgressIndicator(modifier = Modifier.size(14.dp), strokeWidth = 2.dp, color = Accent)
                    Text(state.phase, color = TextMuted, fontFamily = DmSans, fontSize = 11.5.sp)
                }
            }
            if (state.error.isNotBlank()) {
                Spacer(Modifier.height(10.dp))
                InlineMessage(state.error, ok = false)
            } else if (!selectedHasKey) {
                Spacer(Modifier.height(10.dp))
                Text(
                    "No API key saved for ${providerName(state.providerId)}. Add it in Providers, or choose a configured provider.",
                    color = Yellow,
                    fontFamily = DmSans,
                    fontSize = 11.5.sp,
                    lineHeight = 18.sp,
                )
            }
            if (savedProviders == 0) {
                Spacer(Modifier.height(8.dp))
                Text(
                    "No debrid keys have been saved yet. You can pick a provider now and add its key in Providers.",
                    color = TextDim,
                    fontFamily = DmSans,
                    fontSize = 10.5.sp,
                    lineHeight = 16.sp,
                )
            }
            Spacer(Modifier.height(18.dp))
            FlowRow(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                SecondaryButton(
                    text = "Cancel",
                    onClick = viewModel::dismissSend,
                    enabled = !state.submitting,
                )
                if (!selectedHasKey) {
                    SecondaryButton(
                        text = "Open providers",
                        onClick = {
                            viewModel.dismissSend()
                            viewModel.navigate(Screen.Providers)
                        },
                        enabled = !state.submitting,
                    )
                }
                PrimaryButton(
                    text = "Send to provider",
                    onClick = viewModel::submitSend,
                    enabled = state.confirmed && !state.submitting,
                    loading = state.submitting,
                    icon = Icons.AutoMirrored.Rounded.Send,
                )
            }
            Spacer(Modifier.height(4.dp))
            Text(
                "Your API key is sent directly to ${providerName(state.providerId)} from this device. It is never stored on a CineBridge server.",
                color = TextDim,
                fontFamily = DmSans,
                fontSize = 10.sp,
                lineHeight = 15.sp,
            )
        }
        }
    }
}
