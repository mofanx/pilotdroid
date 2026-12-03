"""hello-world 级测量跑批器:M3A(原封) × AdbBridgeEnv(移植设备层)

用法: python3 hello_run.py <serial|emulator-5554> [goal] [max_steps]
验证驱动:任务完成判定不走 agent 自报——外部 fg/条件探针独立裁决。
"""
import json
import os
import re
import subprocess
import sys
import time

sys.path.insert(0, '/tmp/aw-repo')
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

os.environ.setdefault('GCP_API_KEY', os.environ.get('GEMINI_API_KEY', ''))

from android_world.agents import m3a, infer  # noqa: E402
import m3a_bridge  # noqa: E402


DAILY_BUDGET = int(os.environ.get('TRANSFER_DAILY_BUDGET', '18'))


class BudgetGate:
    """LlmWrapper 代理:每次调用前进账检查,超闸 raise——宁可停摆不烧穿。
    计数落盘按日滚动;多模态/文本同池(free-tier 合并计费)。"""
    def __init__(self, inner):
        self.inner = inner
        self.ledger = '/tmp/transfer-budget-%s.json' % time.strftime('%Y%m%d')

    def _spend(self):
        n = 0
        if os.path.exists(self.ledger):
            try:
                n = json.load(open(self.ledger)).get('spent', 0)
            except Exception:
                n = 0
        if n >= DAILY_BUDGET:
            raise RuntimeError(
                f'BUDGET-GATE: 本日已烧 {n}/{DAILY_BUDGET}——拒跑保配额,'
                '明日再试或换 TRANSFER_BACKEND/TRANSFER_MODEL')
        n += 1
        json.dump({'spent': n, 'date': time.strftime('%Y-%m-%d')}, open(self.ledger, 'w'))
        return n

    def predict_mm(self, *a, **k):
        n = self._spend()
        print(f'[budget] spend {n}/{DAILY_BUDGET}')
        return self.inner.predict_mm(*a, **k)

    def predict(self, *a, **k):
        n = self._spend()
        print(f'[budget] spend {n}/{DAILY_BUDGET}')
        return self.inner.predict(*a, **k)

    def __getattr__(self, name):
        return getattr(self.inner, name)


def foreground_pkg(serial):
    cmd = ['adb'] + (['-s', serial] if serial else []) + \
        ['shell', 'dumpsys', 'window']
    r = subprocess.run(cmd, capture_output=True, text=True, timeout=10)
    for line in r.stdout.splitlines():
        if 'mCurrentFocus' in line:
            m = re.search(r'\s([a-z][a-z0-9_]*(?:\.[a-z0-9_]+)+)/', line)
            if m:
                return m.group(1)
    return None


def main():
    serial = sys.argv[1] if len(sys.argv) > 1 else 'emulator-5554'
    goal = sys.argv[2] if len(sys.argv) > 2 else 'Open the settings app'
    max_steps = int(sys.argv[3]) if len(sys.argv) > 3 else 6

    env = m3a_bridge.AdbBridgeEnv(serial=serial)
    print(f'[bridge] screen={env.logical_screen_size} serial={serial}')
    # 端点无关化+预算纪律(§146 t1):backend/model 全参数化,
    # 请求计硬闸 DAILY_BUDGET(默认18,free-tier 20 预留 2 余量)。
    backend = os.environ.get('TRANSFER_BACKEND', 'gemini')
    model = os.environ.get('TRANSFER_MODEL',
                           'gemini-flash-latest' if backend == 'gemini' else 'gpt-4o')
    if backend == 'openai':
        llm_raw = infer.Gpt4Wrapper(model_name=model)
    else:
        llm_raw = infer.GeminiGcpWrapper(model_name=model)
    llm = BudgetGate(llm_raw)
    agent = m3a.M3A(env, llm)
    env.reset(go_home=True); agent.reset()
    time.sleep(1.5)

    t0 = time.time()
    done = False
    for step_i in range(max_steps):
        result = agent.step(goal)
        sd = result.data
        print(f'[step {step_i+1}] action={sd.get("action_output_json")} '
              f'reason={str(sd.get("action_reason"))[:80]}')
        if result.done:
            done = True
            break
    elapsed = time.time() - t0

    fg = foreground_pkg(serial)
    print(f'[verdict-probe] elapsed={elapsed:.1f}s steps={len(agent.history)} '
          f'agent_done={done} foreground={fg}')
    # 历史落盘(证据件)
    out = {
        'serial': serial, 'goal': goal, 'elapsed': elapsed,
        'agent_done': done, 'foreground': fg,
        'steps': [
            {'action': str(s.get('action_output_json')),
             'reason': s.get('action_reason'),
             'summary': str(s.get('summary'))[:300]}
            for s in agent.history
        ],
    }
    path = f'/tmp/t1hello-{serial.replace("-","_")}.json'
    with open(path, 'w') as f:
        json.dump(out, f, ensure_ascii=False, indent=1)
    print(f'[evidence] {path}')


if __name__ == '__main__':
    main()
