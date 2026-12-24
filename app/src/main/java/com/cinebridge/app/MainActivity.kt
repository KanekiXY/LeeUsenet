package com.cinebridge.app

import android.content.Intent
import android.graphics.Color as AndroidColor
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import com.cinebridge.app.data.Notifications
import com.cinebridge.app.data.Screen
import com.cinebridge.app.ui.CineBridgeApp
import com.cinebridge.app.ui.theme.CineBridgeTheme

class MainActivity : ComponentActivity() {
    private val viewModel: CineBridgeViewModel by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(AndroidColor.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(AndroidColor.TRANSPARENT),
        )
        super.onCreate(savedInstanceState)
        Notifications.createChannel(this)
        handleIntent(intent)
        setContent {
            CineBridgeTheme {
                CineBridgeApp(viewModel)
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleIntent(intent)
    }

    override fun onResume() {
        super.onResume()
        AppForeground.isForeground = true
        viewModel.onAppResumed()
    }

    override fun onPause() {
        AppForeground.isForeground = false
        viewModel.onAppPaused()
        super.onPause()
    }

    private fun handleIntent(intent: Intent?) {
        if (intent == null) return
        if (intent.getStringExtra(Notifications.EXTRA_SCREEN) == Notifications.SCREEN_DOWNLOADS) {
            viewModel.navigate(Screen.Downloads)
            return
        }
        if (intent.action == Intent.ACTION_VIEW) {
            val data = intent.data
            if (data != null && data.scheme.equals("magnet", ignoreCase = true)) {
                viewModel.handleIncomingMagnet(data.toString())
            }
        }
    }
}
