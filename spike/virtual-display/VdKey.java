// VD touch命中决定性实验:建VD→am上settings→MotionEvent displayId定向tap→留窗
import android.graphics.SurfaceTexture;
import android.hardware.display.DisplayManager;
import android.os.SystemClock;
import android.view.Display;
import android.view.InputEvent;
import android.view.MotionEvent;
import android.view.KeyEvent;
import android.view.Surface;
import java.lang.reflect.Method;

public final class VdKey {
    static final class FakeContext extends android.content.ContextWrapper {
        FakeContext(android.content.Context base) { super(base); }
        @Override public String getPackageName() { return "com.android.shell"; }
        @Override public String getOpPackageName() { return "com.android.shell"; }
    }
    public static void main(String[] args) {
      try {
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
        int flags = 1|2|8|(1<<6)|(1<<7); // PUBLIC|PRESENTATION|OWN_CONTENT_ONLY|SUPPORTS_TOUCH|ROTATES_WITH_CONTENT
        if (sdk >= 33) flags |= (1<<10)|(1<<11)|(1<<12)|(1<<13); // TRUSTED|OWN_DISPLAY_GROUP|ALWAYS_UNLOCKED|TOUCH_FEEDBACK_DISABLED
        if (sdk >= 34) flags |= (1<<14)|(1<<15); // OWN_FOCUS|DEVICE_DISPLAY_GROUP
        System.out.println("HIT-FLAGS sdk=" + sdk + " flags=" + flags);
        Method cvd = dmClass.getDeclaredMethod("createVirtualDisplay", String.class, int.class, int.class, int.class, Surface.class, int.class);
        cvd.setAccessible(true);
        Object vd = cvd.invoke(dm, "vdhit", w, h, dpi, surface, flags);
        Method getDisplay = vd.getClass().getDeclaredMethod("getDisplay");
        getDisplay.setAccessible(true);
        Display d = (Display) getDisplay.invoke(vd);
        int did = d.getDisplayId();
        System.out.println("HIT-VD-ID=" + did);
        System.out.flush();
        // am start settings wifi页 on VD
        Runtime.getRuntime().exec(new String[]{"sh","-c","am start --display " + did + " -n com.android.settings/.Settings"});
        Thread.sleep(8000);
        System.out.println("KEY-PRE-INJECT did=" + did);
        System.out.flush();
        Thread.sleep(2000); // host窗内查PRE态
        // key BACK displayId定向注入
        Object im = Class.forName("android.hardware.input.InputManager").getDeclaredMethod("getInstance").invoke(null);
        Method inject = im.getClass().getMethod("injectInputEvent", InputEvent.class, int.class);
        Method setDid = Class.forName("android.view.InputEvent").getDeclaredMethod("setDisplayId", int.class);
        setDid.setAccessible(true);
        for (int action : new int[]{KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP}) {
            long now = SystemClock.uptimeMillis();
            KeyEvent ke = new KeyEvent(now, now, action, KeyEvent.KEYCODE_BACK, 0, 0, -1, 0, 0, 0x101);
            setDid.invoke(ke, did);
            Object rc = inject.invoke(im, ke, 0);
            System.out.println("KEY-BACK action=" + action + " did=" + did + " rc=" + rc);
            System.out.flush();
            Thread.sleep(100);
        }
        System.out.println("KEY-POST-INJECT");
        System.out.flush();
        Thread.sleep(20000); // VD存活窗,host查POST态(消VD销毁confound)
      } catch (Exception e) { System.out.println("KEY-ERR: " + e); }
    }
}
