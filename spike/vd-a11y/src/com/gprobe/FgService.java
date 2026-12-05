package com.gprobe;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.Service;
import android.content.Intent;
import android.os.Build;
import android.os.IBinder;
import android.util.Log;

public class FgService extends Service {
    static final String CH = "vdcompanion";
    @Override public int onStartCommand(Intent i, int flags, int startId) {
        if (Build.VERSION.SDK_INT >= 26) {
            NotificationManager nm = getSystemService(NotificationManager.class);
            nm.createNotificationChannel(new NotificationChannel(CH, "VD伴生", NotificationManager.IMPORTANCE_LOW));
            Notification n = new Notification.Builder(this, CH)
                .setContentTitle("VD伴生自动化在岗")
                .setContentText("手势中继服务存活——shell广播驱动,授权一次全程自动")
                .setSmallIcon(android.R.drawable.ic_menu_compass)
                .setOngoing(true).build();
            try { startForeground(7101, n); Log.i("GPROBE", "FG-NOTIFY-UP"); }
            catch (Throwable t) { Log.i("GPROBE", "FG-FAIL " + t.getMessage()); }
        }
        return START_STICKY;
    }
    @Override public IBinder onBind(Intent i) { return null; }
}
