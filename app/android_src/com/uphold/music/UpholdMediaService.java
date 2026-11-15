package com.uphold.music;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.media.MediaMetadata;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.os.Build;
import android.os.IBinder;
import android.os.PowerManager;

public class UpholdMediaService extends Service {
    private static final String CHANNEL_ID = "uphold_playback";
    private static final int NOTIF_ID = 1001;
    private static final String ACTION_PREV = "com.uphold.music.ACTION_PREV";
    private static final String ACTION_PLAY_PAUSE = "com.uphold.music.ACTION_PLAY_PAUSE";
    private static final String ACTION_NEXT = "com.uphold.music.ACTION_NEXT";
    private static final String ACTION_UPDATE = "com.uphold.music.ACTION_UPDATE";

    private static volatile UpholdMediaService instance;

    private PowerManager.WakeLock wakeLock;
    private MediaSession mediaSession;
    private String currentTitle = "UPHOLD";
    private String currentArtist = "Ready to play";
    private boolean isPlaying = false;

    static {
        try {
            System.loadLibrary("uphold_app");
        } catch (Throwable ignored) {}
    }

    public static native void onMediaAction(int action);

    public static void updateMetadata(Context ctx, String title, String artist, boolean playing) {
        String safeTitle = title != null ? title : "UPHOLD";
        String safeArtist = artist != null ? artist : "";
        UpholdMediaService active = instance;
        if (active != null) {
            active.applyMetadata(safeTitle, safeArtist, playing);
            return;
        }
        if (!playing || ctx == null) {
            return;
        }
        Intent intent = new Intent(ctx, UpholdMediaService.class);
        intent.setAction(ACTION_UPDATE);
        intent.putExtra("title", safeTitle);
        intent.putExtra("artist", safeArtist);
        intent.putExtra("playing", true);
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                ctx.startForegroundService(intent);
            } else {
                ctx.startService(intent);
            }
        } catch (Throwable ignored) {}
    }

    private synchronized void applyMetadata(String title, String artist, boolean playing) {
        currentTitle = title;
        currentArtist = artist;
        isPlaying = playing;
        refreshSessionAndNotification();
    }

    private synchronized void refreshSessionAndNotification() {
        if (wakeLock != null) {
            if (isPlaying && !wakeLock.isHeld()) {
                wakeLock.acquire();
            } else if (!isPlaying && wakeLock.isHeld()) {
                wakeLock.release();
            }
        }
        Notification notif = buildNotification();
        NotificationManager nm = getSystemService(NotificationManager.class);
        if (nm != null) {
            nm.notify(NOTIF_ID, notif);
        }
    }

    @Override
    public void onCreate() {
        super.onCreate();
        instance = this;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            NotificationChannel ch = new NotificationChannel(
                CHANNEL_ID,
                "UPHOLD Playback",
                NotificationManager.IMPORTANCE_LOW
            );
            NotificationManager nm = getSystemService(NotificationManager.class);
            if (nm != null) {
                nm.createNotificationChannel(ch);
            }
        }
        PowerManager pm = (PowerManager) getSystemService(POWER_SERVICE);
        if (pm != null) {
            wakeLock = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "uphold:media_playback");
            wakeLock.setReferenceCounted(false);
        }

        mediaSession = new MediaSession(this, "UpholdSession");
        mediaSession.setCallback(new MediaSession.Callback() {
            @Override
            public void onPlay() {
                onMediaAction(1);
            }

            @Override
            public void onPause() {
                onMediaAction(1);
            }

            @Override
            public void onSkipToNext() {
                onMediaAction(2);
            }

            @Override
            public void onSkipToPrevious() {
                onMediaAction(0);
            }
        });
        mediaSession.setActive(true);

        try {
            Notification notif = buildNotification();
            if (Build.VERSION.SDK_INT >= 29) {
                startForeground(NOTIF_ID, notif, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK);
            } else {
                startForeground(NOTIF_ID, notif);
            }
        } catch (Throwable ignored) {}
    }

    private PendingIntent actionIntent(String action, int reqCode) {
        Intent i = new Intent(this, UpholdMediaService.class);
        i.setAction(action);
        int flags = PendingIntent.FLAG_UPDATE_CURRENT;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            flags |= PendingIntent.FLAG_IMMUTABLE;
        }
        return PendingIntent.getService(this, reqCode, i, flags);
    }

    private Notification buildNotification() {
        if (mediaSession != null) {
            long actions = PlaybackState.ACTION_PLAY_PAUSE
                | PlaybackState.ACTION_PLAY
                | PlaybackState.ACTION_PAUSE
                | PlaybackState.ACTION_SKIP_TO_NEXT
                | PlaybackState.ACTION_SKIP_TO_PREVIOUS;
            int state = isPlaying ? PlaybackState.STATE_PLAYING : PlaybackState.STATE_PAUSED;
            mediaSession.setPlaybackState(
                new PlaybackState.Builder()
                    .setActions(actions)
                    .setState(state, PlaybackState.PLAYBACK_POSITION_UNKNOWN, 1.0f)
                    .build()
            );
            mediaSession.setMetadata(
                new MediaMetadata.Builder()
                    .putString(MediaMetadata.METADATA_KEY_TITLE, currentTitle)
                    .putString(MediaMetadata.METADATA_KEY_ARTIST, currentArtist)
                    .build()
            );
        }

        Notification.Builder builder = (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O)
            ? new Notification.Builder(this, CHANNEL_ID)
            : new Notification.Builder(this);

        int toggleIcon = isPlaying ? android.R.drawable.ic_media_pause : android.R.drawable.ic_media_play;
        String toggleLabel = isPlaying ? "Pause" : "Play";

        builder
            .setContentTitle(currentTitle)
            .setContentText(currentArtist.isEmpty() ? "UPHOLD" : currentArtist)
            .setSmallIcon(android.R.drawable.ic_media_play)
            .setOngoing(isPlaying)
            .addAction(new Notification.Action.Builder(
                android.R.drawable.ic_media_previous, "Previous", actionIntent(ACTION_PREV, 10)
            ).build())
            .addAction(new Notification.Action.Builder(
                toggleIcon, toggleLabel, actionIntent(ACTION_PLAY_PAUSE, 11)
            ).build())
            .addAction(new Notification.Action.Builder(
                android.R.drawable.ic_media_next, "Next", actionIntent(ACTION_NEXT, 12)
            ).build());

        if (mediaSession != null) {
            builder.setStyle(
                new Notification.MediaStyle()
                    .setMediaSession(mediaSession.getSessionToken())
                    .setShowActionsInCompactView(0, 1, 2)
            );
        }

        return builder.build();
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        synchronized (this) {
            if (intent != null) {
                String action = intent.getAction();
                if (ACTION_PREV.equals(action)) {
                    onMediaAction(0);
                } else if (ACTION_PLAY_PAUSE.equals(action)) {
                    onMediaAction(1);
                } else if (ACTION_NEXT.equals(action)) {
                    onMediaAction(2);
                } else if (ACTION_UPDATE.equals(action)) {
                    String t = intent.getStringExtra("title");
                    String a = intent.getStringExtra("artist");
                    if (t != null) currentTitle = t;
                    if (a != null) currentArtist = a;
                    isPlaying = intent.getBooleanExtra("playing", isPlaying);
                }
            }

            if (wakeLock != null) {
                if (isPlaying && !wakeLock.isHeld()) {
                    wakeLock.acquire();
                } else if (!isPlaying && wakeLock.isHeld()) {
                    wakeLock.release();
                }
            }

            try {
                Notification notif = buildNotification();
                if (Build.VERSION.SDK_INT >= 29) {
                    startForeground(NOTIF_ID, notif, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK);
                } else {
                    startForeground(NOTIF_ID, notif);
                }
            } catch (Throwable ignored) {}
        }

        return START_NOT_STICKY;
    }

    @Override
    public void onTaskRemoved(Intent rootIntent) {
        stopForeground(true);
        stopSelf();
        super.onTaskRemoved(rootIntent);
    }

    @Override
    public void onDestroy() {
        if (instance == this) {
            instance = null;
        }
        if (mediaSession != null) {
            mediaSession.setActive(false);
            mediaSession.release();
        }
        if (wakeLock != null && wakeLock.isHeld()) {
            wakeLock.release();
        }
        stopForeground(true);
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
