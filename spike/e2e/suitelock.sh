# suitelock——per-serial分锁建制(§158吞吐解锁)
# 原全局锁防同机双开,但跨机本无共享态(adb server并发设计内)——
# 全局锁过度保守致电池串行墙钟15min+。分锁后同机仍响亮拒绝,
# 跨机并行合法。径:/tmp/pilotdroid-suite-<serial sanitized>.lock
# 用法: source suitelock.sh; suite_lock_take <serial>   (须先定fd 9)
suite_lock_path() {
    local s=$(echo "$1" | tr ':./' '___')
    echo "/tmp/pilotdroid-suite-${s}.lock"
}
suite_lock_take() {
    local path=$(suite_lock_path "$1")
    exec 9>"$path"
    if ! flock -n 9 2>/dev/null; then
        echo "FATAL: 本机($1)套件在跑($path 被持)——串行纪律" >&2
        exit 2
    fi
}
