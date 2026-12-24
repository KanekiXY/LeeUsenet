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
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
import androidx.compose.material.icons.rounded.Visibility
import androidx.compose.material.icons.rounded.VisibilityOff
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.cinebridge.app.CineBridgeViewModel
import com.cinebridge.app.data.DebridProviders
import com.cinebridge.app.data.DefaultSourceUrls
import com.cinebridge.app.data.ProviderDef
import com.cinebridge.app.data.providerName
import com.cinebridge.app.ui.CinePanel
import com.cinebridge.app.ui.CineTextField
import com.cinebridge.app.ui.FieldLabel
import com.cinebridge.app.ui.GhostButton
import com.cinebridge.app.ui.InlineMessage
import com.cinebridge.app.ui.KeyBadge
import com.cinebridge.app.ui.PrimaryButton
import com.cinebridge.app.ui.SecondaryButton
import com.cinebridge.app.ui.SecurityNote
import com.cinebridge.app.ui.SectionHeading
import com.cinebridge.app.ui.openUrl
import com.cinebridge.app.ui.theme.Accent
import com.cinebridge.app.ui.theme.DmSans
import com.cinebridge.app.ui.theme.LineSoft
import com.cinebridge.app.ui.theme.TextDim
import com.cinebridge.app.ui.theme.TextMain
import com.cinebridge.app.ui.theme.TextMuted

@Composable
fun ProvidersScreen(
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
                    SectionHeading(
                        title = "Debrid providers",
                        subtitle = "Add your own API keys. Keys are sealed with Android Keystore on this device and are only sent directly to the provider you choose.",
                    )
                    Spacer(Modifier.height(16.dp))
                    SecurityNote(
                        title = "Security note",
                        body = "CineBridge has no accounts or backend database. Your keys live in encrypted app storage and requests go straight from this device to the debrid provider. Use a device lock screen and keep your keys private.",
                    )
                    Spacer(Modifier.height(18.dp))
                    ProviderGrid(viewModel)
                }
            }
        }

        item {
            CinePanel(modifier = Modifier.fillMaxWidth()) {
                Column {
                    SectionHeading(
                        title = "Search sources",
                        subtitle = "Public JSON/addon indexes are enabled by default and can be toggled or customized individually. Add Prowlarr, Jackett, or Torznab for extra trackers (such as 1337x or EXT.to).",
                    )
                    Spacer(Modifier.height(16.dp))
                    SearchSourceForm(viewModel)
                }
            }
        }

        item {
            ManualTransferForm(viewModel)
        }

        item {
            Text(
                "You are responsible for complying with applicable laws and the terms of the services you use. CineBridge is a search and automation interface for sources and debrid providers you configure; it does not grant rights to content.",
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
private fun ProviderGrid(viewModel: CineBridgeViewModel) {
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val columns = if (maxWidth >= 720.dp) 2 else 1
        Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
            DebridProviders.chunked(columns).forEach { rowProviders ->
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(14.dp),
                    verticalAlignment = Alignment.Top,
                ) {
                    rowProviders.forEach { provider ->
                        ProviderCard(
                            viewModel = viewModel,
                            provider = provider,
                            modifier = Modifier.weight(1f),
                        )
                    }
                    repeat(columns - rowProviders.size) {
                        Spacer(Modifier.weight(1f))
                    }
                }
            }
        }
    }
}

