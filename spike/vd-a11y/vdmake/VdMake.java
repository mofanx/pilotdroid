// VD建屏+持有(spike复用VdKey配方):打印displayId后驻留
import android.graphics.SurfaceTexture;
import android.hardware.display.DisplayManager;
import android.view.Display;
import android.view.Surface;
import java.lang.reflect.Method;

public final class VdMake {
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
        int flags = 1|2|8|(1<<6)|(1<<7);
        if (sdk >= 33) flags |= (1<<10)|(1<<11)|(1<<12)|(1<<13);
        if (sdk >= 34) flags |= (1<<14)|(1<<15);
        Method cvd = dmClass.getDeclaredMethod("createVirtualDisplay", String.class, int.class, int.class, int.class, Surface.class, int.class);
        cvd.setAccessible(true);
        Object vd = cvd.invoke(dm, "vda11y", w, h, dpi, surface, flags);
        Method getDisplay = vd.getClass().getDeclaredMethod("getDisplay");
        getDisplay.setAccessible(true);
        Display d = (Display) getDisplay.invoke(vd);
        System.out.println("VD-READY-ID=" + d.getDisplayId());
        System.out.flush();
        while (true) { Thread.sleep(60000); }  // 驻留持屏
      } catch (Throwable t) { System.out.println("VD-FATAL " + t); t.printStackTrace(); }
    }
}
