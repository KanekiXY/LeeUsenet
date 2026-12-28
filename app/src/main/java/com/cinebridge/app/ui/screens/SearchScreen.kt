package com.cinebridge.app.ui.screens

import androidx.compose.animation.core.animateFloat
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
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.CloudOff
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.SearchOff
import androidx.compose.material.icons.rounded.WarningAmber
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.cinebridge.app.CineBridgeViewModel
import com.cinebridge.app.data.Category
import com.cinebridge.app.data.Format
import com.cinebridge.app.data.Screen
import com.cinebridge.app.data.SearchData
import com.cinebridge.app.data.SearchPhase
import com.cinebridge.app.data.SearchResult
import com.cinebridge.app.data.SearchSort
import com.cinebridge.app.data.SourceStatus
import com.cinebridge.app.ui.Badge
import com.cinebridge.app.ui.CategoryBadge
import com.cinebridge.app.ui.CinePanel
import com.cinebridge.app.ui.EmptyState
import com.cinebridge.app.ui.PrimaryButton
import com.cinebridge.app.ui.SearchBatchBar
import com.cinebridge.app.ui.SearchResultSelect
import com.cinebridge.app.ui.SecondaryButton
import com.cinebridge.app.ui.SourceStatusChip
import com.cinebridge.app.ui.theme.Accent
import com.cinebridge.app.ui.theme.Accent2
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
fun SearchScreen(
    viewModel: CineBridgeViewModel,
    contentPadding: androidx.compose.foundation.layout.PaddingValues,
    header: (@Composable () -> Unit)? = null,
) {
    val state = viewModel.searchState
    val data = state.data
    val isLoading = state.phase == SearchPhase.Loading
    val visible = remember(data, state.filterSource, state.filterQuality, state.sortBy) {
        data?.let { viewModel.visibleResults(it) }.orEmpty()
    }

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = contentPadding,
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        header?.let { headerContent -> item { headerContent() } }
        item { SearchHero(viewModel, isLoading) }

        if (isLoading) {
            item { LoadingProgressCard(viewModel, data) }
            if (data != null && data.sources.isNotEmpty()) {
                item { SourceChipsRow(data.sources) }
            }
            if (visible.isEmpty()) {
                items(3) { SkeletonCard() }
            } else {
                item { ResultsHeader(viewModel) }
                item { SearchBatchBar(viewModel) }
                items(visible.size, key = { index -> visible[index].id + index }) { index ->
                    ResultCard(viewModel, visible[index])
                }
            }
        } else {
            item { ResultsHeader(viewModel) }
            if (state.phase == SearchPhase.Success && data != null) {
                if (data.sources.isNotEmpty()) {
                    item { SourceChipsRow(data.sources) }
                }
                val failedSources = data.sources.filter { it.configured && !it.ok && !it.pending }
                if (failedSources.isNotEmpty() && data.results.isNotEmpty()) {
                    item { PartialFailureBanner(failedSources, onRetry = { viewModel.retrySearch() }) }
                }
                if (data.results.isEmpty()) {
                    item { EmptyResults(viewModel, data) }
                } else {
                    item { ResultFiltersBar(viewModel, data) }
                    item { SearchBatchBar(viewModel) }
                    if (visible.isEmpty()) {
                        item { FilteredOutEmpty(onReset = { viewModel.resetResultFilters() }) }
                    } else {
                        items(visible.size, key = { index -> visible[index].id + index }) { index ->
                            ResultCard(viewModel, visible[index])
                        }
                    }
                }
            }
            if (state.phase == SearchPhase.Error) {
                item { SearchError(viewModel) }
            }
            if (state.phase == SearchPhase.Idle) {
                item { IdleState(viewModel) }
            }
        }

        item {
            Text(
                "CineBridge does not host torrent content. Transfers are sent to the debrid service you choose, using your own account.",
                color = TextDim,
                fontFamily = DmSans,
                fontSize = 10.5.sp,
                lineHeight = 16.sp,
                modifier = Modifier.padding(top = 4.dp, bottom = 6.dp),
            )
        }
    }
}