@Composable
private fun ProviderCard(
    viewModel: CineBridgeViewModel,
    provider: ProviderDef,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    var visible by rememberSaveable(provider.id) { mutableStateOf(false) }
    val draft = viewModel.providerDrafts[provider.id].orEmpty()
    val saved = viewModel.providerKeys[provider.id].orEmpty().isNotBlank()
    val validation = viewModel.validationStates[provider.id]

    Column(
        modifier = modifier
            .clip(RoundedCornerShape(16.dp))
            .background(Color.Black.copy(alpha = 0.18f))
            .border(1.dp, LineSoft, RoundedCornerShape(16.dp))
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.Top,
        ) {
            Column(Modifier.weight(1f)) {
                Text(
                    provider.name,
                    color = TextMain,
                    fontFamily = DmSans,
                    fontWeight = FontWeight.Bold,
                    fontSize = 15.sp,
                )
                Text(
                    provider.id.uppercase(),
                    color = TextDim,
                    fontFamily = DmSans,
                    fontWeight = FontWeight.Medium,
                    fontSize = 9.sp,
                    letterSpacing = 1.sp,
                )
            }
            KeyBadge(saved)
        }
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            modifier = Modifier.clickable { openUrl(context, provider.keyUrl) },
        ) {
            Text(
                provider.keyHelp,
                color = TextDim,
                fontFamily = DmSans,
                fontSize = 10.5.sp,
                lineHeight = 15.sp,
                modifier = Modifier.weight(1f, fill = false),
            )
            Icon(
                Icons.AutoMirrored.Rounded.OpenInNew,
                contentDescription = "Open provider site",
                tint = Accent.copy(alpha = 0.75f),
                modifier = Modifier.size(13.dp),
            )
        }
        FieldLabel(provider.keyLabel)
        Row(verticalAlignment = Alignment.CenterVertically) {
            CineTextField(
                value = draft,
                onValueChange = { viewModel.setProviderDraft(provider.id, it) },
                modifier = Modifier.weight(1f),
                placeholder = "Paste your API key",
                singleLine = true,
                visualTransformation = if (visible) VisualTransformation.None else PasswordVisualTransformation(),
                keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(
                    keyboardType = KeyboardType.Password,
                ),
                trailingIcon = {
                    IconButton(onClick = { visible = !visible }) {
                        Icon(
                            if (visible) Icons.Rounded.VisibilityOff else Icons.Rounded.Visibility,
                            contentDescription = if (visible) "Hide key" else "Show key",
                            tint = TextDim,
                            modifier = Modifier.size(18.dp),
                        )
                    }
                },
            )
        }
        FlowRow(
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            PrimaryButton(
                text = "Save",
                onClick = { viewModel.saveProviderKey(provider.id) },
                compact = true,
            )
            SecondaryButton(
                text = if (validation?.busy == true) "Validating…" else "Validate",
                onClick = { viewModel.validateProvider(provider.id) },
                enabled = validation?.busy != true,
                compact = true,
            )
            GhostButton(
                text = "Remove",
                onClick = { viewModel.removeProviderKey(provider.id) },
                enabled = saved,
                danger = true,
                compact = true,
            )
        }
        if (validation != null && validation.message.isNotBlank()) {
            InlineMessage(validation.message, validation.ok)
        }
    }
}

@Composable
private fun PublicSourceRow(
    label: String,
    description: String,
    value: String,
    defaultUrl: String,
    onValueChange: (String) -> Unit,
) {
    val enabled = value.isNotBlank()
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .background(Color.Black.copy(alpha = 0.16f))
            .border(1.dp, LineSoft, RoundedCornerShape(12.dp))
            .padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f).padding(end = 10.dp)) {
                Text(
                    label,
                    color = TextMain,
                    fontFamily = DmSans,
                    fontWeight = FontWeight.SemiBold,
                    fontSize = 13.sp,
                )
                Text(
                    description,
                    color = TextDim,
                    fontFamily = DmSans,
                    fontSize = 10.5.sp,
                    lineHeight = 15.sp,
                )
            }
            Switch(
                checked = enabled,
                onCheckedChange = { checked ->
                    onValueChange(if (checked) defaultUrl else "")
                },
                colors = SwitchDefaults.colors(
                    checkedThumbColor = Color(0xFF1A140E),
                    checkedTrackColor = Accent,
                ),
            )
        }
        if (enabled) {
            CineTextField(
                value = value,
                onValueChange = onValueChange,
                modifier = Modifier.fillMaxWidth(),
                placeholder = defaultUrl,
                keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(keyboardType = KeyboardType.Uri),
            )
        }
    }
}

