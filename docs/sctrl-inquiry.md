# 用户sctrl情报征询(2026-12-07,t1呈递)
背景:panel-off机制已零依赖复刻(SpikePower,§281)——scrcpy不再必需。
但用户曾提及sctrl工具,为决策完整性征集以下情报:
1. **实现方式**:sctrl是独立二进制/adb插件/还是scrcpy封装?底层是否同一
   SurfaceControl.setDisplayPowerMode机制,抑或另有路径(如hwcomposer/DRM ioctl)?
2. **依赖与权限**:运行所需uid(shell/root/app)?是否需host常连?
3. **跨OEM实证面**:在MIUI(xm)上是否实测过panel-off?HyperOS对setDisplayPowerMode
   有无额外限制(部分OEM阉割SurfaceControl隐藏API)?
4. **幂等/恢复语义**:重复off调用是否安全?设备重启后态是否留存?
5. **若有源码/文档链接**最佳——我们按通用化红线评估「吸收机制vs可选外挂」。
※以上不影响当前主线(零依赖径已通),仅作架构对照组备案。