@Composable
private fun LoadingProgressCard(viewModel: CineBridgeViewModel, data: SearchData?) {
    val total = data?.totalSources ?: 0
    val done = data?.completedSources ?: 0
    val statusText = when {
        data == null || total == 0 -> "Searching for “${viewModel.searchQuery.trim()}”…"
        data.results.isNotEmpty() ->
            "Showing ${Format.plural(data.results.size, "result")} so far · $done of $total sources finished"
        else -> "Searching $total sources ($done finished)…"
    }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(Color.White.copy(alpha = 0.03f))
            .border(1.dp, LineSoft, RoundedCornerShape(14.dp))
            .padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Row(
                modifier = Modifier.weight(1f),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                CircularProgressIndicator(
                    modifier = Modifier.size(16.dp),
                    strokeWidth = 2.dp,
                    color = Accent,
                )
                Text(
                    statusText,
                    color = TextMuted,
                    fontFamily = DmSans,
                    fontSize = 12.5.sp,
                )
            }
            Spacer(Modifier.width(10.dp))
            SecondaryButton(
                text = "Cancel",
                onClick = { viewModel.cancelSearch() },
                compact = true,
            )
        }
        if (total > 0) {
            LinearProgressIndicator(
                progress = { (done.toFloat() / total.toFloat()).coerceIn(0.05f, 1f) },
                modifier = Modifier.fillMaxWidth().height(3.dp).clip(CircleShape),
                color = Accent,
                trackColor = Color.White.copy(alpha = 0.08f),
            )
        } else {
            LinearProgressIndicator(
                modifier = Modifier.fillMaxWidth().height(3.dp).clip(CircleShape),
                color = Accent,
                trackColor = Color.White.copy(alpha = 0.08f),
            )
        }
    }
}

@Composable
private fun SourceChipsRow(sources: List<SourceStatus>) {
    FlowRow(
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        sources.forEach { status -> SourceStatusChip(status) }
    }
}

@Composable
private fun PartialFailureBanner(failed: List<SourceStatus>, onRetry: () -> Unit) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .background(Yellow.copy(alpha = 0.07f))
            .border(1.dp, Yellow.copy(alpha = 0.25f), RoundedCornerShape(12.dp))
            .padding(12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Icon(
            Icons.Rounded.WarningAmber,
            contentDescription = null,
            tint = Yellow,
            modifier = Modifier.size(18.dp),
        )
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(
                "Partial results (${failed.size} ${if (failed.size == 1) "source" else "sources"} unavailable)",
                color = Yellow,
                fontFamily = DmSans,
                fontWeight = FontWeight.SemiBold,
                fontSize = 12.sp,
            )
            failed.forEach { src ->
                Text(
                    "${src.name}: ${src.error.ifBlank { "unavailable" }}",
                    color = TextMuted,
                    fontFamily = DmSans,
                    fontSize = 11.sp,
                    lineHeight = 15.sp,
                )
            }
        }
        SecondaryButton(
            text = "Retry",
            onClick = onRetry,
            icon = Icons.Rounded.Refresh,
            compact = true,
        )
    }
}

