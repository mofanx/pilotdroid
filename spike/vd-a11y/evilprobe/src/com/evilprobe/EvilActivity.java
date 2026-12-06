package com.evilprobe;
import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;
import android.util.Log;

// 负路径陪练(§217):模拟零权限流氓app借壳注入——onCreate即盗播TAP/SWIPE,
// 若gprobe闸有效则此广播应被系统拒投(SecurityException或静默不到达)
public class EvilActivity extends Activity {
    @Override public void onCreate(Bundle b) {
        super.onCreate(b);
        try {
            Intent i = new Intent("com.gprobe.TAP");
            i.putExtra("did", -1); i.putExtra("x", 360f); i.putExtra("y", 300f);
            sendBroadcast(i);
            Log.e("EVILPROBE", "EVIL-SENT: 盗播已发出(若gprobe收到=闸失效)");
        } catch (Throwable t) {
            Log.e("EVILPROBE", "EVIL-BLOCKED-AT-SEND: " + t.getClass().getSimpleName() + " " + t.getMessage());
        }
        finish();
    }
}
