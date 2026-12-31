package ai.wesley.app

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * Wesley's home. Phase 0 scope: start the session, toggle dry-run,
 * request the three permissions Wesley needs (mic, overlay, screen),
 * and speak. Voice and model wiring land as the bridge comes online.
 */
class MainActivity : ComponentActivity() {

    private val micPermission =
        registerForActivityResult(ActivityResultContracts.RequestPermission()) { }

    private val screenCapture =
        registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
            val data = result.data
            if (data != null && result.resultCode == RESULT_OK) {
                ScreenCaptureManager(this).start(result.resultCode, data) { w, h ->
                    // Frame goes to the core gate + model pipeline here.
                }
            }
        }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        micPermission.launch(android.Manifest.permission.RECORD_AUDIO)
        requestOverlayPermission()
        setContent { WesleyHome() }
    }

    private fun requestOverlayPermission() {
        if (!android.provider.Settings.canDrawOverlays(this)) {
            startActivity(
                Intent(
                    android.provider.Settings.ACTION_MANAGE_OVERLAY_PERMISSION,
                    android.net.Uri.parse("package:$packageName"),
                ),
            )
        }
    }

    private fun openAccessibilitySettings() {
        startActivity(Intent(android.provider.Settings.ACTION_ACCESSIBILITY_SETTINGS))
    }

    @Composable
    private fun WesleyHome() {
        var dryRun by remember { mutableStateOf(true) }
        Column(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        listOf(Color(0xFF4F46E5), Color(0xFF8B5CF6), Color(0xFFF5F3FF)),
                    ),
                )
                .padding(32.dp),
            verticalArrangement = Arrangement.Center,
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Text("Wesley", fontSize = 44.sp, color = Color.White)
            Spacer(Modifier.height(8.dp))
            Text("Your all-in-one assistant", fontSize = 15.sp, color = Color(0xFFFDE68A))
            Spacer(Modifier.height(40.dp))

            Button(
                onClick = {
                    startForegroundService(
                        Intent(this@MainActivity, WesleyForegroundService::class.java),
                    )
                    openAccessibilitySettings()
                },
                shape = RoundedCornerShape(24.dp),
                colors = ButtonDefaults.buttonColors(containerColor = Color.White),
            ) { Text("Start Wesley", color = Color(0xFF4F46E5), fontSize = 17.sp) }

            Spacer(Modifier.height(20.dp))
            Button(
                onClick = { screenCapture.launch(
                    android.media.projection.MediaProjectionManager(this@MainActivity)
                        .createScreenCaptureIntent(),
                ) },
                shape = RoundedCornerShape(24.dp),
                colors = ButtonDefaults.buttonColors(containerColor = Color(0x33FFFFFF)),
            ) { Text("Share screen", color = Color.White, fontSize = 15.sp) }

            Spacer(Modifier.height(28.dp))
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text("Dry run (preview only)", color = Color.White, fontSize = 14.sp)
                Spacer(Modifier.width(12.dp))
                Switch(checked = dryRun, onCheckedChange = {
                    dryRun = it
                    CoreBridge.setDryRun(it)
                })
            }
            Spacer(Modifier.height(16.dp))
            Text(
                if (dryRun) "Actions are previewed with an amber ring, nothing is touched."
                else "Wesley can tap and type for real now.",
                color = Color(0xFFE0E7FF), fontSize = 12.sp,
            )
        }
    }
}
