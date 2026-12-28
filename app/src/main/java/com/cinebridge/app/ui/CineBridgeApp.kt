package com.cinebridge.app.ui

import android.Manifest
import android.os.Build
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Sensors
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarDefaults
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.cinebridge.app.CineBridgeViewModel
import com.cinebridge.app.data.Notifications
import com.cinebridge.app.data.Screen
import com.cinebridge.app.ui.screens.DownloadsScreen
import com.cinebridge.app.ui.screens.ProvidersScreen
import com.cinebridge.app.ui.screens.SearchScreen
import com.cinebridge.app.ui.screens.StatusScreen
import com.cinebridge.app.ui.theme.Accent
import com.cinebridge.app.ui.theme.Accent2
import com.cinebridge.app.ui.theme.Bg
import com.cinebridge.app.ui.theme.BgElev
import com.cinebridge.app.ui.theme.Blue
import com.cinebridge.app.ui.theme.DmSans
import com.cinebridge.app.ui.theme.Green
import com.cinebridge.app.ui.theme.Line
import com.cinebridge.app.ui.theme.LineSoft
import com.cinebridge.app.ui.theme.SpaceGrotesk
import com.cinebridge.app.ui.theme.TextDim
import com.cinebridge.app.ui.theme.TextMain
import com.cinebridge.app.ui.theme.TextMuted
import kotlinx.coroutines.flow.collect

private data class NavDestination(
    val screen: Screen,
    val icon: ImageVector,
)

private val NavDestinations = listOf(
    NavDestination(Screen.Search, Icons.Rounded.Search),
    NavDestination(Screen.Downloads, Icons.Rounded.Download),
    NavDestination(Screen.Providers, Icons.Rounded.Tune),
    NavDestination(Screen.Status, Icons.Rounded.Sensors),
)

@Composable
fun CineBridgeApp(viewModel: CineBridgeViewModel) {
    val snackbarHostState = remember { SnackbarHostState() }
    val context = LocalContext.current
    val notificationPermission = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { }
    var askedForNotifications by rememberSaveable { mutableStateOf(false) }

    LaunchedEffect(Unit) {
        viewModel.events.collect { message ->
            snackbarHostState.showSnackbar(message)
        }
    }
    LaunchedEffect(viewModel.activeTransferCount) {
        if (
            !askedForNotifications &&
            viewModel.activeTransferCount > 0 &&
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            !Notifications.permissionGranted(context)
        ) {
            askedForNotifications = true
            notificationPermission.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
    }

    BackHandler(
        enabled = viewModel.sendDialog != null || viewModel.detailsResult != null || viewModel.screen != Screen.Search,
    ) {
        viewModel.handleBack()
    }

    Box(Modifier.fillMaxSize().background(Bg)) {
        BackgroundAtmosphere()
        BatchZipSaveHost(viewModel)
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val wide = maxWidth >= 900.dp
            if (wide) {
                Row(Modifier.fillMaxSize().statusBarsPadding()) {
                    Sidebar(
                        viewModel = viewModel,
                        modifier = Modifier.width(260.dp).fillMaxHeight(),
                    )
                    Column(
                        modifier = Modifier
                            .weight(1f)
                            .fillMaxHeight()
                            .navigationBarsPadding(),
                    ) {
                        TopBar(viewModel = viewModel, wide = true, modifier = Modifier.padding(horizontal = 28.dp, vertical = 20.dp))
                        ScreenHost(
                            viewModel = viewModel,
                            modifier = Modifier.weight(1f),
                            contentPadding = androidx.compose.foundation.layout.PaddingValues(
                                start = 28.dp,
                                end = 28.dp,
                                bottom = 24.dp,
                            ),
                        )
                    }
                }
            } else {
                Scaffold(
                    modifier = Modifier.fillMaxSize(),
                    containerColor = Color.Transparent,
                    contentWindowInsets = WindowInsets(0, 0, 0, 0),
                    bottomBar = { BottomNavigation(viewModel) },
                    snackbarHost = {
                        SnackbarHost(
                            hostState = snackbarHostState,
                            modifier = Modifier.padding(bottom = 8.dp),
                        )
                    },
                ) { innerPadding ->
                    Column(
                        modifier = Modifier
                            .fillMaxSize()
                            .padding(bottom = innerPadding.calculateBottomPadding())
                            .statusBarsPadding(),
                    ) {
                        ScreenHost(
                            viewModel = viewModel,
                            modifier = Modifier.weight(1f),
                            contentPadding = androidx.compose.foundation.layout.PaddingValues(
                                start = 16.dp,
                                end = 16.dp,
                                top = 14.dp,
                                bottom = 20.dp,
                            ),
                            header = {
                                TopBar(
                                    viewModel = viewModel,
                                    wide = false,
                                    modifier = Modifier.padding(bottom = 18.dp),
                                )
                            },
                        )
                    }
                }
            }

            if (wide) {
                SnackbarHost(
                    hostState = snackbarHostState,
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .navigationBarsPadding()
                        .padding(bottom = 16.dp),
                )
            }
        }
    }

    DetailsSheet(viewModel)
    SendSheet(viewModel)
}

