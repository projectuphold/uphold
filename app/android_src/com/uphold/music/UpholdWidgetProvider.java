package com.uphold.music;

import android.app.PendingIntent;
import android.appwidget.AppWidgetManager;
import android.appwidget.AppWidgetProvider;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.LinearGradient;
import android.graphics.Paint;
import android.graphics.PorterDuff;
import android.graphics.PorterDuffXfermode;
import android.graphics.RadialGradient;
import android.graphics.Rect;
import android.graphics.RectF;
import android.graphics.Shader;
import android.os.Build;
import android.view.View;
import android.widget.RemoteViews;

public class UpholdWidgetProvider extends AppWidgetProvider {

    private static volatile String lastTitle = "UPHOLD";
    private static volatile String lastArtist = "Tap to open player";
    private static volatile String lastPrevLyric = "";
    private static volatile String lastLyric = "Synced lyrics appear here while playing";
    private static volatile String lastNextLyric = "";
    private static volatile boolean lastPlaying = false;
    private static volatile Bitmap lastCover = null;
    private static volatile Bitmap cachedRawCoverRef = null;
    private static volatile Bitmap cachedRoundedCover = null;
    private static volatile Bitmap cachedBgCard = null;
    private static volatile Bitmap cachedBgCoverRef = null;

    @Override
    public void onUpdate(Context context, AppWidgetManager appWidgetManager, int[] appWidgetIds) {
        for (int widgetId : appWidgetIds) {
            RemoteViews views = buildRemoteViews(
                context,
                lastTitle,
                lastArtist,
                lastPrevLyric,
                lastLyric,
                lastNextLyric,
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
        pushUpdate(context, title, artist, "", lyric, "", playing, cover);
    }

    public static synchronized void pushUpdate(
        Context context,
        String title,
        String artist,
        String prevLyric,
        String lyric,
        String nextLyric,
        boolean playing,
        Bitmap cover
    ) {
        if (context == null) return;
        lastTitle = (title != null && !title.isEmpty()) ? title : "UPHOLD";
        lastArtist = (artist != null && !artist.isEmpty()) ? artist : "UPHOLD";
        lastPrevLyric = prevLyric != null ? prevLyric.trim() : "";
        lastNextLyric = nextLyric != null ? nextLyric.trim() : "";

        if (lyric != null && !lyric.trim().isEmpty()) {
            lastLyric = lyric.trim();
        } else if ("UPHOLD".equals(lastTitle)) {
            lastLyric = "Synced lyrics appear here while playing";
            lastPrevLyric = "";
            lastNextLyric = "";
        } else {
            lastLyric = lastTitle + " — " + lastArtist;
            lastPrevLyric = "";
            lastNextLyric = "";
        }
        lastPlaying = playing;
        if (cover != null && !cover.isRecycled()) {
            lastCover = cover;
        } else if ("UPHOLD".equals(lastTitle)) {
            lastCover = null;
        }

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
                lastPrevLyric,
                lastLyric,
                lastNextLyric,
                lastPlaying,
                lastCover
            );
            mgr.updateAppWidget(ids, views);
        } catch (Throwable ignored) {}
    }

    private static int[] extractAmbientColors(Bitmap bmp) {
        if (bmp == null || bmp.isRecycled()) {
            return new int[]{Color.rgb(104, 68, 212), Color.rgb(42, 118, 214)};
        }
        int w = bmp.getWidth();
        int h = bmp.getHeight();
        int stepX = Math.max(1, w / 8);
        int stepY = Math.max(1, h / 8);
        int bestA = Color.rgb(104, 68, 212);
        int bestB = Color.rgb(42, 118, 214);
        int maxScore = -1;
        long rSum = 0, gSum = 0, bSum = 0, cnt = 0;

        for (int y = 0; y < h; y += stepY) {
            for (int x = 0; x < w; x += stepX) {
                int p = bmp.getPixel(x, y);
                int r = Color.red(p);
                int g = Color.green(p);
                int b = Color.blue(p);
                rSum += r;
                gSum += g;
                bSum += b;
                cnt++;
                int maxC = Math.max(r, Math.max(g, b));
                int minC = Math.min(r, Math.min(g, b));
                int sat = maxC - minC;
                int score = sat * 2 + maxC / 2;
                if (score > maxScore && maxC > 36) {
                    maxScore = score;
                    bestA = Color.rgb(r, g, b);
                }
            }
        }
        if (cnt > 0) {
            int ar = (int) (rSum / cnt);
            int ag = (int) (gSum / cnt);
            int ab = (int) (bSum / cnt);
            bestB = Color.rgb(
                Math.max(24, Math.min(220, ar)),
                Math.max(24, Math.min(220, ag)),
                Math.max(32, Math.min(230, ab))
            );
        }
        return new int[]{bestA, bestB};
    }

    private static Bitmap getOrBuildBgCard(Bitmap cover) {
        if (cachedBgCard != null && !cachedBgCard.isRecycled() && cachedBgCoverRef == cover) {
            return cachedBgCard;
        }
        int w = 560;
        int h = 360;
        float radius = 40f;
        Bitmap out = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888);
        Canvas c = new Canvas(out);

        Paint clipPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
        RectF rf = new RectF(0, 0, w, h);

        int[] cols = extractAmbientColors(cover);
        int c0 = cols[0];
        int c1 = cols[1];