@Composable
private fun ResultFiltersBar(viewModel: CineBridgeViewModel, data: SearchData) {
    val state = viewModel.searchState
    val sources = remember(data.results) {
        data.results.map { it.source }.distinct().sorted()
    }
    val qualities = remember(data.results) {
        val order = listOf("2160p", "1440p", "1080p", "720p", "480p")
        data.results.map { it.quality.lowercase() }
            .filter { it.isNotBlank() }
            .distinct()
            .sortedBy { q -> order.indexOf(q).let { if (it < 0) 99 else it } }
    }

    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        LazyRow(
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            SearchSort.entries.forEach { sort ->
                item(key = "sort_${sort.name}") {
                    FilterChipPill(
                        label = "Sort: ${sort.label}",
                        selected = state.sortBy == sort,
                        onClick = { viewModel.setResultSort(sort) },
                    )
                }
            }
        }
        if (qualities.size > 1 || sources.size > 1) {
            LazyRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                if (state.filterSource.isNotBlank() || state.filterQuality.isNotBlank()) {
                    item(key = "reset") {
                        FilterChipPill(
                            label = "Reset filters",
                            selected = false,
                            accent = Yellow,
                            onClick = { viewModel.resetResultFilters() },
                        )
                    }
                }
                qualities.forEach { q ->
                    item(key = "q_$q") {
                        FilterChipPill(
                            label = q.uppercase(),
                            selected = state.filterQuality.equals(q, ignoreCase = true),
                            onClick = { viewModel.setResultQualityFilter(q) },
                        )
                    }
                }
                sources.forEach { src ->
                    item(key = "s_$src") {
                        FilterChipPill(
                            label = src,
                            selected = state.filterSource.equals(src, ignoreCase = true),
                            onClick = { viewModel.setResultSourceFilter(src) },
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun FilterChipPill(
    label: String,
    selected: Boolean,
    onClick: () -> Unit,
    accent: Color = Accent,
) {
    Box(
        modifier = Modifier
            .clip(CircleShape)
            .background(if (selected) accent.copy(alpha = 0.16f) else Color.White.copy(alpha = 0.03f))
            .border(
                1.dp,
                if (selected) accent.copy(alpha = 0.45f) else LineSoft,
                CircleShape,
            )
            .clickable(onClick = onClick)
            .padding(horizontal = 11.dp, vertical = 6.dp),
    ) {
        Text(
            label,
            color = if (selected) Accent2 else TextMuted,
            fontFamily = DmSans,
            fontWeight = FontWeight.Medium,
            fontSize = 11.sp,
            maxLines = 1,
        )
    }
}

@Composable
private fun SearchHero(viewModel: CineBridgeViewModel, isLoading: Boolean) {
    CinePanel(
        modifier = Modifier.fillMaxWidth(),
        contentPadding = androidx.compose.foundation.layout.PaddingValues(0.dp),
    ) {
        BoxWithConstraints {
            val heroPadding = if (maxWidth > 700.dp) 26.dp else 18.dp
            Column(Modifier.padding(heroPadding)) {
                Text(
                    "REAL TORRENT DISCOVERY + YOUR DEBRID ACCOUNT",
                    color = TextMuted,
                    fontFamily = DmSans,
                    fontWeight = FontWeight.Medium,
                    fontSize = 10.5.sp,
                    letterSpacing = 0.8.sp,
                )
                Spacer(Modifier.height(10.dp))
                Text(
                    buildAnnotatedTitle(),
                    style = MaterialTheme.typography.displaySmall,
                    color = TextMain,
                    lineHeight = 34.sp,
                )
                Spacer(Modifier.height(10.dp))
                Text(
                    "CineBridge searches Torrentio, EZTV, Internet Archive, Torrents-CSV, Knaben, APIBay, and your Prowlarr/Jackett/Torznab indexers, then hands off to your debrid provider.",
                    color = TextMuted,
                    fontFamily = DmSans,
                    fontSize = 13.sp,
                    lineHeight = 21.sp,
                )
                Spacer(Modifier.height(20.dp))
                SearchBox(viewModel)
                Spacer(Modifier.height(14.dp))
                BoxWithConstraints(Modifier.fillMaxWidth()) {
                    val wideControls = maxWidth > 560.dp
                    if (wideControls) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            CategoryRail(viewModel, Modifier.weight(1f))
                            Spacer(Modifier.width(12.dp))
                            if (isLoading) {
                                SecondaryButton(
                                    text = "Cancel",
                                    onClick = { viewModel.cancelSearch() },
                                    icon = Icons.Rounded.Close,
                                )
                            } else {
                                PrimaryButton(
                                    text = "Search",
                                    onClick = { viewModel.runSearch() },
                                    icon = Icons.Rounded.Search,
                                )
                            }
                        }
                    } else {
                        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                            CategoryRail(viewModel)
                            if (isLoading) {
                                SecondaryButton(
                                    text = "Cancel search",
                                    onClick = { viewModel.cancelSearch() },
                                    icon = Icons.Rounded.Close,
                                    modifier = Modifier.fillMaxWidth(),
                                )
                            } else {
                                PrimaryButton(
                                    text = "Search",
                                    onClick = { viewModel.runSearch() },
                                    icon = Icons.Rounded.Search,
                                    modifier = Modifier.fillMaxWidth(),
                                )
                            }
                        }
                    }
                }
                Spacer(Modifier.height(13.dp))
                Text(
                    "Tip: include a year, season/episode, or quality (e.g. “Dune 2021 2160p” or “Breaking Bad S02E03”), or paste an IMDb ID (tt…).",
                    color = TextDim,
                    fontFamily = DmSans,
                    fontSize = 11.sp,
                    lineHeight = 17.sp,
                )
            }
        }
    }
}

@Composable
private fun SearchBox(viewModel: CineBridgeViewModel) {
    val focusManager = LocalFocusManager.current
    val focusRequester = remember { FocusRequester() }
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(52.dp)
            .clip(RoundedCornerShape(14.dp))
            .background(Color(0xFF0F1318))
            .border(1.dp, Color(0xFF34404D), RoundedCornerShape(14.dp))
            .padding(start = 16.dp, end = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icons.Rounded.Search, contentDescription = null, tint = TextDim, modifier = Modifier.size(20.dp))
        Spacer(Modifier.width(12.dp))
        BasicTextField(
            value = viewModel.searchQuery,
            onValueChange = viewModel::updateSearchQuery,
            modifier = Modifier
                .weight(1f)
                .focusRequester(focusRequester),
            textStyle = TextStyle(
                color = TextMain,
                fontFamily = DmSans,
                fontSize = 15.sp,
            ),
            singleLine = true,
            cursorBrush = SolidColor(Accent),
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
            keyboardActions = KeyboardActions(onSearch = {
                focusManager.clearFocus()
                viewModel.runSearch()
            }),
            decorationBox = { innerTextField ->
                Box(contentAlignment = Alignment.CenterStart) {
                    if (viewModel.searchQuery.isEmpty()) {
                        Text(
                            "Search movies, series, or anime…",
                            color = Color(0xFF6F7B88),
                            fontFamily = DmSans,
                            fontSize = 14.sp,
                        )
                    }
                    innerTextField()
                }
            },
        )
        if (viewModel.searchQuery.isNotEmpty()) {
            Box(
                modifier = Modifier
                    .size(32.dp)
                    .clip(RoundedCornerShape(8.dp))
                    .clickable { viewModel.clearSearchInput() },
                contentAlignment = Alignment.Center,
            ) {
                Icon(Icons.Rounded.Close, contentDescription = "Clear search", tint = TextDim, modifier = Modifier.size(18.dp))
            }
        }
    }
}

@Composable
private fun CategoryRail(viewModel: CineBridgeViewModel, modifier: Modifier = Modifier) {
    FlowRow(
        modifier = modifier,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Category.entries.forEach { category ->
            val selected = viewModel.category == category
            Box(
                modifier = Modifier
                    .clip(CircleShape)
                    .background(
                        if (selected) Accent.copy(alpha = 0.14f) else Color.White.copy(alpha = 0.02f),
                    )
                    .border(
                        1.dp,
                        if (selected) Accent.copy(alpha = 0.35f) else Line,
                        CircleShape,
                    )
                    .clickable { viewModel.updateCategory(category) }
                    .padding(horizontal = 15.dp, vertical = 9.dp),
            ) {
                Text(
                    category.label,
                    color = if (selected) Accent2 else TextMuted,
                    fontFamily = DmSans,
                    fontWeight = FontWeight.SemiBold,
                    fontSize = 12.sp,
                )
            }
        }
    }
}

private fun buildAnnotatedTitle() = buildAnnotatedString {
    append("Search. ")
    withStyle(SpanStyle(color = Accent)) {
        append("Bridge.")
    }
    append(" Download.")
}

@Composable
private fun ResultsHeader(viewModel: CineBridgeViewModel) {
    val state = viewModel.searchState
    val data = state.data
    val visibleCount = data?.let { viewModel.visibleResults(it).size } ?: 0
    val summary = when {
        state.phase == SearchPhase.Loading && data != null && data.results.isNotEmpty() ->
            "${Format.plural(visibleCount, "partial result")} for “${data.query}”"
        state.phase == SearchPhase.Loading -> "Searching…"
        state.phase == SearchPhase.Error -> "Search failed"
        data == null -> "Search a title across your enabled public sources and configured indexers."
        data.results.isEmpty() -> "No results for “${data.query}”"
        visibleCount != data.results.size ->
            "Showing $visibleCount of ${data.results.size} results for “${data.query}”"
        else -> "${Format.plural(data.results.size, "result")} for “${data.query}”"
    }
    val meta = if (data != null && state.phase == SearchPhase.Success) {
        val failed = data.sources.filter { it.configured && !it.ok }.map { it.name }
        listOf(
            if (data.tookMs > 0) "${data.tookMs} ms" else "",
            if (data.cached) "cached" else "",
            if (data.cancelled) "cancelled" else "",
            if (data.partial) {
                if (failed.isNotEmpty()) "partial: ${failed.joinToString(", ")} unavailable" else "partial"
            } else "",
        ).filter { it.isNotBlank() }.joinToString(" · ")
    } else {
        ""
    }
    Row(
        modifier = Modifier.fillMaxWidth().padding(top = 4.dp),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.Top,
    ) {
        Column(Modifier.weight(1f)) {
            Text("Results", style = MaterialTheme.typography.titleLarge, color = TextMain)
            Spacer(Modifier.height(4.dp))
            Text(summary, color = TextMuted, fontFamily = DmSans, fontSize = 12.sp, lineHeight = 18.sp)
        }
        Row(
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (meta.isNotBlank()) {
                Text(meta, color = TextDim, fontFamily = DmSans, fontSize = 10.5.sp)
            }
            if (state.phase == SearchPhase.Success && data != null) {
                SecondaryButton(
                    text = "Refresh",
                    onClick = { viewModel.retrySearch() },
                    icon = Icons.Rounded.Refresh,
                    compact = true,
                )
            }
        }
    }
}

@Composable
private fun ResultCard(viewModel: CineBridgeViewModel, result: SearchResult) {
    BoxWithConstraints(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(Color.White.copy(alpha = 0.025f))
            .border(1.dp, LineSoft, RoundedCornerShape(14.dp))
            .padding(16.dp),
    ) {
        val wide = maxWidth >= 620.dp
        if (wide) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                ResultBody(viewModel, result, onOpenDetails = { viewModel.openDetails(result) }, modifier = Modifier.weight(1f))
                Spacer(Modifier.width(16.dp))
                ResultActions(viewModel, result)
            }
        } else {
            Column {
                ResultBody(viewModel, result, onOpenDetails = { viewModel.openDetails(result) })
                Spacer(Modifier.height(13.dp))
                ResultActions(viewModel, result)
            }
        }
    }
}

