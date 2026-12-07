package com.uphold.music;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.UiModeManager;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.content.res.Configuration;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.media.AudioAttributes;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.media.MediaDescription;
import android.media.MediaMetadata;
import android.media.browse.MediaBrowser;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.os.Build;
import android.os.Bundle;
import android.os.PowerManager;
import android.service.media.MediaBrowserService;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.File;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

public class UpholdMediaService extends MediaBrowserService {
    private static final String CHANNEL_ID = "uphold_playback";
    private static final int NOTIF_ID = 1001;

    public static final String ACTION_PREV = "com.uphold.music.ACTION_PREV";
    public static final String ACTION_PLAY_PAUSE = "com.uphold.music.ACTION_PLAY_PAUSE";
    public static final String ACTION_NEXT = "com.uphold.music.ACTION_NEXT";
    public static final String ACTION_UPDATE = "com.uphold.music.ACTION_UPDATE";

    private static final String ROOT_ID = "__root__";
    private static final String NODE_LYRICS = "__lyrics__";
    private static final String NODE_QUEUE = "__queue__";
    private static final String NODE_PLAYLISTS = "__playlists__";
    private static final String NODE_LIBRARY = "__library__";

    private static final String EXTRA_CONTENT_STYLE_SUPPORTED = "android.media.browse.CONTENT_STYLE_SUPPORTED";
    private static final String EXTRA_CONTENT_STYLE_BROWSABLE = "android.media.browse.CONTENT_STYLE_BROWSABLE_HINT";
    private static final String EXTRA_CONTENT_STYLE_PLAYABLE = "android.media.browse.CONTENT_STYLE_PLAYABLE_HINT";
    private static final String EXTRA_SEARCH_SUPPORTED = "android.media.browse.SEARCH_SUPPORTED";
    private static final String EXTRA_RESERVE_PREV = "com.google.android.gms.car.media.ALWAYS_RESERVE_SPACE_FOR.ACTION_SKIP_TO_PREVIOUS";
    private static final String EXTRA_RESERVE_NEXT = "com.google.android.gms.car.media.ALWAYS_RESERVE_SPACE_FOR.ACTION_SKIP_TO_NEXT";

    private static final class BrowseEntry {
        final String id;
        final String title;
        final String subtitle;

        BrowseEntry(String id, String title, String subtitle) {
            this.id = id;
            this.title = title;
            this.subtitle = subtitle;
        }
    }

    private static volatile UpholdMediaService instance;
    private static volatile List<BrowseEntry> queueEntries = Collections.emptyList();
    private static volatile List<BrowseEntry> libraryEntries = Collections.emptyList();
    private static volatile List<BrowseEntry> playlistEntries = Collections.emptyList();
    private static volatile List<BrowseEntry> lyricEntries = Collections.emptyList();

    private PowerManager.WakeLock wakeLock;
    private AudioManager audioManager;
    private AudioFocusRequest audioFocusRequest;
    private boolean hasAudioFocus = false;
    private boolean resumeOnFocusGain = false;

    private MediaSession mediaSession;
    private volatile boolean carConnected = false;

    private String currentTitle = "UPHOLD";
    private String currentArtist = "Ready to play";
    private String currentAlbum = "";
    private String currentPrevLyric = "";
    private String currentLyric = "";
    private String currentNextLyric = "";
    private String currentCoverPath = "";
    private Bitmap cachedCoverBitmap = null;
    private String cachedCoverKey = "";
    private boolean isPlaying = false;
    private boolean isBuffering = false;
    private long positionMs = 0L;
    private long durationMs = 0L;

    static {
        try {
            System.loadLibrary("uphold_app");
        } catch (Throwable ignored) {}
    }

    public static native void ensureHeadlessAudio(String dataDir);
    public static native void onMediaAction(int action);
    public static native void onSeekTo(long posMs);
    public static native void onPlayMediaId(String mediaId);
    public static native void onPlaySearch(String query);