        int bgStart = Color.argb(242, (Color.red(c0) * 38 + 16 * 62) / 100, (Color.green(c0) * 38 + 18 * 62) / 100, (Color.blue(c0) * 38 + 28 * 62) / 100);
        int bgEnd = Color.argb(246, (Color.red(c1) * 28 + 12 * 72) / 100, (Color.green(c1) * 28 + 13 * 72) / 100, (Color.blue(c1) * 28 + 22 * 72) / 100);

        clipPaint.setShader(new LinearGradient(0, 0, w, h, bgStart, bgEnd, Shader.TileMode.CLAMP));
        c.drawRoundRect(rf, radius, radius, clipPaint);

        Paint orbPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
        int glowA = Color.argb(95, Math.min(255, Color.red(c0) + 30), Math.min(255, Color.green(c0) + 30), Math.min(255, Color.blue(c0) + 30));
        orbPaint.setShader(new RadialGradient(w * 0.22f, h * 0.24f, w * 0.62f, glowA, Color.TRANSPARENT, Shader.TileMode.CLAMP));
        c.drawRoundRect(rf, radius, radius, orbPaint);

        int glowB = Color.argb(80, Math.min(255, Color.red(c1) + 25), Math.min(255, Color.green(c1) + 25), Math.min(255, Color.blue(c1) + 25));
        orbPaint.setShader(new RadialGradient(w * 0.80f, h * 0.82f, w * 0.60f, glowB, Color.TRANSPARENT, Shader.TileMode.CLAMP));
        c.drawRoundRect(rf, radius, radius, orbPaint);

        Paint glassSheen = new Paint(Paint.ANTI_ALIAS_FLAG);
        glassSheen.setShader(new LinearGradient(0, 0, 0, h * 0.45f, Color.argb(38, 255, 255, 255), Color.TRANSPARENT, Shader.TileMode.CLAMP));
        c.drawRoundRect(rf, radius, radius, glassSheen);

        Paint border = new Paint(Paint.ANTI_ALIAS_FLAG);
        border.setStyle(Paint.Style.STROKE);
        border.setStrokeWidth(2.2f);
        border.setShader(new LinearGradient(0, 0, 0, h, Color.argb(96, 255, 255, 255), Color.argb(26, 255, 255, 255), Shader.TileMode.CLAMP));
        c.drawRoundRect(new RectF(1.5f, 1.5f, w - 1.5f, h - 1.5f), radius - 1.5f, radius - 1.5f, border);

        cachedBgCoverRef = cover;
        cachedBgCard = out;
        return out;
    }

    private static Bitmap getOrBuildRoundedCover(Bitmap src) {
        if (src == null || src.isRecycled()) return null;
        if (cachedRoundedCover != null && !cachedRoundedCover.isRecycled() && cachedRawCoverRef == src) {
            return cachedRoundedCover;
        }
        int sz = 192;
        Bitmap out = Bitmap.createBitmap(sz, sz, Bitmap.Config.ARGB_8888);
        Canvas c = new Canvas(out);
        Paint p = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);
        RectF rf = new RectF(0, 0, sz, sz);
        c.drawRoundRect(rf, 28f, 28f, p);
        p.setXfermode(new PorterDuffXfermode(PorterDuff.Mode.SRC_IN));
        Rect srcRect = new Rect(0, 0, src.getWidth(), src.getHeight());
        c.drawBitmap(src, srcRect, rf, p);
        p.setXfermode(null);
        p.setStyle(Paint.Style.STROKE);
        p.setStrokeWidth(2f);
        p.setColor(Color.argb(64, 255, 255, 255));
        c.drawRoundRect(new RectF(1f, 1f, sz - 1f, sz - 1f), 27f, 27f, p);
        cachedRawCoverRef = src;
        cachedRoundedCover = out;
        return out;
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
        String prevLyric,
        String lyric,
        String nextLyric,
        boolean playing,
        Bitmap cover
    ) {
        RemoteViews views = new RemoteViews(ctx.getPackageName(), R.layout.uphold_widget);
        views.setTextViewText(R.id.widget_title, title);
        views.setTextViewText(R.id.widget_artist, artist);
        views.setTextViewText(R.id.widget_badge, playing ? "LIVE" : "UPHOLD");

        if (prevLyric != null && !prevLyric.isEmpty()) {
            views.setViewVisibility(R.id.widget_lyric_prev, View.VISIBLE);
            views.setTextViewText(R.id.widget_lyric_prev, prevLyric);
        } else {
            views.setViewVisibility(R.id.widget_lyric_prev, View.GONE);
        }

        views.setTextViewText(R.id.widget_lyric, lyric);

        if (nextLyric != null && !nextLyric.isEmpty()) {
            views.setViewVisibility(R.id.widget_lyric_next, View.VISIBLE);
            views.setTextViewText(R.id.widget_lyric_next, nextLyric);
        } else {
            views.setViewVisibility(R.id.widget_lyric_next, View.GONE);
        }

        try {
            views.setImageViewBitmap(R.id.widget_bg_img, getOrBuildBgCard(cover));
        } catch (Throwable ignored) {}

        Bitmap roundedArt = getOrBuildRoundedCover(cover);
        if (roundedArt != null) {
            views.setImageViewBitmap(R.id.widget_art, roundedArt);
        } else {
            views.setImageViewResource(R.id.widget_art, R.mipmap.ic_launcher);
        }

        views.setImageViewResource(
            R.id.widget_play,
            playing ? R.drawable.ic_widget_pause : R.drawable.ic_widget_play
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