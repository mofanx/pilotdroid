package com.gprobe;
import android.app.Activity;
import android.content.Intent;
import android.graphics.Color;
import android.os.Bundle;
import android.provider.Settings;
import android.text.TextUtils;
import android.view.Gravity;
import android.view.View;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.TextView;

public class MainActivity extends Activity {
    TextView status;
    boolean a11yOn() {
        String s = Settings.Secure.getString(getContentResolver(), "enabled_accessibility_services");
        return s != null && s.contains("com.gprobe/.GProbeService");
    }
    @Override protected void onResume() { super.onResume(); refresh(); }
    void refresh() {
        boolean on = a11yOn();
        status.setText(on ? "✓ 无障碍服务已授权——伴生自动化在岗\nshell广播即可驱动:com.gprobe.TAP/SWIPE"
                          : "✗ 无障碍服务未授权——点击下方按钮一键跳转授权页");
        status.setTextColor(on ? Color.parseColor("#1a7f37") : Color.parseColor("#cf222e"));
    }
    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        LinearLayout ll = new LinearLayout(this);
        ll.setOrientation(LinearLayout.VERTICAL);
        ll.setGravity(Gravity.CENTER_HORIZONTAL);
        int pad = (int)(24 * getResources().getDisplayMetrics().density);
        ll.setPadding(pad, pad, pad, pad);
        TextView title = new TextView(this);
        title.setText("VD伴生自动化(spike测试功能)");
        title.setTextSize(20); title.setGravity(Gravity.CENTER);
        status = new TextView(this);
        status.setTextSize(15); status.setGravity(Gravity.CENTER);
        status.setPadding(0, pad, 0, pad);
        Button btn = new Button(this);
        btn.setText("打开无障碍设置(一键授权)");
        btn.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) { startActivity(new Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS)); }
        });
        TextView guide = new TextView(this);
        guide.setText("\n授权步骤:\n1. 点上方按钮跳转无障碍设置\n2. 找到「VD伴生自动化(spike)」\n3. 打开开关并确认\n\n之后无需任何手动操作——自动化经shell广播全程驱动");
        guide.setTextSize(13);
        ll.addView(title); ll.addView(status); ll.addView(btn); ll.addView(guide);
        setContentView(ll);
    }
}