@Composable
private fun BackgroundAtmosphere() {
    Canvas(Modifier.fillMaxSize()) {
        drawCircle(
            brush = Brush.radialGradient(
                colors = listOf(Accent.copy(alpha = 0.15f), Color.Transparent),
                center = Offset(size.width * 0.86f, size.height * 0.02f),
                radius = size.width * 0.55f,
            ),
            radius = size.width * 0.55f,
            center = Offset(size.width * 0.86f, size.height * 0.02f),
        )
        drawCircle(
            brush = Brush.radialGradient(
                colors = listOf(Color(0xFF4E7C9C).copy(alpha = 0.10f), Color.Transparent),
                center = Offset(size.width * 0.2f, size.height * 0.9f),
                radius = size.width * 0.42f,
            ),
            radius = size.width * 0.42f,
            center = Offset(size.width * 0.2f, size.height * 0.9f),
        )
    }
}

@Composable
private fun Sidebar(viewModel: CineBridgeViewModel, modifier: Modifier = Modifier) {
    Column(
        modifier = modifier
            .background(Brush.verticalGradient(listOf(Color(0xE613171C), Color(0xF20B0D10))))
            .border(width = 1.dp, color = LineSoft),
    ) {
        Column(Modifier.padding(start = 20.dp, end = 20.dp, top = 28.dp, bottom = 18.dp)) {
            Brand()
        }
        Column(
            modifier = Modifier
                .weight(1f)
                .padding(horizontal = 16.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            NavDestinations.forEach { destination ->
                SidebarItem(
                    destination = destination,
                    selected = viewModel.screen == destination.screen,
                    badge = if (destination.screen == Screen.Downloads) viewModel.activeTransferCount else 0,
                    onClick = { viewModel.navigate(destination.screen) },
                )
            }
            Spacer(Modifier.height(20.dp))
            SecurityNote(
                title = "No database. No accounts.",
                body = "Your provider keys stay on this device, sealed by Android Keystore. Searches talk directly to your configured sources.",
            )
        }
        Column(Modifier.padding(20.dp)) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                StatusDot(viewModel.isOnline)
                Text(
                    if (viewModel.isOnline) "Online" else "Offline",
                    color = TextDim,
                    fontFamily = DmSans,
                    fontSize = 11.sp,
                    fontWeight = FontWeight.SemiBold,
                )
            }
            Spacer(Modifier.height(8.dp))
            Box(
                Modifier
                    .clip(CircleShape)
                    .background(Color(0xFF101418))
                    .border(1.dp, Line, CircleShape)
                    .padding(horizontal = 10.dp, vertical = 6.dp),
            ) {
                Text(
                    "env: on-device",
                    color = TextDim,
                    fontFamily = DmSans,
                    fontSize = 10.5.sp,
                    fontWeight = FontWeight.SemiBold,
                )
            }
        }
    }
}

