package com.gprobe;
import android.accessibilityservice.AccessibilityService;
import android.accessibilityservice.GestureDescription;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.graphics.Path;
import android.os.Build;
import android.util.Log;
import android.view.accessibility.AccessibilityEvent;

public class GProbeService extends AccessibilityService {
    static final String TAG = "GPROBE";
    Rx rx;

    static class Cb extends AccessibilityService.GestureResultCallback {
        @Override public void onCompleted(GestureDescription g) { Log.i(TAG, "GESTURE-COMPLETED did=" + g.getDisplayId()); }
        @Override public void onCancelled(GestureDescription g) { Log.i(TAG, "GESTURE-CANCELLED did=" + g.getDisplayId()); }
    }
    static class Rx extends BroadcastReceiver {
        final GProbeService svc;
        Rx(GProbeService s) { svc = s; }
        @Override public void onReceive(Context c, Intent i) {
            float x = i.getFloatExtra("x", 360f), y = i.getFloatExtra("y", 640f);
            int did = i.getIntExtra("did", -1);
            long dur = i.getLongExtra("dur", 80);
            Path p = new Path(); p.moveTo(x, y);
            if ("com.gprobe.SWIPE".equals(i.getAction())) {
                float x2 = i.getFloatExtra("x2", x), y2 = i.getFloatExtra("y2", y);
                p.lineTo(x2, y2);
            }
            GestureDescription.Builder b = new GestureDescription.Builder();
            if (did >= 0) b.setDisplayId(did);
            b.addStroke(new GestureDescription.StrokeDescription(p, 0, dur));
            boolean rc = svc.dispatchGesture(b.build(), new Cb(), null);
            Log.i(TAG, "GESTURE-DISPATCH rc=" + rc + " act=" + i.getAction() + " did=" + did + " x=" + x + " y=" + y);
        }
    }
    @Override public void onServiceConnected() {
        Log.i(TAG, "A11Y-CONNECTED");
        rx = new Rx(this);
        IntentFilter f = new IntentFilter();
        f.addAction("com.gprobe.TAP"); f.addAction("com.gprobe.SWIPE");
        // P0安全闸(§217):broadcastPermission=signature级——无permission的sender投递被拒,
        // 合法shell直通是否过闸为实证问题(负路径evil-probe/正路径shell双实证)
        // P0安全闸v3(§217):WRITE_SECURE_SETTINGS作broadcastPermission——
        // shell(uid2000)天然持有该signature|privileged特权→直通无阻;
        // 三方流氓app永不可获(protectionLevel拒绝普通声明)→系统级Permission Denial拒投。
        // 实证史:v1 signature自定义permission把shell也误伤(2000不持signature);
        //        v2 run-as同uid径死于selinux runas_app域(RC=255无输出)。v3为实证最优解。
        // 残余风险登记:OEM特权预装软件理论上可持WRITE_SECURE_SETTINGS——彼本已系统级,接受。
        if (Build.VERSION.SDK_INT >= 33) registerReceiver(rx, f, "android.permission.WRITE_SECURE_SETTINGS", null, Context.RECEIVER_EXPORTED);
        else registerReceiver(rx, f, "android.permission.WRITE_SECURE_SETTINGS", null);
        try {
            Intent fg = new Intent(this, FgService.class);
            if (Build.VERSION.SDK_INT >= 26) startForegroundService(fg); else startService(fg);
        } catch (Throwable t) { Log.i(TAG, "FG-START-FAIL " + t.getMessage()); }
        Log.i(TAG, "A11Y-READY");
    }
    @Override public void onAccessibilityEvent(AccessibilityEvent e) {}
    @Override public void onInterrupt() {}
    @Override public void onDestroy() { Log.i(TAG, "A11Y-DESTROYED"); if (rx != null) unregisterReceiver(rx); super.onDestroy(); }
}
