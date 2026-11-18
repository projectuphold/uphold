package com.uphold.music;

import android.app.PendingIntent;
import android.appwidget.AppWidgetManager;
import android.appwidget.AppWidgetProvider;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.graphics.Bitmap;
import android.os.Build;
import android.widget.RemoteViews;

public class UpholdWidgetProvider extends AppWidgetProvider {

    private static volatile String lastTitle = "UPHOLD";
    private static volatile String lastArtist = "Tap to open player";
    private static volatile String lastLyric = "Synced lyrics appear here while playing";
    private static volatile boolean lastPlaying = false;
    private static volatile Bitmap lastCover = null;

    @Override
    public void onUpdate(Context context, AppWidgetManager appWidgetManager, int[] appWidgetIds) {
        for (int widgetId : appWidgetIds) {
            RemoteViews views = buildRemoteViews(
                context,
                lastTitle,
                lastArtist,
                lastLyric,
                lastPlaying,
                lastCover
            );
            appWidgetManager.updateAppWidget(widgetId, views);
        }
    }

    public static void pushUpdate(
        Context context,
        String title,
        String artist,
        String lyric,
        boolean playing,
        Bitmap cover
    ) {
        if (context == null) return;
        lastTitle = (title != null && !title.isEmpty()) ? title : "UPHOLD";
        lastArtist = (artist != null && !artist.isEmpty()) ? artist : "UPHOLD";
        if (lyric != null && !lyric.trim().isEmpty()) {
            lastLyric = lyric.trim();
        } else if ("UPHOLD".equals(lastTitle)) {
            lastLyric = "Synced lyrics appear here while playing";
        } else {
            lastLyric = lastTitle + " — " + lastArtist;
        }
        lastPlaying = playing;
        lastCover = cover;

        try {
            AppWidgetManager mgr = AppWidgetManager.getInstance(context);
            if (mgr == null) return;
            ComponentName cn = new ComponentName(context, UpholdWidgetProvider.class);
            int[] ids = mgr.getAppWidgetIds(cn);
            if (ids == null || ids.length == 0) return;
            RemoteViews views = buildRemoteViews(
                context,
                lastTitle,
                lastArtist,
                lastLyric,
                lastPlaying,
                lastCover
            );
            mgr.updateAppWidget(ids, views);
        } catch (Throwable ignored) {}
    }

    private static PendingIntent serviceActionIntent(Context ctx, String action, int reqCode) {
        Intent i = new Intent(ctx, UpholdMediaService.class);
        i.setAction(action);
        int flags = PendingIntent.FLAG_UPDATE_CURRENT;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            flags |= PendingIntent.FLAG_IMMUTABLE;
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            return PendingIntent.getForegroundService(ctx, reqCode, i, flags);
        }
        return PendingIntent.getService(ctx, reqCode, i, flags);
    }

    private static PendingIntent openAppIntent(Context ctx) {
        Intent open = new Intent(ctx, UpholdActivity.class);
        open.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_SINGLE_TOP | Intent.FLAG_ACTIVITY_CLEAR_TOP);
        int flags = PendingIntent.FLAG_UPDATE_CURRENT;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            flags |= PendingIntent.FLAG_IMMUTABLE;
        }
        return PendingIntent.getActivity(ctx, 200, open, flags);
    }

    private static RemoteViews buildRemoteViews(
        Context ctx,
        String title,
        String artist,
        String lyric,
        boolean playing,
        Bitmap cover
    ) {
        RemoteViews views = new RemoteViews(ctx.getPackageName(), R.layout.uphold_widget);
        views.setTextViewText(R.id.widget_title, title);
        views.setTextViewText(R.id.widget_artist, artist);
        views.setTextViewText(R.id.widget_lyric, lyric);

        if (cover != null && !cover.isRecycled()) {
            views.setImageViewBitmap(R.id.widget_art, cover);
        } else {
            views.setImageViewResource(R.id.widget_art, R.mipmap.ic_launcher);
        }

        views.setImageViewResource(
            R.id.widget_play,
            playing ? android.R.drawable.ic_media_pause : android.R.drawable.ic_media_play
        );

        views.setOnClickPendingIntent(R.id.widget_root, openAppIntent(ctx));
        views.setOnClickPendingIntent(
            R.id.widget_prev,
            serviceActionIntent(ctx, UpholdMediaService.ACTION_PREV, 201)
        );
        views.setOnClickPendingIntent(
            R.id.widget_play,
            serviceActionIntent(ctx, UpholdMediaService.ACTION_PLAY_PAUSE, 202)
        );
        views.setOnClickPendingIntent(
            R.id.widget_next,
            serviceActionIntent(ctx, UpholdMediaService.ACTION_NEXT, 203)
        );
        return views;
    }
}
