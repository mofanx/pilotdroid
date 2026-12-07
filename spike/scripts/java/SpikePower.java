import java.lang.reflect.Method;

/** SpikePower: SurfaceControl.setDisplayPowerMode反射复刻(scrcpy同机制零依赖实证)
 *  用法: SpikePower off|on|probe —— shell uid app_process运行
 *  powerMode: 0=OFF 2=NORMAL(围AOSP POWER_MODE常量) */
public final class SpikePower {
    public static void main(String[] args) {
        String op = args.length > 0 ? args[0] : "probe";
        try {
            Class<?> sc = Class.forName("android.view.SurfaceControl");
            // 链路: getPhysicalDisplayIds() -> getPhysicalDisplayToken(long) -> setDisplayPowerMode(IBinder,int)
            Method getIds = sc.getDeclaredMethod("getPhysicalDisplayIds");
            long[] ids = (long[]) getIds.invoke(null);
            System.out.println("displayIds n=" + (ids == null ? 0 : ids.length));
            if (ids == null || ids.length == 0) { System.out.println("FAIL no-ids"); return; }
            Method getToken = sc.getDeclaredMethod("getPhysicalDisplayToken", long.class);
            Object token = getToken.invoke(null, ids[0]);
            System.out.println("token=" + (token == null ? "null" : "ok"));
            Method setMode = sc.getDeclaredMethod("setDisplayPowerMode", android.os.IBinder.class, int.class);
            if ("probe".equals(op)) { System.out.println("PROBE-OK chain complete"); return; }
            int mode = "off".equals(op) ? 0 : 2;
            setMode.invoke(null, token, mode);
            System.out.println("POWER-" + op.toUpperCase() + " invoke-ok mode=" + mode);
        } catch (Throwable t) {
            System.out.println("FAIL " + t);
        }
    }
}
