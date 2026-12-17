# 校对行为

入口 0x140013ba0 经运行时启动，0x1400024a0 绑定托管 DLL。Ghidra 启动失败，依据内置反编译及托管 IL。未从启动器得到任何语法公式。

- TextChecking 的 AcceptAlertAlternative 构造函数 RVA 50182 在 IL_000d 要求候选序号 >= 0，RVA 50207 读取序号。按序号选取替换。
- PushedContent 中 AgentPromotion.get_Message RVA 8805 读取推广文本。根据用户要求关闭推广，完全省略推送接收与展示。
- estimated：离线英语检查使用 Harper，美式英语，替换字符范围 [start,end)，忽略当前条，编辑后重查。原服务模型、浮层及推广触发时间无法从这些函数确定。

- 按用户要求，后台拖选使用 Windows UI Automation 和离线校对。可选模型默认 http://127.0.0.1:3425/v1，仅手动发送。设置通过 Windows DPAPI 保存。
