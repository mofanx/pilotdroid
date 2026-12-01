# pilotdroid v0.16.1

patch 级质量精化:`verify_after` 失败诊断的 `near_miss` 近邻候选从
「文档序首个子串兄弟」升级为相似度最优两级排序——方向优先(候选完整
含目标的超集优先于目标碎片)+字符级编辑距离,tie 保持文档序稳定。
实证形态:期望「WLAN 设置」时,「更多 WLAN 设置」现在正确优先于
「WLAN」。schema/字段零变更,正确路径零 token 税不变。

## 升级

```
pip install -U pilotdroid    # 或 brew upgrade pilotdroid / cargo install
pilotdroid-cli -s <serial> setup
```
