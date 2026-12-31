package ai.wesley.app

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Intent
import android.os.IBinder

/**
 * Keeps Wesley alive while a session runs and holds the notification
 * users can tap to stop everything instantly.
 */
class WesleyForegroundService : Service() {

    override fun onCreate() {
        super.onCreate()
        val channel = NotificationChannel(
            CHANNEL_ID, "Wesley", NotificationManager.IMPORTANCE_LOW,
        )
        getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
        val note: Notification = Notification.Builder(this, CHANNEL_ID)
            .setContentTitle("Wesley is listening")
            .setContentText("Tap to stop the session")
            .setSmallIcon(android.R.drawable.ic_btn_speak_now)
            .build()
        startForeground(NOTIFICATION_ID, note)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) {
            stopSelf()
            return START_NOT_STICKY
        }
        return START_STICKY
    }

    override fun onBind(intent: Intent?): IBinder? = null

    companion object {
        const val CHANNEL_ID = "wesley_session"
        const val NOTIFICATION_ID = 77
        const val ACTION_STOP = "ai.wesley.app.STOP"
    }
}