    private final AudioManager.OnAudioFocusChangeListener focusListener = focusChange -> {
        if (focusChange == AudioManager.AUDIOFOCUS_LOSS) {
            hasAudioFocus = false;
            resumeOnFocusGain = false;
            if (isPlaying) {
                onMediaAction(4);
            }
        } else if (focusChange == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT) {
            hasAudioFocus = false;
            if (isPlaying) {
                resumeOnFocusGain = true;
                onMediaAction(4);
            }
        } else if (focusChange == AudioManager.AUDIOFOCUS_GAIN) {
            hasAudioFocus = true;
            if (resumeOnFocusGain) {
                resumeOnFocusGain = false;
                onMediaAction(3);
            }
        }
    };

    public static void updateMetadata(Context ctx, String title, String artist, boolean playing) {
        updateSnapshot(ctx, title, artist, "", "", "", "", "", playing, false, 0L, 0L);
    }

    public static void updateSnapshot(
        Context ctx,
        String title,
        String artist,
        String album,
        String activeLyric,
        String coverPath,
        boolean playing,
        boolean buffering,
        long posMs,
        long durMs
    ) {
        updateSnapshot(ctx, title, artist, album, "", activeLyric, "", coverPath, playing, buffering, posMs, durMs);
    }

    private static Bitmap decodeCoverStatic(String coverPath) {
        if (coverPath == null || coverPath.isEmpty()) return null;
        try {
            File f = new File(coverPath);
            if (!f.exists() || f.length() <= 256) return null;
            BitmapFactory.Options bounds = new BitmapFactory.Options();
            bounds.inJustDecodeBounds = true;
            BitmapFactory.decodeFile(coverPath, bounds);
            int sample = 1;
            int maxDim = Math.max(bounds.outWidth, bounds.outHeight);
            while (maxDim / sample > 384) sample *= 2;
            BitmapFactory.Options opts = new BitmapFactory.Options();
            opts.inSampleSize = sample;
            opts.inPreferredConfig = Bitmap.Config.ARGB_8888;
            return BitmapFactory.decodeFile(coverPath, opts);
        } catch (Throwable ignored) {
            return null;
        }
    }