@Composable
private fun SearchSourceForm(viewModel: CineBridgeViewModel) {
    val draft = viewModel.sourceDraft
    var showProwlarrKey by rememberSaveable { mutableStateOf(false) }
    var showJackettKey by rememberSaveable { mutableStateOf(false) }
    var showTorznab by rememberSaveable { mutableStateOf(false) }

    Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
        FieldLabel("PUBLIC SOURCES (NO API KEY REQUIRED)")
        PublicSourceRow(
            label = "Torrentio",
            description = "Movies & series via Stremio addon streams (IMDb/Cinemeta resolved)",
            value = draft.torrentioUrl,
            defaultUrl = DefaultSourceUrls.TORRENTIO,
            onValueChange = viewModel::setTorrentioUrl,
        )
        PublicSourceRow(
            label = "EZTV",
            description = "Public TV series & episode releases via IMDb ID",
            value = draft.eztvUrl,
            defaultUrl = DefaultSourceUrls.EZTV,
            onValueChange = viewModel::setEztvUrl,
        )
        PublicSourceRow(
            label = "Internet Archive",
            description = "Public-domain & Creative Commons feature films and classic TV",
            value = draft.internetArchiveUrl,
            defaultUrl = DefaultSourceUrls.INTERNET_ARCHIVE,
            onValueChange = viewModel::setInternetArchiveUrl,
        )
        PublicSourceRow(
            label = "Torrents-CSV",
            description = "Open-source public torrent search JSON index",
            value = draft.torrentsCsvUrl,
            defaultUrl = DefaultSourceUrls.TORRENTS_CSV,
            onValueChange = viewModel::setTorrentsCsvUrl,
        )
        PublicSourceRow(
            label = "Knaben",
            description = "Public meta-search JSON API with category filtering",
            value = draft.knabenUrl,
            defaultUrl = DefaultSourceUrls.KNABEN,
            onValueChange = viewModel::setKnabenUrl,
        )
        PublicSourceRow(
            label = "APIBay",
            description = "Public JSON index with seeders, IMDb IDs, and UHD categories",
            value = draft.apibayUrl,
            defaultUrl = DefaultSourceUrls.APIBAY,
            onValueChange = viewModel::setApibayUrl,
        )
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            GhostButton("Restore public defaults", { viewModel.resetPublicSourceDefaults() }, compact = true)
        }

        Box(Modifier.fillMaxWidth().height(1.dp).background(LineSoft))

        FieldLabel("PROWLARR")
        CineTextField(
            value = draft.prowlarrUrl,
            onValueChange = viewModel::setProwlarrUrl,
            modifier = Modifier.fillMaxWidth(),
            placeholder = "http://192.168.1.10:9696",
            keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(keyboardType = KeyboardType.Uri),
        )
        SecretField(
            value = draft.prowlarrKey,
            onValueChange = viewModel::setProwlarrKey,
            placeholder = "Prowlarr API key",
            visible = showProwlarrKey,
            onToggle = { showProwlarrKey = !showProwlarrKey },
        )

        Box(Modifier.fillMaxWidth().height(1.dp).background(LineSoft))

        FieldLabel("JACKETT")
        CineTextField(
            value = draft.jackettUrl,
            onValueChange = viewModel::setJackettUrl,
            modifier = Modifier.fillMaxWidth(),
            placeholder = "http://192.168.1.10:9117",
            keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(keyboardType = KeyboardType.Uri),
        )
        SecretField(
            value = draft.jackettKey,
            onValueChange = viewModel::setJackettKey,
            placeholder = "Jackett API key",
            visible = showJackettKey,
            onToggle = { showJackettKey = !showJackettKey },
        )

        Box(Modifier.fillMaxWidth().height(1.dp).background(LineSoft))

        FieldLabel("DIRECT TORZNAB ENDPOINTS (ADVANCED)")
        CineTextField(
            value = draft.torznab,
            onValueChange = viewModel::setTorznab,
            modifier = Modifier.fillMaxWidth(),
            placeholder = "name|https://indexer.example/api|apikey;name2|https://other.example/torznab|apikey2",
            singleLine = false,
            minLines = 3,
            visualTransformation = if (showTorznab) VisualTransformation.None else PasswordVisualTransformation(),
            trailingIcon = {
                IconButton(onClick = { showTorznab = !showTorznab }) {
                    Icon(
                        if (showTorznab) Icons.Rounded.VisibilityOff else Icons.Rounded.Visibility,
                        contentDescription = if (showTorznab) "Hide endpoints" else "Show endpoints",
                        tint = TextDim,
                        modifier = Modifier.size(18.dp),
                    )
                }
            },
        )
        Text(
            "One endpoint per line or separated by semicolons. Format: name|url|apikey. Cloudflare-protected sites (like 1337x or EXT.to) can be added through your own Prowlarr or Jackett instance.",
            color = TextDim,
            fontFamily = DmSans,
            fontSize = 10.sp,
            lineHeight = 15.sp,
        )
        FlowRow(
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            PrimaryButton("Save sources", viewModel::saveSources)
            val configured = viewModel.sourceStatuses()
            Text(
                "${configured.count { it.second }} of ${configured.size} sources enabled",
                color = TextMuted,
                fontFamily = DmSans,
                fontSize = 10.5.sp,
                modifier = Modifier.padding(top = 14.dp),
            )
        }
    }
}