@Composable
private fun Brand(compact: Boolean = false) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(11.dp)) {
        Box(
            modifier = Modifier
                .size(if (compact) 36.dp else 44.dp)
                .clip(RoundedCornerShape(if (compact) 10.dp else 12.dp))
                .background(Brush.verticalGradient(listOf(Color(0xFF2A2118), Color(0xFF1A1612))))
                .border(1.dp, Color(0xFF3A2F22), RoundedCornerShape(if (compact) 10.dp else 12.dp)),
            contentAlignment = Alignment.Center,
        ) {
            androidx.compose.foundation.Image(
                painter = androidx.compose.ui.res.painterResource(com.cinebridge.app.R.drawable.ic_launcher_foreground),
                contentDescription = null,
                modifier = Modifier.size(if (compact) 32.dp else 40.dp),
            )
        }
        Column {
            Text(
                "CineBridge",
                color = TextMain,
                fontFamily = SpaceGrotesk,
                fontWeight = FontWeight.Bold,
                fontSize = if (compact) 17.sp else 20.sp,
                letterSpacing = (-0.3).sp,
            )
            Text(
                "ANDROID",
                color = Accent,
                fontFamily = DmSans,
                fontWeight = FontWeight.Bold,
                fontSize = 8.5.sp,
                letterSpacing = 1.6.sp,
            )
        }
    }
}

@Composable
private fun SidebarItem(
    destination: NavDestination,
    selected: Boolean,
    badge: Int,
    onClick: () -> Unit,
) {
    val shape = RoundedCornerShape(12.dp)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(shape)
            .then(
                if (selected) {
                    Modifier
                        .background(Brush.verticalGradient(listOf(Accent.copy(alpha = 0.14f), Accent.copy(alpha = 0.06f))))
                        .border(1.dp, Accent.copy(alpha = 0.22f), shape)
                } else {
                    Modifier
                },
            )
            .clickable(onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Icon(
            imageVector = destination.icon,
            contentDescription = null,
            tint = if (selected) Accent else Accent.copy(alpha = 0.7f),
            modifier = Modifier.size(20.dp),
        )
        Text(
            destination.screen.let {
                when (it) {
                    Screen.Search -> "Search"
                    Screen.Downloads -> "Downloads"
                    Screen.Providers -> "Providers"
                    Screen.Status -> "Status"
                }
            },
            color = if (selected) TextMain else TextMuted,
            fontFamily = DmSans,
            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
            fontSize = 14.sp,
            modifier = Modifier.weight(1f),
        )
        if (badge > 0) {
            Box(
                modifier = Modifier
                    .clip(CircleShape)
                    .background(Accent.copy(alpha = 0.18f))
                    .padding(horizontal = 7.dp, vertical = 2.dp),
            ) {
                Text(
                    badge.toString(),
                    color = Accent2,
                    fontFamily = DmSans,
                    fontWeight = FontWeight.Bold,
                    fontSize = 10.sp,
                )
            }
        }
    }
}

