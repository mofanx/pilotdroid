package pilotdroid.task;

import java.io.*;
import java.util.*;

/**
 * TaskDaemon v1 skeleton — 设备端任务守护(协议见docs/task-protocol-v1.md)。
 * 纯调度/状态机/ringlog骨架:执行层经StepExecutor接口抽象,
 * 部署时由agent注入shell/tap实现;单测用fake executor+fake clock。
 * 诚实声明:daemon随agent进程死亡,「连接自治」非「进程不死」——
 * ring log每轮落盘,死亡后已完成轮次不丢。
 */
public class TaskDaemon {
    public enum State { IDLE, RUNNING, DONE, ABORTED }

    /** 执行层抽象——部署接线点(agent shell/tap注入径) */
    public interface StepExecutor {
        /** 执行一步并做oracle回读;返回null=oracle pass,非null=fail证据 */
        String execAndVerify(Map<String, Object> step) throws Exception;
    }

    /** 时钟抽象——单测用fake clock */
    public interface Clock { long now(); void sleep(long ms) throws InterruptedException; }

    static final class RealClock implements Clock {
        public long now() { return System.currentTimeMillis(); }
        public void sleep(long ms) throws InterruptedException { Thread.sleep(ms); }
    }

    static final class Task {
        final String id;
        final long intervalMs, deadlineMs;
        final int maxRuns;
        final List<Map<String, Object>> steps;
        State state = State.IDLE;
        int runsDone = 0, runsFail = 0;
        long nextRunMs = 0;

        @SuppressWarnings("unchecked")
        Task(Map<String, Object> spec) {
            id = String.valueOf(spec.get("task_id"));
            Map<String, Object> sch = spec.get("schedule") instanceof Map
                    ? (Map<String, Object>) spec.get("schedule") : new HashMap<String, Object>();
            intervalMs = numOr(sch.get("interval_ms"), 0);
            maxRuns = (int) numOr(sch.get("max_runs"), 1);
            deadlineMs = numOr(sch.get("deadline_ms"), Long.MAX_VALUE);
            steps = spec.get("steps") instanceof List
                    ? (List<Map<String, Object>>) spec.get("steps") : new ArrayList<Map<String, Object>>();
        }
        static long numOr(Object o, long def) {
            return o instanceof Number ? ((Number) o).longValue() : def;
        }
    }

    /** ring log——内存512条+每轮转储磁盘(落盘在部署接线,骨架留hook) */
    static final class RingLog {
        static final int CAP = 512;
        final LinkedList<Map<String, Object>> entries = new LinkedList<>();
        boolean truncated = false;
        synchronized void add(Map<String, Object> e) {
            if (entries.size() >= CAP) { entries.removeFirst(); truncated = true; }
            entries.add(e);
        }
        synchronized List<Map<String, Object>> snapshot() {
            return new ArrayList<>(entries);
        }
    }

    private final Map<String, Task> tasks = new LinkedHashMap<>();
    private final Map<String, RingLog> logs = new HashMap<>();
    private final StepExecutor executor;
    private final Clock clock;
    private final File logDir;

    public TaskDaemon(StepExecutor executor, Clock clock, File logDir) {
        this.executor = executor; this.clock = clock; this.logDir = logDir;
    }

    /** 重入语义:同id重复submit=CONFLICT(先cancel再submit) */
    public synchronized String submit(Map<String, Object> spec) {
        Task t = new Task(spec);
        if (tasks.containsKey(t.id) && tasks.get(t.id).state == State.RUNNING)
            return "CONFLICT";
        t.state = State.RUNNING;
        t.nextRunMs = clock.now();
        tasks.put(t.id, t);
        logs.put(t.id, new RingLog());
        return "OK";
    }

    public synchronized String cancel(String taskId) {
        Task t = tasks.get(taskId);
        if (t == null) return "NOTFOUND";
        if (t.state == State.RUNNING) t.state = State.ABORTED;
        return "OK";
    }

    public synchronized Map<String, Object> status(String taskId) {
        Task t = tasks.get(taskId);
        Map<String, Object> m = new LinkedHashMap<>();
        if (t == null) { m.put("error", "NOTFOUND"); return m; }
        m.put("task_id", t.id); m.put("state", t.state.name());
        m.put("runs_done", t.runsDone); m.put("runs_fail", t.runsFail);
        m.put("next_run_ms", t.nextRunMs);
        return m;
    }

    public synchronized Map<String, Object> report(String taskId) {
        RingLog log = logs.get(taskId);
        Map<String, Object> m = new LinkedHashMap<>();
        if (log == null) { m.put("error", "NOTFOUND"); return m; }
        m.put("task_id", taskId);
        m.put("entries", log.snapshot());
        m.put("truncated", log.truncated);
        return m;
    }

    /** 调度tick——到期的任务跑一轮;返回本轮执行的任务数。部署时由专用线程周期调用 */
    public int tick() {
        List<Task> due = new ArrayList<>();
        synchronized (this) {
            for (Task t : tasks.values())
                if (t.state == State.RUNNING && clock.now() >= t.nextRunMs && clock.now() <= t.deadlineMs)
                    due.add(t);
        }
        int ran = 0;
        for (Task t : due) { runOnce(t); ran++; }
        return ran;
    }

    /** 单轮执行——oracle不过=FAIL记录继续(与host版诚实语义逐位一致) */
    private void runOnce(Task t) {
        String result = "SUCCESS"; String failStep = null; String detail = null;
        for (int i = 0; i < t.steps.size(); i++) {
            try {
                String fail = executor.execAndVerify(t.steps.get(i));
                if (fail != null) { result = "FAIL"; failStep = "step" + i; detail = fail; break; }
            } catch (Exception e) {
                result = "FAIL"; failStep = "step" + i; detail = "act-exception: " + e; break;
            }
        }
        Map<String, Object> entry = new LinkedHashMap<>();
        entry.put("ts", clock.now()); entry.put("run_i", t.runsDone);
        entry.put("result", result);
        if (failStep != null) { entry.put("fail_step", failStep); entry.put("oracle_detail", detail); }
        synchronized (this) {
            t.runsDone++;
            if ("FAIL".equals(result)) t.runsFail++;
            logs.get(t.id).add(entry);
            if (t.runsDone >= t.maxRuns || clock.now() + t.intervalMs > t.deadlineMs)
                t.state = State.DONE;
            else
                t.nextRunMs = clock.now() + t.intervalMs;
        }
        appendDisk(t.id, entry);
    }

    /** 落盘hook——骨架实现jsonl-ish append;部署时路径=/data/local/tmp/pilotdroid/tasklog/ */
    private void appendDisk(String taskId, Map<String, Object> entry) {
        if (logDir == null) return;
        try {
            logDir.mkdirs();
            FileWriter fw = new FileWriter(new File(logDir, taskId + ".jsonl"), true);
            fw.write(entry.toString() + "\n");
            fw.close();
        } catch (IOException ignored) { }
    }
}
