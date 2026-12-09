# 任务协议v1(冻结,2026-12-09,p3/t3)——编排下沉阶段B

## opcode分配(0x00B0块,紧随T_POWER 0x00A0)
| opcode | 名 | 方向 | payload |
|---|---|---|---|
| 0x00B0 | T_TASK_SUBMIT | host→agent | spec map(见下) |
| 0x00B1 | T_TASK_STATUS | host→agent | {task_id?}——查询运行态 |
| 0x00B2 | T_TASK_REPORT | host→agent | {task_id,since_ms?}——收割ring log |
| 0x00B3 | T_TASK_CANCEL | host→agent | {task_id} |
| 0x00B4 | T_TASK_EVENT | agent→host(预留) | 主动上报(暂不使用,host轮询优先) |

## 任务spec格式(与product_loop spec同构+schedule扩展)
```json
{
  "task_id": "bt-toggle-nightly",
  "schedule": {"interval_ms": 1800000, "max_runs": 16, "deadline_ms": 1796793600000},
  "steps": [
    {"act": {"type": "shell", "cmd": "..."}, "oracle": {"cmd": "...", "expect": "...", "what": "..."}},
    {"act": {"type": "tap", "x": 720, "y": 677}, "oracle": {...}},
    {"act": {"type": "wait", "sec": 1}, "oracle": {...}}
  ]
}
```
- schedule三字段皆可选:interval_ms缺省=单发;max_runs缺省=1;
  deadline_ms缺省=无限;**重入语义(立法补 nit):同task_id重复submit=
  拒绝(RC=CONFLICT),先cancel再submit**;
- act类型闭集与host版逐位一致:shell/tap/wait/wake_unlock——
  **双引擎判据一致性红线(§301预警履约):oracle判定逻辑必须逐位同构,
  差异即口径分裂**;设备端v1先实现shell/wait,tap经agent注入径复用;

## 结果报告格式
```
TASKSTATUS: {task_id, state: IDLE|RUNNING|DONE|ABORTED, runs_done, runs_fail, next_run_ms}
TASKREPORT: {task_id, entries: [{ts, run_i, result: SUCCESS|FAIL, fail_step?, oracle_detail?}],
             truncated: bool}  ——ring log容量512条,溢出truncated=true(收割方须容忍)
```

## 失败语义(与host版逐位一致)
- oracle不过=该轮FAIL,记录fail_step+证据,**不中止后续轮次**
  (与host产品循环的诚实报告同构;ABORT仅限act层异常——adb死亡等价物
  =agent注入径异常);
- daemon崩溃=任务随进程死亡(诚实声明:「连接自治」非「进程不死」§301);
  ring log落盘/data/local/tmp/pilotdroid/tasklog/<task_id>.jsonl
  每轮append——进程死亡后已完成的轮次不丢,host重连可收割。

## 与host职责分家
daemon:调度+执行+oracle+本地log;host:下发+收割+叙事。
host永不抢跑任务逻辑——收割间隔任意,设备端自治。