@Composable
private fun ResultBody(
    viewModel: CineBridgeViewModel,
    result: SearchResult,
    onOpenDetails: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Column(modifier) {
        FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            CategoryBadge(result.category)
            Badge(
                text = result.source,
                color = Color(0xFFB8C5D3),
                background = Color.White.copy(alpha = 0.05f),
            )
            if (result.quality.isNotBlank()) {
                Badge(
                    text = result.quality.uppercase(),
                    color = Green,
                    background = Green.copy(alpha = 0.10f),
                )
            }
            if (result.format.isNotBlank()) {
                Badge(
                    text = result.format,
                    color = TextMuted,
                    background = Color.White.copy(alpha = 0.05f),
                )
            }
            if (result.year > 0) {
                Badge(
                    text = result.year.toString(),
                    color = TextMuted,
                    background = Color.White.copy(alpha = 0.05f),
                )
            }
            if (result.season > 0 && result.episode > 0) {
                Badge(
                    text = "S%02dE%02d".format(result.season, result.episode),
                    color = Color(0xFF9CC8FF),
                    background = Color(0xFF9CC8FF).copy(alpha = 0.12f),
                )
            } else if (result.season > 0) {
                Badge(
                    text = "Season ${result.season}",
                    color = Color(0xFF9CC8FF),
                    background = Color(0xFF9CC8FF).copy(alpha = 0.12f),
                )
            }
            if (result.magnet.isBlank() && result.torrentUrl.isNotBlank()) {
                Badge(
                    text = ".torrent",
                    color = Accent2,
                    background = Accent.copy(alpha = 0.10f),
                )
            }
        }
        Spacer(Modifier.height(8.dp))
        Row(verticalAlignment = Alignment.Top) {
            SearchResultSelect(viewModel, result)
            Spacer(Modifier.width(8.dp))
            Text(
                result.title,
                color = TextMain,
                fontFamily = DmSans,
                fontWeight = FontWeight.SemiBold,
                fontSize = 14.sp,
                lineHeight = 20.sp,
                maxLines = 3,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f).clickable(onClick = onOpenDetails),
            )
        }
        Spacer(Modifier.height(9.dp))
        FlowRow(
            horizontalArrangement = Arrangement.spacedBy(14.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            MetaValue("Size", Format.bytes(result.sizeBytes), TextDim)
            MetaValue("S", result.seeders?.toString() ?: "—", Green)
            MetaValue("L", result.leechers?.toString() ?: "—", Color(0xFFF0A6A0))
            val age = Format.isoRelative(result.publishedAt)
            if (age.isNotBlank()) MetaValue("Age", age, TextDim)
        }
    }
}

