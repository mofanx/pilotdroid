// 虚拟屏PoC(§165 spike):shell(uid2000)建VirtualDisplay证可行性。
// scrcpy同权限级路径复刻:反射createVirtualDisplay+SurfaceTexture托底。
// 用法: app_process / VdProbe <w> <h> <dpi>  → stdout打印displayId
import android.graphics.SurfaceTexture;
import android.hardware.display.DisplayManager;
import android.view.Display;
import android.view.Surface;
import java.lang.reflect.Method;

public final class VdProbe {
    // scrcpy FakeContext复刻:systemContext包名"android"属uid1000,
    // createVirtualDisplay校验packageName==callingUid——shell须自报"shell"
    static final class FakeContext extends android.content.ContextWrapper {
        FakeContext(android.content.Context base) { super(base); }
        @Override public String getPackageName() { return "com.android.shell"; }
        @Override public String getOpPackageName() { return "com.android.shell"; }
    }

    static Object readDid(android.view.InputEvent ev) {
        try {
            Method m = Class.forName("android.view.InputEvent").getDeclaredMethod("getDisplayId");
            m.setAccessible(true);
            return m.invoke(ev);
        } catch (Exception e) { return "err"; }
    }
    public static void main(String[] args) {
      try {
        System.err.println("STAGE-start");
        // main looper前置(app_process裸进程无,systemMain内部handler依赖)
        Class.forName("android.os.Looper").getDeclaredMethod("prepareMainLooper").invoke(null);
        int w = args.length > 0 ? Integer.parseInt(args[0]) : 720;
        int h = args.length > 1 ? Integer.parseInt(args[1]) : 1280;
        int dpi = args.length > 2 ? Integer.parseInt(args[2]) : 240;
        // DisplayManager非公开构造:经反射拿静态实例域或newInstance
        // ActivityThread systemMain壳技巧(shell无参context获取标准径):
        // DisplayManager构造须真Context——systemContext是shell特权上下文
        Class<?> at = Class.forName("android.app.ActivityThread");
        Object thread = at.getDeclaredMethod("systemMain").invoke(null);
        Object ctx = new FakeContext((android.content.Context) at.getDeclaredMethod("getSystemContext").invoke(thread));
        System.err.println("STAGE-ctx-ok");
        Class<?> dmClass = Class.forName("android.hardware.display.DisplayManager");
        java.lang.reflect.Constructor<?> ctor = dmClass.getDeclaredConstructor(android.content.Context.class);
        ctor.setAccessible(true);
        Object dm = ctor.newInstance(ctx);
        System.err.println("STAGE-dm-ok");
        SurfaceTexture st = new SurfaceTexture(0);
        st.setDefaultBufferSize(w, h);
        Surface surface = new Surface(st);
        Method create = dmClass.getDeclaredMethod("createVirtualDisplay",
                String.class, int.class, int.class, int.class, Surface.class, int.class);
        create.setAccessible(true);
        int flags = 9; // PUBLIC(1)|OWN_CONTENT_ONLY(8)绕screen-sharing捕获权限
        Object vd = create.invoke(dm, "pilotdroid-vd", w, h, dpi, surface, flags);
        Method getDisplay = vd.getClass().getDeclaredMethod("getDisplay");
        getDisplay.setAccessible(true);
        Display d = (Display) getDisplay.invoke(vd);
        System.err.println("VD-DISPLAY-ID=" + d.getDisplayId());
        System.out.println("VD-DISPLAY-ID=" + d.getDisplayId());
        System.out.flush();
        System.out.println("VD-STATE=" + d.getState());
        try {
            android.hardware.input.InputManager im = (android.hardware.input.InputManager)
                Class.forName("android.hardware.input.InputManager").getDeclaredMethod("getInstance").invoke(null);
            Method inject = Class.forName("android.hardware.input.InputManager").getMethod("injectInputEvent", android.view.InputEvent.class, int.class);
            int did2 = d.getDisplayId();
            long now = android.os.SystemClock.uptimeMillis();
            android.view.MotionEvent evA = android.view.MotionEvent.obtain(now, now, android.view.MotionEvent.ACTION_DOWN, 100, 100, 0);
            Method setDid = Class.forName("android.view.InputEvent").getDeclaredMethod("setDisplayId", int.class);
            setDid.setAccessible(true);
            setDid.invoke(evA, did2);
            Object rcA = inject.invoke(im, evA, 0);
            System.out.println("INJECT-A: vd-did=" + did2 + " rc=" + rcA + " readbackDid=" + readDid(evA));
            android.view.MotionEvent evB = android.view.MotionEvent.obtain(now, now, android.view.MotionEvent.ACTION_DOWN, 100, 100, 0);
            Object rcB = inject.invoke(im, evB, 0);
            System.out.println("INJECT-B: default rc=" + rcB + " did=" + readDid(evB));
        } catch (Exception ex) {
            System.out.println("INJECT-ERR: " + ex);
        }
        System.out.flush();
        // 持屏60s供注入/截图验证窗
        Thread.sleep(12000);
      } catch (Throwable t) {
        System.err.println("VD-FAIL=" + t);
        t.printStackTrace();
      }
    }
}