@Composable
private fun BottomNavigation(viewModel: CineBridgeViewModel) {
    Column {
        Box(Modifier.fillMaxWidth().height(1.dp).background(LineSoft))
        NavigationBar(
            containerColor = Color(0xFF101418),
            tonalElevation = 0.dp,
            windowInsets = NavigationBarDefaults.windowInsets,
        ) {
            NavDestinations.forEach { destination ->
                val selected = viewModel.screen == destination.screen
                val badge = if (destination.screen == Screen.Downloads) viewModel.activeTransferCount else 0
                NavigationBarItem(
                    selected = selected,
                    onClick = { viewModel.navigate(destination.screen) },
                    icon = {
                        Box {
                            Icon(destination.icon, contentDescription = null, modifier = Modifier.size(23.dp))
                            if (badge > 0) {
                                Box(
                                    modifier = Modifier
                                        .align(Alignment.TopEnd)
                                        .size(15.dp)
                                        .clip(CircleShape)
                                        .background(Accent),
                                    contentAlignment = Alignment.Center,
                                ) {
                                    Text(
                                        badge.coerceAtMost(9).toString(),
                                        color = Color(0xFF1A140E),
                                        fontSize = 8.sp,
                                        fontWeight = FontWeight.Bold,
                                    )
                                }
                            }
                        }
                    },
                    label = {
                        Text(
                            when (destination.screen) {
                                Screen.Search -> "Search"
                                Screen.Downloads -> "Downloads"
                                Screen.Providers -> "Providers"
                                Screen.Status -> "Status"
                            },
                            fontFamily = DmSans,
                            fontWeight = FontWeight.SemiBold,
                            fontSize = 10.5.sp,
                        )
                    },
                    colors = NavigationBarItemDefaults.colors(
                        selectedIconColor = Accent,
                        selectedTextColor = Accent2,
                        indicatorColor = Accent.copy(alpha = 0.13f),
                        unselectedIconColor = TextMuted,
                        unselectedTextColor = TextMuted,
                    ),
                )
            }
        }
    }
}

@Composable
private fun TopBar(viewModel: CineBridgeViewModel, wide: Boolean, modifier: Modifier = Modifier) {
    Column(modifier) {
        if (!wide) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Brand(compact = true)
                HealthPill(viewModel)
            }
            Spacer(Modifier.height(18.dp))
        }
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.Top,
        ) {
            Column(Modifier.weight(1f)) {
                Text(
                    viewModel.screen.eyebrow.uppercase(),
                    color = Accent,
                    fontFamily = DmSans,
                    fontWeight = FontWeight.Bold,
                    fontSize = 10.sp,
                    letterSpacing = 1.8.sp,
                )
                Spacer(Modifier.height(5.dp))
                Text(
                    viewModel.screen.title,
                    color = TextMain,
                    fontFamily = SpaceGrotesk,
                    fontWeight = FontWeight.Bold,
                    fontSize = if (wide) 32.sp else 25.sp,
                    lineHeight = if (wide) 37.sp else 30.sp,
                    letterSpacing = (-0.5).sp,
                )
            }
            if (wide) HealthPill(viewModel)
        }
    }
}

@Composable
private fun HealthPill(viewModel: CineBridgeViewModel) {
    val online = viewModel.isOnline
    val label = when {
        !online -> "App offline"
        !viewModel.engineHealthy && viewModel.healthChecked -> "Engine unavailable"
        else -> "App healthy"
    }
    Row(
        modifier = Modifier
            .clip(CircleShape)
            .background(Color.White.copy(alpha = 0.03f))
            .border(1.dp, LineSoft, CircleShape)
            .clickable { viewModel.navigate(Screen.Status) }
            .padding(horizontal = 12.dp, vertical = 9.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        StatusDot(if (!online) false else if (viewModel.engineHealthy) true else null)
        Text(
            label,
            color = TextMuted,
            fontFamily = DmSans,
            fontSize = 11.sp,
            fontWeight = FontWeight.SemiBold,
            maxLines = 1,
        )
    }
}

@Composable
private fun ScreenHost(
    viewModel: CineBridgeViewModel,
    modifier: Modifier = Modifier,
    contentPadding: androidx.compose.foundation.layout.PaddingValues,
    header: (@Composable () -> Unit)? = null,
) {
    Box(modifier.fillMaxWidth()) {
        when (viewModel.screen) {
            Screen.Search -> SearchScreen(viewModel, contentPadding, header)
            Screen.Downloads -> DownloadsScreen(viewModel, contentPadding, header)
            Screen.Providers -> ProvidersScreen(viewModel, contentPadding, header)
            Screen.Status -> StatusScreen(viewModel, contentPadding, header)
        }
    }
}
