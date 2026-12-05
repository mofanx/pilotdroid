// VD-key生产力化proof:back/confirm/dismiss导航链完成真实任务(设置项进出)+逐级UI态变自采样+墙钟
import android.graphics.SurfaceTexture;
import android.hardware.display.DisplayManager;
import android.os.SystemClock;
import android.view.Display;
import android.view.InputEvent;
import android.view.KeyEvent;
import android.view.Surface;
import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.lang.reflect.Method;

public final class VdNav {
    static Object im; static Method inject; static Method setDid; static int did;
    static final class FakeContext extends android.content.ContextWrapper {
        FakeContext(android.content.Context base) { super(base); }
        @Override public String getPackageName() { return "com.android.shell"; }
        @Override public String getOpPackageName() { return "com.android.shell"; }
    }
    static void keypair(int code) throws Exception {
        for (int action : new int[]{KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP}) {
            long now = SystemClock.uptimeMillis();
            KeyEvent ke = new KeyEvent(now, now, action, code, 0, 0, -1, 0, 0, 0x101);
            setDid.invoke(ke, did);
            Object rc = inject.invoke(im, ke, 0);
            System.out.println("  key code=" + code + " action=" + action + " rc=" + rc);
            Thread.sleep(80);
        }
    }
    static void sample(String tag) {
        try {
            Process p = Runtime.getRuntime().exec(new String[]{"sh","-c",
              "dumpsys activity activities 2>/dev/null | grep -iE 'topResumedActivity|ResumedActivity' | head -3"});
            BufferedReader r = new BufferedReader(new InputStreamReader(p.getInputStream()));
            StringBuilder sb = new StringBuilder();
            String line; while ((line = r.readLine()) != null) sb.append(line.trim()).append(" ## ");
            p.waitFor();
            System.out.println("SAMPLE[" + tag + "]: " + sb);
        } catch (Exception e) { System.out.println("SAMPLE[" + tag + "]-ERR " + e); }
        System.out.flush();
    }
    public static void main(String[] args) {
      try {
        long t0 = SystemClock.uptimeMillis();
        Class.forName("android.os.Looper").getDeclaredMethod("prepareMainLooper").invoke(null);
        int w = 720, h = 1280, dpi = 240;
        Class<?> at = Class.forName("android.app.ActivityThread");
        Object thread = at.getDeclaredMethod("systemMain").invoke(null);
        Object ctx = new FakeContext((android.content.Context) at.getDeclaredMethod("getSystemContext").invoke(thread));
        Class<?> dmClass = Class.forName("android.hardware.display.DisplayManager");
        java.lang.reflect.Constructor<?> ctor = dmClass.getDeclaredConstructor(android.content.Context.class);
        ctor.setAccessible(true);
        Object dm = ctor.newInstance(ctx);
        SurfaceTexture st = new SurfaceTexture(0); st.setDefaultBufferSize(w, h);
        Surface surface = new Surface(st);
        int sdk = android.os.Build.VERSION.SDK_INT;
        int flags = 1|2|8|(1<<6)|(1<<7);
        if (sdk >= 33) flags |= (1<<10)|(1<<11)|(1<<12)|(1<<13);
        if (sdk >= 34) flags |= (1<<14)|(1<<15);
        Method cvd = dmClass.getDeclaredMethod("createVirtualDisplay", String.class, int.class, int.class, int.class, Surface.class, int.class);
        cvd.setAccessible(true);
        Object vd = cvd.invoke(dm, "vdnav", w, h, dpi, surface, flags);
        Method getDisplay = vd.getClass().getDeclaredMethod("getDisplay");
        getDisplay.setAccessible(true);
        did = ((Display) getDisplay.invoke(vd)).getDisplayId();
        System.out.println("NAV-VD-ID=" + did);
        im = Class.forName("android.hardware.input.InputManager").getDeclaredMethod("getInstance").invoke(null);
        inject = im.getClass().getMethod("injectInputEvent", InputEvent.class, int.class);
        setDid = Class.forName("android.view.InputEvent").getDeclaredMethod("setDisplayId", int.class);
        setDid.setAccessible(true);
        // 清污:强停settings复位
        Runtime.getRuntime().exec(new String[]{"sh","-c","am force-stop com.android.settings"}).waitFor();
        Thread.sleep(500);
        Runtime.getRuntime().exec(new String[]{"sh","-c","am start --display " + did + " -n com.android.settings/.Settings"}).waitFor();
        Thread.sleep(7000);
        sample("STAGE0-settings-main");
        // confirm链:DPAD下移聚焦+CENTER进入子页
        System.out.println("CHAIN-CONFIRM: DPAD_DOWN x4 + CENTER");
        for (int i = 0; i < 4; i++) { keypair(KeyEvent.KEYCODE_DPAD_DOWN); Thread.sleep(250); }
        keypair(KeyEvent.KEYCODE_DPAD_CENTER);
        Thread.sleep(2500);
        sample("STAGE1-after-center");
        // dismiss链:BACK返回
        System.out.println("CHAIN-DISMISS: BACK");
        keypair(KeyEvent.KEYCODE_BACK);
        Thread.sleep(2000);
        sample("STAGE2-after-back1");
        System.out.println("CHAIN-BACK2: exit");
        keypair(KeyEvent.KEYCODE_BACK);
        Thread.sleep(2000);
        sample("STAGE3-after-back2");
        long t1 = SystemClock.uptimeMillis();
        System.out.println("NAV-WALLCLOCK-MS=" + (t1 - t0));
        System.out.flush();
        Thread.sleep(15000); // host旁证窗
      } catch (Exception e) { System.out.println("NAV-ERR: " + e); e.printStackTrace(); }
    }
}