@Composable
private fun MetaValue(label: String, value: String, color: Color) {
    Row(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(label, color = TextMuted, fontFamily = DmSans, fontWeight = FontWeight.SemiBold, fontSize = 10.5.sp)
        Text(value, color = color, fontFamily = DmSans, fontSize = 10.5.sp, maxLines = 1)
    }
}

@Composable
private fun ResultActions(viewModel: CineBridgeViewModel, result: SearchResult) {
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        SecondaryButton(
            text = "Details",
            onClick = { viewModel.openDetails(result) },
            compact = true,
        )
        PrimaryButton(
            text = "Send to debrid",
            onClick = { viewModel.openSendForResult(result) },
            compact = true,
        )
    }
}

@Composable
private fun SkeletonCard() {
    val alpha = rememberInfiniteAlpha()
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(Color.White.copy(alpha = 0.025f))
            .border(1.dp, LineSoft, RoundedCornerShape(14.dp))
            .padding(16.dp)
            .alpha(alpha),
    ) {
        SkeletonLine(fraction = 0.35f, height = 18.dp)
        Spacer(Modifier.height(12.dp))
        SkeletonLine(fraction = 0.85f, height = 14.dp)
        Spacer(Modifier.height(8.dp))
        SkeletonLine(fraction = 0.55f, height = 12.dp)
    }
}