@Composable
private fun SecretField(
    value: String,
    onValueChange: (String) -> Unit,
    placeholder: String,
    visible: Boolean,
    onToggle: () -> Unit,
) {
    CineTextField(
        value = value,
        onValueChange = onValueChange,
        modifier = Modifier.fillMaxWidth(),
        placeholder = placeholder,
        visualTransformation = if (visible) VisualTransformation.None else PasswordVisualTransformation(),
        keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(
            keyboardType = KeyboardType.Password,
        ),
        trailingIcon = {
            IconButton(onClick = onToggle) {
                Icon(
                    if (visible) Icons.Rounded.VisibilityOff else Icons.Rounded.Visibility,
                    contentDescription = if (visible) "Hide key" else "Show key",
                    tint = TextDim,
                    modifier = Modifier.size(18.dp),
                )
            }
        },
    )
}

@Composable
private fun ManualTransferForm(viewModel: CineBridgeViewModel) {
    var magnet by rememberSaveable { mutableStateOf("") }
    var title by rememberSaveable { mutableStateOf("") }

    CinePanel(modifier = Modifier.fillMaxWidth()) {
        Column {
            SectionHeading(
                title = "Manual magnet / torrent",
                subtitle = "Paste a magnet link or a .torrent URL directly. Useful when you already have a link.",
            )
            Spacer(Modifier.height(16.dp))
            FieldLabel("MAGNET LINK OR .TORRENT URL")
            CineTextField(
                value = magnet,
                onValueChange = { magnet = it },
                modifier = Modifier.fillMaxWidth(),
                placeholder = "magnet:?xt=urn:btih:…  or  https://…",
                keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(
                    keyboardType = KeyboardType.Uri,
                ),
            )
            Spacer(Modifier.height(12.dp))
            FieldLabel("TITLE (OPTIONAL)")
            CineTextField(
                value = title,
                onValueChange = { title = it },
                modifier = Modifier.fillMaxWidth(),
                placeholder = "My torrent",
            )
            Spacer(Modifier.height(14.dp))
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                PrimaryButton(
                    text = "Send to debrid",
                    onClick = { viewModel.openSendManual(title.trim().ifBlank { "Manual transfer" }, magnet) },
                )
                if (magnet.isNotBlank() || title.isNotBlank()) {
                    GhostButton(
                        text = "Clear",
                        onClick = {
                            magnet = ""
                            title = ""
                        },
                    )
                }
            }
        }
    }
}