    public static void updateSnapshot(
        Context ctx,
        String title,
        String artist,
        String album,
        String prevLyric,
        String activeLyric,
        String nextLyric,
        String coverPath,
        boolean playing,
        boolean buffering,
        long posMs,
        long durMs
    ) {
        String safeTitle = title != null ? title : "UPHOLD";
        String safeArtist = artist != null ? artist : "";
        String safeAlbum = album != null ? album : "";
        String safePrevLyric = prevLyric != null ? prevLyric : "";
        String safeLyric = activeLyric != null ? activeLyric : "";
        String safeNextLyric = nextLyric != null ? nextLyric : "";
        String safeCover = coverPath != null ? coverPath : "";

        UpholdMediaService active = instance;
        if (active != null) {
            active.applySnapshot(
                safeTitle,
                safeArtist,
                safeAlbum,
                safePrevLyric,
                safeLyric,
                safeNextLyric,
                safeCover,
                playing,
                buffering,
                posMs,
                durMs
            );
            return;
        }

        if (ctx != null) {
            Bitmap coverBmp = decodeCoverStatic(safeCover);
            UpholdWidgetProvider.pushUpdate(ctx, safeTitle, safeArtist, safePrevLyric, safeLyric, safeNextLyric, playing, coverBmp);
        }

        if ((!playing && !buffering) || ctx == null) {
            return;
        }
        Intent intent = new Intent(ctx, UpholdMediaService.class);
        intent.setAction(ACTION_UPDATE);
        intent.putExtra("title", safeTitle);
        intent.putExtra("artist", safeArtist);
        intent.putExtra("album", safeAlbum);
        intent.putExtra("prevLyric", safePrevLyric);
        intent.putExtra("lyric", safeLyric);
        intent.putExtra("nextLyric", safeNextLyric);
        intent.putExtra("cover", safeCover);
        intent.putExtra("playing", playing);
        intent.putExtra("buffering", buffering);
        intent.putExtra("posMs", posMs);
        intent.putExtra("durMs", durMs);
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                ctx.startForegroundService(intent);
            } else {
                ctx.startService(intent);
            }
        } catch (Throwable ignored) {}
    }

    public static void updateBrowseCatalog(String json) {
        if (json == null || json.isEmpty()) {
            return;
        }
        try {
            JSONObject root = new JSONObject(json);
            queueEntries = parseEntries(root.optJSONArray("queue"));
            libraryEntries = parseEntries(root.optJSONArray("library"));
            playlistEntries = parseEntries(root.optJSONArray("playlists"));
            lyricEntries = parseEntries(root.optJSONArray("lyrics"));

            UpholdMediaService active = instance;
            if (active != null) {
                active.notifyChildrenChanged(ROOT_ID);
                active.notifyChildrenChanged(NODE_LYRICS);
                active.notifyChildrenChanged(NODE_QUEUE);
                active.notifyChildrenChanged(NODE_PLAYLISTS);
                active.notifyChildrenChanged(NODE_LIBRARY);
            }
        } catch (Throwable ignored) {}
    }

    private static List<BrowseEntry> parseEntries(JSONArray arr) {
        if (arr == null || arr.length() == 0) {
            return Collections.emptyList();
        }
        List<BrowseEntry> list = new ArrayList<>(arr.length());
        for (int i = 0; i < arr.length(); i++) {
            JSONObject o = arr.optJSONObject(i);
            if (o != null) {
                list.add(new BrowseEntry(
                    o.optString("id", ""),
                    o.optString("title", ""),
                    o.optString("subtitle", "")
                ));
            }
        }
        return list;
    }

    private synchronized void applySnapshot(
        String title,
        String artist,
        String album,
        String prevLyric,
        String lyric,
        String nextLyric,
        String coverPath,
        boolean playing,
        boolean buffering,
        long posMs,
        long durMs
    ) {
        boolean lyricChanged = !lyric.equals(currentLyric);
        currentTitle = title;
        currentArtist = artist;
        currentAlbum = album;
        currentPrevLyric = prevLyric;
        currentLyric = lyric;
        currentNextLyric = nextLyric;
        currentCoverPath = coverPath;
        isPlaying = playing;
        isBuffering = buffering;
        positionMs = Math.max(0L, posMs);
        durationMs = Math.max(0L, durMs);

        if (playing) {
            ensureAudioFocus();
        }
        refreshCoverBitmapIfNeeded();
        refreshSessionAndNotification();
        if (lyricChanged && carConnected) {
            try {
                notifyChildrenChanged(NODE_LYRICS);
            } catch (Throwable ignored) {}
        }
    }

    private void ensureAudioFocus() {
        if (audioManager == null || hasAudioFocus) {
            return;
        }
        try {
            int res;
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                if (audioFocusRequest == null) {
                    AudioAttributes attrs = new AudioAttributes.Builder()
                        .setUsage(AudioAttributes.USAGE_MEDIA)
                        .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                        .build();
                    audioFocusRequest = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
                        .setAudioAttributes(attrs)
                        .setAcceptsDelayedFocusGain(true)
                        .setWillPauseWhenDucked(false)
                        .setOnAudioFocusChangeListener(focusListener)
                        .build();
                }
                res = audioManager.requestAudioFocus(audioFocusRequest);
            } else {
                res = audioManager.requestAudioFocus(
                    focusListener,
                    AudioManager.STREAM_MUSIC,
                    AudioManager.AUDIOFOCUS_GAIN
                );
            }
            hasAudioFocus = (res == AudioManager.AUDIOFOCUS_REQUEST_GRANTED);
        } catch (Throwable ignored) {}
    }

    private void abandonAudioFocusIfHeld() {
        if (audioManager == null || !hasAudioFocus) {
            return;
        }
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && audioFocusRequest != null) {
                audioManager.abandonAudioFocusRequest(audioFocusRequest);
            } else {
                audioManager.abandonAudioFocus(focusListener);
            }
        } catch (Throwable ignored) {}
        hasAudioFocus = false;
    }

    private void refreshCoverBitmapIfNeeded() {
        if (currentCoverPath == null || currentCoverPath.isEmpty()) {
            cachedCoverKey = "";
            cachedCoverBitmap = null;
            return;
        }
        if (currentCoverPath.equals(cachedCoverKey) && cachedCoverBitmap != null) {
            return;
        }
        try {
            File f = new File(currentCoverPath);
            if (!f.exists() || f.length() <= 256) {
                return;
            }
            BitmapFactory.Options bounds = new BitmapFactory.Options();
            bounds.inJustDecodeBounds = true;
            BitmapFactory.decodeFile(currentCoverPath, bounds);
            int sample = 1;
            int maxDim = Math.max(bounds.outWidth, bounds.outHeight);
            while (maxDim / sample > 384) {
                sample *= 2;
            }
            BitmapFactory.Options opts = new BitmapFactory.Options();
            opts.inSampleSize = sample;
            opts.inPreferredConfig = Bitmap.Config.ARGB_8888;
            Bitmap decoded = BitmapFactory.decodeFile(currentCoverPath, opts);
            if (decoded != null) {
                if (decoded.getWidth() > 384 || decoded.getHeight() > 384) {
                    int w = decoded.getWidth();
                    int h = decoded.getHeight();
                    float scale = 384.0f / Math.max(w, h);
                    Bitmap scaled = Bitmap.createScaledBitmap(
                        decoded,
                        Math.max(1, Math.round(w * scale)),
                        Math.max(1, Math.round(h * scale)),
                        true
                    );
                    if (scaled != decoded) {
                        decoded.recycle();
                    }
                    decoded = scaled;
                }
                cachedCoverBitmap = decoded;
                cachedCoverKey = currentCoverPath;
            }
        } catch (Throwable ignored) {}
    }

    private boolean isInCarMode() {
        if (carConnected) {
            return true;
        }
        try {
            UiModeManager uiMgr = (UiModeManager) getSystemService(Context.UI_MODE_SERVICE);
            if (uiMgr != null && uiMgr.getCurrentModeType() == Configuration.UI_MODE_TYPE_CAR) {
                return true;
            }
        } catch (Throwable ignored) {}
        return false;
    }

    private PendingIntent buildOpenAppIntent() {
        Intent open = new Intent(this, UpholdActivity.class);
        open.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_SINGLE_TOP | Intent.FLAG_ACTIVITY_CLEAR_TOP);
        int flags = PendingIntent.FLAG_UPDATE_CURRENT;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            flags |= PendingIntent.FLAG_IMMUTABLE;
        }
        return PendingIntent.getActivity(this, 99, open, flags);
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
        UpholdWidgetProvider.pushUpdate(
            this,
            currentTitle,
            currentArtist,
            currentPrevLyric,
            currentLyric,
            currentNextLyric,
            isPlaying,
            cachedCoverBitmap
        );
    }

    @Override
    public void onCreate() {
        super.onCreate();
        instance = this;
        try {
            ensureHeadlessAudio(getFilesDir().getAbsolutePath());
        } catch (Throwable ignored) {}
        audioManager = (AudioManager) getSystemService(Context.AUDIO_SERVICE);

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
        mediaSession.setSessionActivity(buildOpenAppIntent());

        Bundle sessionExtras = new Bundle();
        sessionExtras.putBoolean(EXTRA_SEARCH_SUPPORTED, true);
        sessionExtras.putBoolean(EXTRA_RESERVE_PREV, true);
        sessionExtras.putBoolean(EXTRA_RESERVE_NEXT, true);
        mediaSession.setExtras(sessionExtras);

        mediaSession.setCallback(new MediaSession.Callback() {
            @Override
            public void onPlay() {
                ensureAudioFocus();
                onMediaAction(3);
            }

            @Override
            public void onPause() {
                resumeOnFocusGain = false;
                onMediaAction(4);
            }

            @Override
            public void onStop() {
                resumeOnFocusGain = false;
                abandonAudioFocusIfHeld();
                onMediaAction(5);
            }

            @Override
            public void onSkipToNext() {
                ensureAudioFocus();
                onMediaAction(2);
            }

            @Override
            public void onSkipToPrevious() {
                ensureAudioFocus();
                onMediaAction(0);
            }

            @Override
            public void onSeekTo(long pos) {
                onSeekTo(pos);
            }

            @Override
            public void onPlayFromMediaId(String mediaId, Bundle extras) {
                if (mediaId != null) {
                    ensureAudioFocus();
                    onPlayMediaId(mediaId);
                }
            }

            @Override
            public void onPlayFromSearch(String query, Bundle extras) {
                ensureAudioFocus();
                onPlaySearch(query != null ? query : "");
            }
        });
        mediaSession.setActive(true);
        setSessionToken(mediaSession.getSessionToken());

        try {
            Notification notif = buildNotification();
            if (Build.VERSION.SDK_INT >= 29) {
                startForeground(NOTIF_ID, notif, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK);
            } else {
                startForeground(NOTIF_ID, notif);
            }
        } catch (Throwable ignored) {}
    }

    @Override
    public BrowserRoot onGetRoot(String clientPackageName, int clientUid, Bundle rootHints) {
        if (clientPackageName != null) {
            String lower = clientPackageName.toLowerCase();
            if (lower.contains("gearhead") || lower.contains("automotive") || lower.contains("car")) {
                carConnected = true;
                refreshSessionAndNotification();
            }
        }
        Bundle rootExtras = new Bundle();
        rootExtras.putBoolean(EXTRA_CONTENT_STYLE_SUPPORTED, true);
        rootExtras.putInt(EXTRA_CONTENT_STYLE_BROWSABLE, 1);
        rootExtras.putInt(EXTRA_CONTENT_STYLE_PLAYABLE, 1);
        rootExtras.putBoolean(EXTRA_SEARCH_SUPPORTED, true);
        return new BrowserRoot(ROOT_ID, rootExtras);
    }

    @Override
    public void onLoadChildren(String parentId, Result<List<MediaBrowser.MediaItem>> result) {
        List<MediaBrowser.MediaItem> items = new ArrayList<>();
        if (ROOT_ID.equals(parentId)) {
            String lyrSub = !currentLyric.isEmpty()
                ? currentLyric
                : (currentTitle + (currentArtist.isEmpty() ? "" : " · " + currentArtist));
            items.add(buildBrowsableItem(NODE_LYRICS, "Live Lyrics & Controls", lyrSub));
            items.add(buildBrowsableItem(
                NODE_QUEUE,
                "Up Next Queue",
                queueEntries.isEmpty() ? "Queue tracks" : (queueEntries.size() + " upcoming")
            ));
            items.add(buildBrowsableItem(
                NODE_PLAYLISTS,
                "Playlists",
                playlistEntries.size() + " saved"
            ));
            items.add(buildBrowsableItem(
                NODE_LIBRARY,
                "Library Songs",
                libraryEntries.size() + " tracks"
            ));
        } else if (NODE_LYRICS.equals(parentId)) {
            items.add(buildPlayableItem(
                "cmd:play_pause",
                isPlaying ? ("Pause · " + currentTitle) : ("Play · " + currentTitle),
                currentArtist
            ));
            items.add(buildPlayableItem("cmd:prev", "Previous Track", "Skip back"));
            items.add(buildPlayableItem("cmd:next", "Next Track", "Skip forward"));
            if (!lyricEntries.isEmpty()) {
                for (BrowseEntry e : lyricEntries) {
                    boolean active = !currentLyric.isEmpty() && currentLyric.equals(e.title);
                    String prefix = active ? "♪ " : "   ";
                    items.add(buildPlayableItem(e.id, prefix + e.title, e.subtitle));
                }
            } else {
                items.add(buildPlayableItem(
                    "cmd:play_pause",
                    "No synced lyrics for current track",
                    currentTitle
                ));
            }
        } else if (NODE_QUEUE.equals(parentId)) {
            List<BrowseEntry> src = queueEntries.isEmpty() ? libraryEntries : queueEntries;
            for (BrowseEntry e : src) {
                items.add(buildPlayableItem("track:" + e.id, e.title, e.subtitle));
            }
        } else if (NODE_PLAYLISTS.equals(parentId)) {
            for (BrowseEntry e : playlistEntries) {
                items.add(buildPlayableItem("playlist:" + e.id, e.title, e.subtitle));
            }
        } else if (NODE_LIBRARY.equals(parentId)) {
            for (BrowseEntry e : libraryEntries) {
                items.add(buildPlayableItem("track:" + e.id, e.title, e.subtitle));
            }
        }
        result.sendResult(items);
    }

    private MediaBrowser.MediaItem buildBrowsableItem(String id, String title, String subtitle) {
        MediaDescription desc = new MediaDescription.Builder()
            .setMediaId(id)
            .setTitle(title)
            .setSubtitle(subtitle)
            .build();
        return new MediaBrowser.MediaItem(desc, MediaBrowser.MediaItem.FLAG_BROWSABLE);
    }

    private MediaBrowser.MediaItem buildPlayableItem(String id, String title, String subtitle) {
        MediaDescription desc = new MediaDescription.Builder()
            .setMediaId(id)
            .setTitle(title)
            .setSubtitle(subtitle)
            .build();
        return new MediaBrowser.MediaItem(desc, MediaBrowser.MediaItem.FLAG_PLAYABLE);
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
        boolean carUi = isInCarMode();
        boolean hasLyric = currentLyric != null && !currentLyric.trim().isEmpty();

        if (mediaSession != null) {
            long actions = PlaybackState.ACTION_PLAY_PAUSE
                | PlaybackState.ACTION_PLAY
                | PlaybackState.ACTION_PAUSE
                | PlaybackState.ACTION_STOP
                | PlaybackState.ACTION_SEEK_TO
                | PlaybackState.ACTION_SKIP_TO_NEXT
                | PlaybackState.ACTION_SKIP_TO_PREVIOUS
                | PlaybackState.ACTION_PLAY_FROM_MEDIA_ID
                | PlaybackState.ACTION_PLAY_FROM_SEARCH;

            int state;
            if (isBuffering) {
                state = PlaybackState.STATE_BUFFERING;
            } else if (isPlaying) {
                state = PlaybackState.STATE_PLAYING;
            } else {
                state = PlaybackState.STATE_PAUSED;
            }

            long reportedPos = durationMs > 0 ? positionMs : PlaybackState.PLAYBACK_POSITION_UNKNOWN;
            float speed = isPlaying ? 1.0f : 0.0f;

            mediaSession.setPlaybackState(
                new PlaybackState.Builder()
                    .setActions(actions)
                    .setState(state, reportedPos, speed)
                    .build()
            );

            String sessionTitle = (carUi && hasLyric)
                ? ("♪ " + currentLyric.trim())
                : currentTitle;
            String sessionArtist = (carUi && hasLyric)
                ? (currentTitle + (currentArtist.isEmpty() ? "" : " · " + currentArtist))
                : (hasLyric ? ("♪ " + currentLyric.trim() + "  —  " + currentArtist) : currentArtist);

            MediaMetadata.Builder meta = new MediaMetadata.Builder()
                .putString(MediaMetadata.METADATA_KEY_TITLE, sessionTitle)
                .putString(MediaMetadata.METADATA_KEY_DISPLAY_TITLE, sessionTitle)
                .putString(MediaMetadata.METADATA_KEY_ARTIST, sessionArtist)
                .putString(MediaMetadata.METADATA_KEY_DISPLAY_SUBTITLE, sessionArtist)
                .putString(MediaMetadata.METADATA_KEY_ALBUM, currentAlbum);

            if (hasLyric) {
                meta.putString(MediaMetadata.METADATA_KEY_DISPLAY_DESCRIPTION, currentLyric.trim());
            }
            if (durationMs > 0) {
                meta.putLong(MediaMetadata.METADATA_KEY_DURATION, durationMs);
            }
            if (cachedCoverBitmap != null && !cachedCoverBitmap.isRecycled()) {
                meta.putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, cachedCoverBitmap);
                meta.putBitmap(MediaMetadata.METADATA_KEY_DISPLAY_ICON, cachedCoverBitmap);
            }

            mediaSession.setMetadata(meta.build());
        }

        Notification.Builder builder = (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O)
            ? new Notification.Builder(this, CHANNEL_ID)
            : new Notification.Builder(this);

        int toggleIcon = isPlaying ? android.R.drawable.ic_media_pause : android.R.drawable.ic_media_play;
        String toggleLabel = isPlaying ? "Pause" : "Play";
        String notifText = hasLyric
            ? ("♪ " + currentLyric.trim())
            : (currentArtist.isEmpty() ? "UPHOLD" : currentArtist);

        builder
            .setContentTitle(currentTitle)
            .setContentText(notifText)
            .setSubText(hasLyric && !currentArtist.isEmpty() ? currentArtist : null)
            .setContentIntent(buildOpenAppIntent())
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

        if (cachedCoverBitmap != null && !cachedCoverBitmap.isRecycled()) {
            builder.setLargeIcon(cachedCoverBitmap);
        }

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
                    ensureAudioFocus();
                    onMediaAction(0);
                } else if (ACTION_PLAY_PAUSE.equals(action)) {
                    if (!isPlaying) {
                        ensureAudioFocus();
                    }
                    onMediaAction(1);
                } else if (ACTION_NEXT.equals(action)) {
                    ensureAudioFocus();
                    onMediaAction(2);
                } else if (ACTION_UPDATE.equals(action)) {
                    String t = intent.getStringExtra("title");
                    String a = intent.getStringExtra("artist");
                    String alb = intent.getStringExtra("album");
                    String plyr = intent.getStringExtra("prevLyric");
                    String lyr = intent.getStringExtra("lyric");
                    String nlyr = intent.getStringExtra("nextLyric");
                    String cov = intent.getStringExtra("cover");
                    if (t != null) currentTitle = t;
                    if (a != null) currentArtist = a;
                    if (alb != null) currentAlbum = alb;
                    if (plyr != null) currentPrevLyric = plyr;
                    if (lyr != null) currentLyric = lyr;
                    if (nlyr != null) currentNextLyric = nlyr;
                    if (cov != null) currentCoverPath = cov;
                    isPlaying = intent.getBooleanExtra("playing", isPlaying);
                    isBuffering = intent.getBooleanExtra("buffering", isBuffering);
                    positionMs = intent.getLongExtra("posMs", positionMs);
                    durationMs = intent.getLongExtra("durMs", durationMs);
                    if (isPlaying) {
                        ensureAudioFocus();
                    }
                    refreshCoverBitmapIfNeeded();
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

            UpholdWidgetProvider.pushUpdate(
                this,
                currentTitle,
                currentArtist,
                currentLyric,
                isPlaying,
                cachedCoverBitmap
            );
        }

        return START_STICKY;
    }

    @Override
    public void onTaskRemoved(Intent rootIntent) {
        if (!isPlaying && !carConnected) {
            abandonAudioFocusIfHeld();
            stopForeground(true);
            stopSelf();
        }
        super.onTaskRemoved(rootIntent);
    }

    @Override
    public void onDestroy() {
        if (instance == this) {
            instance = null;
        }
        abandonAudioFocusIfHeld();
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
}
