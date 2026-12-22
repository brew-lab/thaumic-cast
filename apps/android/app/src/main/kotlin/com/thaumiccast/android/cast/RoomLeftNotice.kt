package com.thaumiccast.android.cast

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Context
import com.thaumiccast.android.R
import com.thaumiccast.android.Words
import com.thaumiccast.android.core.InSight
import com.thaumiccast.android.rooms.ChosenRoom
import com.thaumiccast.android.ui.openMainScreen

/**
 * Why a room left, under the lead that names it: the extension's `speaker_removed_<reason>` less
 * the room's name and "The cast carries on without it", which the lead already says. Null for
 * [LeftReason.OTHER], whose extension words name the extension.
 */
internal fun leftText(reason: LeftReason, words: Words): String? = when (reason) {
    LeftReason.SOURCE_CHANGED -> words.roomLeftSourceChanged
    LeftReason.SPEAKER_STOPPED -> words.roomLeftSpeakerStopped
    LeftReason.TAKEN_OVER -> words.roomLeftSpeakerTakenOver
    LeftReason.CONTINUATION_FAILED -> words.roomLeftContinuationFailed
    LeftReason.LOST -> words.roomLeftSpeakerLost
    LeftReason.MOVE_FAILED -> words.roomLeftMoveFailed
    LeftReason.OTHER -> null
}

/**
 * The notification that a room left a cast that carries on, for when the cast screen cannot say
 * so: the screen's own line, "Kitchen left this cast" and why, on a quiet channel. There is one
 * at most, so a second room leaving replaces it; tapping it opens the app, and the main screen
 * coming into sight clears it, as its line says the same.
 */
internal object RoomLeftNotice {
    private const val CHANNEL_ID = "room_left"
    private const val NOTIFICATION_ID = 2

    // Main thread only.
    private var channelMade = false

    /**
     * Clears the notification, as the main screen coming into sight says the same. Always, not
     * only after a post: one from a process since ended outlives it.
     */
    fun clear(context: Context) {
        context.getSystemService(NotificationManager::class.java).cancel(NOTIFICATION_ID)
    }

    /**
     * Posts that [room] left the cast, for [reason]: only with the app out of sight ([InSight]),
     * as on the screen its line says so, and only when Android lets the app post, as it never
     * asks.
     */
    fun post(context: Context, room: ChosenRoom, reason: LeftReason) {
        val manager = context.getSystemService(NotificationManager::class.java)
        if (InSight.shown || !manager.areNotificationsEnabled()) return
        val words = Words(context.resources)
        if (!channelMade) {
            manager.createNotificationChannel(
                NotificationChannel(CHANNEL_ID, words.notificationChannelRoomLeft, NotificationManager.IMPORTANCE_LOW),
            )
            channelMade = true
        }
        val text = leftText(reason, words)
        val notification = Notification.Builder(context, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_mark)
            .setContentTitle(words.roomLeftCast(name = room.name))
            .setContentText(text)
            .setStyle(text?.let { Notification.BigTextStyle().bigText(it) })
            .setContentIntent(openMainScreen(context))
            .setAutoCancel(true)
            .setCategory(Notification.CATEGORY_STATUS)
            .build()
        manager.notify(NOTIFICATION_ID, notification)
    }
}