@Composable
private fun SkeletonLine(fraction: Float, height: androidx.compose.ui.unit.Dp) {
    Box(
        Modifier
            .fillMaxWidth(fraction)
            .height(height)
            .clip(RoundedCornerShape(6.dp))
            .background(Color.White.copy(alpha = 0.06f)),
    )
}

@Composable
private fun rememberInfiniteAlpha(): Float {
    val transition = androidx.compose.animation.core.rememberInfiniteTransition(label = "skeleton")
    val alpha by transition.animateFloat(
        initialValue = 0.45f,
        targetValue = 0.9f,
        animationSpec = androidx.compose.animation.core.infiniteRepeatable(
            animation = androidx.compose.animation.core.tween(900),
            repeatMode = androidx.compose.animation.core.RepeatMode.Reverse,
        ),
        label = "skeletonAlpha",
    )
    return alpha
}

@Composable
private fun IdleState(viewModel: CineBridgeViewModel) {
    EmptyState(
        icon = Icons.Rounded.Search,
        title = "Ready when you are",
        text = "Results come from real configured sources: Torrentio, EZTV, Internet Archive, Torrents-CSV, Knaben, APIBay, plus Prowlarr, Jackett, or Torznab. No fake catalog.",
        modifier = Modifier.fillMaxWidth(),
        actions = {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                SecondaryButton("Configure providers", { viewModel.navigate(Screen.Providers) })
                SecondaryButton("Open status", { viewModel.navigate(Screen.Status) })
            }
        },
    )
}

