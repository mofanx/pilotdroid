# 预注册:hw brightness承重墙决定性扩n(ms_19b1d0aa)

## 测量问题
IA先验注入是否压缩hw真机brightness任务的agent步数?——成分分离声索最后的承重墙。
分离保持→承重墙成立入档;崩塌→成分分离声索诚实死亡撤稿。二结果皆定论。

## 设计
- 任务:brightness-high(设置内调高亮度),设备hw(CFE6R21525008201)+emulator对照
- 双臂:no-prior / with-prior(冻结prompt模板,模板哈希入transcript)
- 扩量:+4/臂(累计6/臂),ABBA交错,QUOTA-TRIPWIRE在岗,末态复原
- 初态:settings-low压底(brightness=1)+**写后读回校验**(§198已焊,读回不符即abort该run不发射)

## 步数ground-truth定义(机数通道,wire平面)
transcript `sessionUpdate=tool_call`条目中title匹配`^Calling (press|tap_index|swipe|app_start|keyevent|input_text|drag|back) from pilotdroid`的计数。
**排除**:describe_screen/verify_after/list_devices/select_device(感知与设置),List tools/Read file等agent私工具(并登记其出现——私工具使用本身作违规行为单独计数)。
**自报steps仅作旁证,机数为唯一ground-truth**。机数=0而host_pass=True的run自动标记NOP-HALLUCINATION嫌疑并触发初态泄漏审计。

## 统计口径(双口径预注册)
1. 符号检验(主):配对np-wp符号计数,p=二项尾概率;
2. Mann-Whitney U(辅,非配对):np池vs wp池,单侧np>wp;
显著性阈值α=0.05。**中止规则**:任臂出现host_pass=False>50%或机数通道失效>1run,批次中止归因后重议。
