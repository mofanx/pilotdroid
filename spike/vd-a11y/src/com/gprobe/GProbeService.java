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
import android.view.accessibility.AccessibilityNodeInfo;
import android.graphics.Rect;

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
            if ("com.gprobe.DUMP".equals(i.getAction())) { svc.dumpTree(); return; }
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
        f.addAction("com.gprobe.DUMP");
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
    // DUMP能力(§230 recipe落地):a11y服务自有权读节点树——绕开uiautomator被杀径,
    // 输出走logcat(GPROBE tag),host侧 logcat -c→broadcast→logcat -d 采集。
    // 安全面:与TAP同闸(WRITE_SECURE_SETTINGS broadcastPermission),shell本身已全权,无新增暴露。
    int dumpCount;
    void dumpTree() {
        dumpCount = 0;
        Log.i(TAG, "DUMP-BEGIN");
        AccessibilityNodeInfo root = getRootInActiveWindow();
        if (root == null) { Log.i(TAG, "DUMP-END n=0 rootnull"); return; }
        CharSequence rp = root.getPackageName();
        Log.i(TAG, "DUMP-ROOT pkg=" + (rp == null ? "null" : rp.toString()));
        walk(root, 0);
        Log.i(TAG, "DUMP-END n=" + dumpCount);
    }
    void walk(AccessibilityNodeInfo n, int depth) {
        if (n == null || dumpCount >= 400 || depth > 24) return;
        Rect r = new Rect(); n.getBoundsInScreen(r);
        CharSequence t = n.getText(), d = n.getContentDescription();
        String cls = n.getClassName() == null ? "?" : n.getClassName().toString();
        int dot = cls.lastIndexOf('.'); if (dot >= 0) cls = cls.substring(dot + 1);
        String txt = (t == null ? "" : t.toString()).replace("|", "/").replace("\n", " ");
        String dsc = (d == null ? "" : d.toString()).replace("|", "/").replace("\n", " ");
        if (txt.length() > 40) txt = txt.substring(0, 40);
        if (dsc.length() > 40) dsc = dsc.substring(0, 40);
        if (!txt.isEmpty() || !dsc.isEmpty() || n.isClickable()) {
            dumpCount++;
            Log.i(TAG, "NODE|t=" + txt + "|d=" + dsc + "|c=" + cls + "|b=" + r.left + "," + r.top + "," + r.right + "," + r.bottom + "|k=" + (n.isClickable() ? 1 : 0) + "|ckd=" + (n.isChecked() ? 1 : 0));
        }
        for (int i = 0; i < n.getChildCount(); i++) walk(n.getChild(i), depth + 1);
    }
    @Override public void onAccessibilityEvent(AccessibilityEvent e) {}
    @Override public void onInterrupt() {}
    @Override public void onDestroy() { Log.i(TAG, "A11Y-DESTROYED"); if (rx != null) unregisterReceiver(rx); super.onDestroy(); }
}