@Composable
private fun FilteredOutEmpty(onReset: () -> Unit) {
    EmptyState(
        icon = Icons.Rounded.SearchOff,
        title = "No results match active filters",
        text = "Try resetting your source or quality filter to see all results returned for this search.",
        modifier = Modifier.fillMaxWidth(),
        actions = {
            SecondaryButton("Reset filters", onReset)
        },
    )
}

@Composable
private fun EmptyResults(viewModel: CineBridgeViewModel, data: SearchData) {
    val sources = data.sources
    val configured = sources.filter { it.configured }
    val succeeded = configured.filter { it.ok }
    val failed = configured.filter { !it.ok }

    val failureSummary = failed.joinToString("\n") { src ->
        "• ${src.name}: ${src.error.ifBlank { "request failed" }}"
    }

    EmptyState(
        icon = if (failed.isNotEmpty() && succeeded.isEmpty()) Icons.Rounded.CloudOff else Icons.Rounded.SearchOff,
        title = when {
            configured.isEmpty() -> "No search sources enabled"
            data.cancelled -> "Search cancelled"
            succeeded.isEmpty() && failed.isNotEmpty() -> "All search sources failed"
            failed.isNotEmpty() -> "No results from reachable sources"
            else -> "No matches found"
        },
        text = when {
            configured.isEmpty() ->
                "Enable at least one public source or configure Prowlarr, Jackett, or Torznab in Providers."
            data.cancelled ->
                "You cancelled the search before any results arrived."
            succeeded.isEmpty() && failed.isNotEmpty() ->
                "None of the ${failed.size} enabled sources could complete the search:\n$failureSummary"
            failed.isNotEmpty() ->
                "${succeeded.joinToString(", ") { it.name }} returned 0 results, while ${failed.size} ${if (failed.size == 1) "source" else "sources"} failed:\n$failureSummary"
            else ->
                "All ${succeeded.size} sources responded with 0 matches. Try a broader title, remove the year/quality filter, or switch categories."
        },
        modifier = Modifier.fillMaxWidth(),
        actions = {
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                when {
                    configured.isEmpty() -> {
                        SecondaryButton("Open providers", { viewModel.navigate(Screen.Providers) })
                        SecondaryButton("Open status", { viewModel.navigate(Screen.Status) })
                    }
                    failed.isNotEmpty() || data.cancelled -> {
                        PrimaryButton("Retry search", { viewModel.retrySearch() }, icon = Icons.Rounded.Refresh, compact = true)
                        SecondaryButton("Check status", { viewModel.navigate(Screen.Status) }, compact = true)
                        SecondaryButton("Clear", { viewModel.clearSearchInput() }, compact = true)
                    }
                    else -> {
                        SecondaryButton("Retry search", { viewModel.retrySearch() }, compact = true)
                        SecondaryButton("Clear search", { viewModel.clearSearchInput() }, compact = true)
                    }
                }
            }
        },
    )
}

@Composable
private fun SearchError(viewModel: CineBridgeViewModel) {
    EmptyState(
        icon = Icons.Rounded.CloudOff,
        title = if (viewModel.isOnline) "Couldn't complete the search" else "You're offline",
        text = if (viewModel.isOnline) {
            viewModel.searchState.error.ifBlank { "Check your sources and try again." }
        } else {
            "Reconnect to the internet to search the sources configured on this device."
        },
        modifier = Modifier.fillMaxWidth(),
        actions = {
            SecondaryButton("Try again", { viewModel.retrySearch() }, icon = Icons.Rounded.Refresh)
        },
    )
}
