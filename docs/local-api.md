# 本地审批接口

其他 Agent 可以通过这个接口，把“同意还是拒绝”交给手柄。

软件运行时，会在用户目录写入 `~/.vibe-remote/bridge.json`，退出时删除：

```json
{ "port": 51234, "token": "…", "pid": 1234 }
```

端口和令牌每次启动都会变，每次请求前都要重新读取。服务只监听 `127.0.0.1`。

## `POST /v1/approvals`

请求头：`Authorization: Bearer <token>`、`Content-Type: application/json`

```json
{ "agent": "我的 Agent", "project": "demo", "title": "运行命令", "detail": "npm test" }
```

请求会一直等到有结果才返回：

```json
{ "decision": "allow" }
```

| `decision` | 含义 |
| --- | --- |
| `allow` | 用户按了同意 |
| `deny` | 用户按了拒绝 |
| `none` | 没有结果，请改用自己的确认界面 |

手柄没连接、最近没用过、映射已暂停或等待超时，都会返回 `none`。**连不上服务、返回其他状态码或内容无法识别时，也要当作 `none`，不能当作同意。**

调用方断开连接后，这条请求会自动从屏幕上消失。
