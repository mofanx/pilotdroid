# xm真机 VD伴生自动化 一次性授权runbook(用户图文步骤)

> **成本模型v2(§214/216实证修正)**:你唯一必做的是**首次安装时点一次「继续安装」**(约10秒)——同签名升级重装免确认(§217实证)。
> 无障碍授权电脑侧shell直通可完成(xm实测无root生效,重授权零手动)——
> 仅当shell直通失败(首装MIUI一次性提示/系统改版)才需手动第二步(最多一次)。
> 之后一切全自动化:重授权/重连/手势驱动均不再需要碰手机。

## 第一步:安装伴生app(30秒)
1. 电脑侧执行(已就绪,或在pilotdroid仓spike/vd-a11y/):
   `adb -s <xm串号> install -r gprobe-companion.apk`
2. **手机屏幕弹出「是否继续安装」窗(MIUI AdbInstallActivity)→ 点「继续安装」**
   ※这是MIUI硬约束,无旁路(已实测install -r逃逸死刑)——一次性成本

## 第二步:无障碍授权——电脑侧先行(0秒手动),手动仅fallback
电脑侧自动执行(无需你做任何事):
```
adb -s <xm串号> shell settings put secure enabled_accessibility_services com.gprobe/.GProbeService
adb -s <xm串号> shell settings put secure accessibility_enabled 1
```
xm实测(§214证伪实验):撤权重授3秒内服务自动连接,零弹窗零手动。
**仅当**上方执行后 logcat 无 A11Y-READY(如首装MIUI一次性授权提示),才走手动fallback:
1. 桌面找到「VD伴生自动化(spike)」图标点开
2. app内点「打开无障碍设置(一键授权)」按钮——自动跳转系统无障碍设置
3. 在列表找到「VD伴生自动化(spike)」→ 打开开关 → 确认窗点「允许」
   ※MIUI可能有10秒倒计时确认窗,静候倒计时结束点确认即可
   ※手动授权也是一次性:之后shell重授权永久生效

## 第三步:验证在岗(10秒,电脑侧)
```
adb -s <xm串号> logcat -d | grep GPROBE
# 见 A11Y-READY + FG-NOTIFY-UP 即全链在岗
```
之后状态栏有常驻通知「VD伴生自动化在岗」——**不要划掉它**(它是服务存活保险)

## 安全模型(v3闸,§217)
- 手势注入广播闸:`WRITE_SECURE_SETTINGS` permission保护——shell天然持有直通无阻,
  **三方app永不可获(signature|privileged级),盗播系统级Permission Denial拒投**(emulator正负路径实证);
  残余风险:OEM特权预装软件理论可持——彼本已系统级,风险接受;
- 注入面仅限你显式创建的虚拟屏(did参数),主屏手势需显式did=-1——
  spike期诚实披露:**did=-1落主屏在物理意义上可行,生产化前须加VD白名单校验**;
- 调试面:无debuggable(v3回滚),无网络权限,卸载即完全退出。
## 授权后形态
- 一切手势注入经shell广播:`am broadcast -a com.gprobe.TAP --ei did <VD屏号> --ef x --ef y`
- VD建屏/锚定/感知由pilotdroid通道负责,伴生app只做手势执行手
- 卸载即完全退出:无后台残留/无自启/无网络权限(包内零网络声明)

## 安全边界(诚实声明)
- 无障碍权限是Android最强权限之一——本spike级测试功能**仅供本机测量使用**;
- 源码全量在仓(spike/vd-a11y/src/,共4文件约200行),零网络权限,不收集任何数据;
- 不用时在无障碍设置关闭开关或卸载即可完全失效。
