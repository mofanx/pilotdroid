package com.pilotdroid.ocrharness;

import android.app.Activity;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.Rect;
import android.graphics.Typeface;
import android.os.Bundle;
import android.util.Log;
import android.view.View;
import android.view.WindowManager;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.File;
import java.io.FileWriter;
import java.util.Random;

/**
 * OCR harness: canvas direct-rendered text scene, parameterized via intent extras.
 * Zero a11y-readable content (text drawn as pixels, view exposes no semantics).
 * Ground truth written to <external-files>/harness_gt.json after first draw.
 *
 * Extras: seed(int) stroke(float px) noise(int 0..2) size(int sp) contrast(int 0/1)
 */
public class HarnessActivity extends Activity {
    private static final String TAG = "OCRH";

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_FULLSCREEN);
        int seed = getIntent().getIntExtra("seed", 1);
        float stroke = getIntent().getFloatExtra("stroke", 3f);
        int noise = getIntent().getIntExtra("noise", 1);
        int sizeSp = getIntent().getIntExtra("size", 48);
        int contrast = getIntent().getIntExtra("contrast", 0);
        setContentView(new HarnessView(this, seed, stroke, noise, sizeSp, contrast));
    }

    static class HarnessView extends View {
        private final int seed, noise, sizeSp, contrast;
        private final float stroke;
        private final Typeface qingke, kuaile;
        private boolean gtWritten = false;
        // 盲驾闭环:menu 项命中表(首绘后不变——rnd 按 seed 确定性重放)
        private final java.util.ArrayList<Rect> hitRects = new java.util.ArrayList<>();
        private final java.util.ArrayList<String> hitTexts = new java.util.ArrayList<>();
        private String tapped = null;

        // menu-like items (clickable role) + noise items
        private static final String[] MENU = {"开始游戏", "继续冒险", "设置", "商店", "背包", "退出"};
        private static final String[] NOISE = {"Lv.99", "HP 8888/8888", "x5", "2025", "VIP6", "+1024", "第3关", "SSS"};

        HarnessView(android.content.Context ctx, int seed, float stroke, int noise, int sizeSp, int contrast) {
            super(ctx);
            this.seed = seed; this.stroke = stroke; this.noise = noise;
            this.sizeSp = sizeSp; this.contrast = contrast;
            qingke = Typeface.createFromAsset(ctx.getAssets(), "fonts/ZcoolQingKeHuangYou.ttf");
            kuaile = Typeface.createFromAsset(ctx.getAssets(), "fonts/ZcoolKuaiLe.ttf");
        }

        @Override
        protected void onDraw(Canvas canvas) {
            super.onDraw(canvas);
            int W = getWidth(), H = getHeight();
            Random rnd = new Random(seed * 7919L);

            // background by noise level
            if (noise == 0) {
                canvas.drawColor(Color.rgb(24, 26, 38));
            } else if (noise == 1) {
                canvas.drawColor(Color.rgb(30, 34, 58));
                Paint bp = new Paint();
                for (int i = 0; i < 8; i++) {
                    bp.setColor(Color.HSVToColor(90, new float[]{rnd.nextFloat() * 360, 0.5f, 0.45f}));
                    bp.setAlpha(110);
                    canvas.drawCircle(rnd.nextInt(W), rnd.nextInt(H), 150 + rnd.nextInt(350), bp);
                }
            } else {
                canvas.drawColor(Color.rgb(52, 30, 60));
                Paint bp = new Paint();
                for (int i = 0; i < 14; i++) {
                    bp.setColor(Color.HSVToColor(new float[]{rnd.nextFloat() * 360, 0.7f, 0.6f}));
                    bp.setAlpha(140);
                    canvas.drawCircle(rnd.nextInt(W), rnd.nextInt(H), 60 + rnd.nextInt(280), bp);
                }
                for (int i = 0; i < 400; i++) {  // particle noise
                    bp.setColor(Color.WHITE); bp.setAlpha(30 + rnd.nextInt(80));
                    canvas.drawCircle(rnd.nextInt(W), rnd.nextInt(H), 1 + rnd.nextInt(4), bp);
                }
            }

            JSONArray items = new JSONArray();
            try {
                float density = getResources().getDisplayMetrics().density;
                float px = sizeSp * density;
                // menu items: vertical list, center-ish left aligned
                int nMenu = 4 + rnd.nextInt(3);
                float y = H * 0.18f;
                float step = px * 1.9f;
                for (int i = 0; i < nMenu; i++) {
                    String t = MENU[rnd.nextInt(MENU.length)];
                    Typeface face = rnd.nextBoolean() ? qingke : kuaile;
                    float x = W * (0.10f + rnd.nextFloat() * 0.15f);
                    float rot = (rnd.nextFloat() - 0.5f) * 6f;
                    drawTextItem(canvas, items, t, x, y, px, face, stroke, rot, contrast, rnd, "menu");
                    y += step * (0.85f + rnd.nextFloat() * 0.4f);
                }
                // noise items scattered
                int nNoise = 3 + rnd.nextInt(4);
                for (int i = 0; i < nNoise; i++) {
                    String t = NOISE[rnd.nextInt(NOISE.length)];
                    float x = rnd.nextFloat() * W * 0.75f + W * 0.05f;
                    float yy = rnd.nextFloat() * H * 0.85f + H * 0.05f;
                    float npx = px * (0.45f + rnd.nextFloat() * 0.5f);
                    drawTextItem(canvas, items, t, x, yy, npx, qingke, stroke * 0.6f,
                            (rnd.nextFloat() - 0.5f) * 15f, contrast, rnd, "noise");
                }
            } catch (Exception e) {
                Log.e(TAG, "draw error", e);
            }

            // 盲驾视觉反馈:命中菜单项后画横幅——纯 canvas,
            // 零 a11y,只能被 OCR 感知链读到(闭环验证点)
            if (tapped != null) {
                float density2 = getResources().getDisplayMetrics().density;
                Paint fp = new Paint(Paint.ANTI_ALIAS_FLAG);
                fp.setTypeface(kuaile);
                fp.setTextSize(28 * density2);
                fp.setColor(Color.WHITE);
                Paint sp2 = new Paint(fp);
                sp2.setStyle(Paint.Style.STROKE);
                sp2.setStrokeWidth(3 * density2);
                sp2.setColor(Color.rgb(10, 10, 30));
                String fb = "hit:" + tapped;
                float fx = W * 0.10f, fy = H * 0.94f;
                canvas.drawText(fb, fx, fy, sp2);
                canvas.drawText(fb, fx, fy, fp);
            }

            if (!gtWritten && W > 0) {
                gtWritten = true;
                writeGt(items, W, H);
            }
        }

        private void drawTextItem(Canvas canvas, JSONArray items, String text, float x, float y,
                                  float px, Typeface face, float strokeW, float rot, int contrast,
                                  Random rnd, String role) throws Exception {
            Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG);
            fill.setTypeface(face);
            fill.setTextSize(px);
            Paint strokeP = new Paint(fill);
            strokeP.setStyle(Paint.Style.STROKE);
            strokeP.setStrokeWidth(strokeW * getResources().getDisplayMetrics().density * 0.5f);
            strokeP.setStrokeJoin(Paint.Join.ROUND);

            int fillColor, strokeColor;
            if (contrast == 0) {  // high contrast: bright fill, dark stroke
                fillColor = Color.HSVToColor(new float[]{rnd.nextFloat() * 60 + 30, 0.9f, 1.0f}); // yellow-orange range
                strokeColor = Color.rgb(20, 10, 40);
            } else {  // low contrast: muted similar tones
                fillColor = Color.HSVToColor(new float[]{200 + rnd.nextFloat() * 60, 0.4f, 0.55f});
                strokeColor = Color.HSVToColor(new float[]{200 + rnd.nextFloat() * 60, 0.5f, 0.38f});
            }
            fill.setColor(fillColor);
            strokeP.setColor(strokeColor);

            // shadow layer (game-style)
            Paint shadow = new Paint(fill);
            shadow.setColor(Color.BLACK);
            shadow.setAlpha(160);

            canvas.save();
            canvas.rotate(rot, x, y);
            float sx = x + px * 0.05f, sy = y + px * 0.05f;
            canvas.drawText(text, sx, sy, shadow);
            if (strokeW > 0.1f) canvas.drawText(text, x, y, strokeP);
            canvas.drawText(text, x, y, fill);
            canvas.restore();

            // ground truth bounds: measure incl stroke expansion
            Rect bounds = new Rect();
            fill.getTextBounds(text, 0, text.length(), bounds);
            int pad = (int) (strokeP.getStrokeWidth() / 2 + px * 0.06);
            JSONObject it = new JSONObject();
            it.put("text", text);
            it.put("role", role);
            it.put("x0", (int) (x + bounds.left) - pad);
            it.put("y0", (int) (y + bounds.top) - pad);
            it.put("x1", (int) (x + bounds.right) + pad);
            it.put("y1", (int) (y + bounds.bottom) + pad);
            it.put("sizeSp", px / getResources().getDisplayMetrics().density);
            it.put("font", face == qingke ? "qingke" : "kuaile");
            items.put(it);
            if (role.equals("menu")) {
                Rect hr = new Rect((int)(x + bounds.left) - pad, (int)(y + bounds.top) - pad,
                                   (int)(x + bounds.right) + pad, (int)(y + bounds.bottom) + pad);
                int[] loc2 = new int[2];
                getLocationOnScreen(loc2);
                // 命中表用 view 局部坐标——MotionEvent 同坐标系
                hitRects.add(hr);
                hitTexts.add(text);
            }
        }

        @Override
        public boolean onTouchEvent(android.view.MotionEvent ev) {
            if (ev.getAction() == android.view.MotionEvent.ACTION_DOWN) {
                int tx = (int) ev.getX(), ty = (int) ev.getY();
                for (int i = hitRects.size() - 1; i >= 0; i--) {
                    if (hitRects.get(i).contains(tx, ty)) {
                        tapped = hitTexts.get(i);
                        invalidate();
                        // 横幅 2.5s 过期(§77 复核:永驻残留污染盲驾证据链——
                        // run N+1 可能读到 run N 的残留横幅)。真实游戏反馈
                        // 亦有时效,过期机制贴近生态。
                        postDelayed(new Runnable() {
                            public void run() {
                                tapped = null;
                                invalidate();
                            }
                        }, 2500);
                        return true;
                    }
                }
            }
            return true;
        }

        private void writeGt(JSONArray items, int W, int H) {
            int[] loc = new int[2];
            getLocationOnScreen(loc);
            int ox = loc[0], oy = loc[1];
            try {
                for (int i = 0; i < items.length(); i++) {
                    JSONObject it = items.getJSONObject(i);
                    it.put("x0", it.getInt("x0") + ox);
                    it.put("x1", it.getInt("x1") + ox);
                    it.put("y0", it.getInt("y0") + oy);
                    it.put("y1", it.getInt("y1") + oy);
                }
            } catch (Exception e) { Log.e(TAG, "offset err", e); }
            try {
                JSONObject root = new JSONObject();
                root.put("w", W); root.put("h", H);
                root.put("seed", seed); root.put("stroke", stroke);
                root.put("noise", noise); root.put("sizeSp", sizeSp);
                root.put("contrast", contrast);
                root.put("offX", ox); root.put("offY", oy);
                root.put("items", items);
                File dir = getContext().getExternalFilesDir(null);
                File f = new File(dir, "harness_gt.json");
                FileWriter w = new FileWriter(f);
                w.write(root.toString());
                w.close();
                Log.i(TAG, "GT_WRITTEN " + f.getAbsolutePath());
            } catch (Exception e) {
                Log.e(TAG, "gt write error", e);
            }
        }
    }
}
