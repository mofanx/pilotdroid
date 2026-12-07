# 你的蓝牙「关」了吗?——HyperOS控制中心磁贴的视觉/提交解耦实测(草稿v1待用户裁决)

> 证据等级声明:单一OEM(HyperOS/MIUI)单一机型实测,n=1厂商样本,不泛化至「安卓」。
> 全部oracle读数命令在文末,可复现。

## 一句话
在HyperOS控制中心点蓝牙磁贴让它变灰——**蓝牙并没有关**。系统层实测:射频保持与全开完全相同的
可连接监听态(SCAN_MODE_CONNECTABLE),已配对设备仍可连接。我们用人手指和自动化注入双通道验证,
结果逐字段相同:这不是bug,是设计。

## 三重证据
1. **oracle直读**:磁贴灰后`settings get global bluetooth_on=1`、
   `dumpsys bluetooth_manager`:state=ON、`BluetoothHalfOnState=true`、ScanMode=CONNECTABLE;
2. **物理实证**:此状态下该机蓝牙设置页能实时扫描发现邻近设备(实测发现一台MatePad Pro)——
   射频收发全功能;
3. **系统自白**:MIUI自己的蓝牙深页写着「允许新连接——新蓝牙连接已从『控制中心』关闭」——
   深页承认磁贴关≠关,但磁贴层从不告知。

## 功能画像
「隐于新,通于旧」:half-on态对新设备隐身(扫描不可见),对已配对设备保持可连接。
「关」的功能语义仅剩断开当次连接——类似iOS11控制中心设计,但苹果至少弹一次说明。

## 如何真关
设置→蓝牙→页内开关(深页开关变灰+oracle bluetooth_on=0双确认)。

## 反方陈述(诚实义务)
该设计或有「快速重连/配件发现」意图(iOS同构);系统深页有如实描述,非完全隐瞒——
但**磁贴层的视觉语言(变灰)与物理现实(全开监听)解耦**,绝大多数用户不会进深页读那行小字。
我们批评的是视觉/提交解耦的UI诚实性,不批评半开功能本身的存在。

## 复现命令
```
adb shell settings get global bluetooth_on
adb shell dumpsys bluetooth_manager | grep -iE "halfon|state:|scanmode"
```
