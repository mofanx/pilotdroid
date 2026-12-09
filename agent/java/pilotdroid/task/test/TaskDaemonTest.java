import pilotdroid.task.TaskDaemon;
import java.util.*;

public class TaskDaemonTest {
    static int passed = 0, failed = 0;
    static void check(boolean cond, String name) {
        if (cond) { passed++; System.out.println("PASS " + name); }
        else { failed++; System.out.println("FAIL " + name); }
    }
    static class FakeClock implements TaskDaemon.Clock {
        long t = 1000000;
        public long now() { return t; }
        public void sleep(long ms) { t += ms; }
    }
    public static void main(String[] args) {
        // fake executor:前2轮pass,第3轮step1 oracle fail
        final int[] callCount = {0};
        TaskDaemon.StepExecutor ex = step -> {
            callCount[0]++;
            if (callCount[0] == 5) return "bt expect 0 got 1";
            return null;
        };
        FakeClock clk = new FakeClock();
        TaskDaemon d = new TaskDaemon(ex, clk, null);

        Map<String, Object> spec = new HashMap<>();
        spec.put("task_id", "bt-test");
        Map<String, Object> sch = new HashMap<>();
        sch.put("interval_ms", 1800000); sch.put("max_runs", 4);
        spec.put("schedule", sch);
        List<Map<String, Object>> steps = new ArrayList<>();
        for (int i = 0; i < 3; i++) steps.add(new HashMap<String, Object>());
        spec.put("steps", steps);

        check("OK".equals(d.submit(spec)), "submit首次OK");
        check("CONFLICT".equals(d.submit(spec)), "重入CONFLICT(立法nit履约)");

        check(d.tick() == 1, "首次tick执行1任务");
        Map<String, Object> st = d.status("bt-test");
        check("RUNNING".equals(st.get("state")), "state=RUNNING");
        check((Integer) st.get("runs_done") == 1, "runs_done=1");

        check(d.tick() == 0, "未到期tick=0(调度正确)");
        clk.t += 1800000;
        d.tick(); clk.t += 1800000; d.tick();
        clk.t += 1800000; d.tick();
        st = d.status("bt-test");
        check("DONE".equals(st.get("state")), "max_runs=4跑完state=DONE");
        check((Integer) st.get("runs_done") == 4, "runs_done=4");

        Map<String, Object> rep = d.report("bt-test");
        @SuppressWarnings("unchecked")
        List<Map<String, Object>> entries = (List<Map<String, Object>>) rep.get("entries");
        check(entries.size() == 4, "ring log 4条");
        long fails = entries.stream().filter(e -> "FAIL".equals(e.get("result"))).count();
        check(fails == 1, "fail注入命中1轮(第3轮steps4-6)");
        check(entries.stream().anyMatch(e -> "step1".equals(e.get("fail_step"))), "fail_step记录正确");
        check(!(Boolean) rep.get("truncated"), "未溢出truncated=false");

        check("NOTFOUND".equals(d.cancel("nonexist")), "cancel不存在=NOTFOUND");
        System.out.println("=== " + passed + " passed, " + failed + " failed ===");
        System.exit(failed > 0 ? 1 : 0);
    }
}
