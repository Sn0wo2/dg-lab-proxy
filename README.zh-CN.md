# dg-lab-proxy

[![CI](https://github.com/Sn0wo2/dg-lab-proxy/actions/workflows/ci.yml/badge.svg)](https://github.com/Sn0wo2/dg-lab-proxy/actions/workflows/ci.yml) [![CodeQL](https://github.com/Sn0wo2/dg-lab-proxy/actions/workflows/codeql.yml/badge.svg)](https://github.com/Sn0wo2/dg-lab-proxy/actions/workflows/codeql.yml) [![Release](https://github.com/Sn0wo2/dg-lab-proxy/actions/workflows/release.yml/badge.svg)](https://github.com/Sn0wo2/dg-lab-proxy/actions/workflows/release.yml) [![Ask DeepWiki](https://deepwiki.com/badge.svg)](https://deepwiki.com/Sn0wo2/dg-lab-proxy)

> DG-LAB Socket4 代理，让一个 App 会话同时连接多个控制服务器。

[English](README.md) | **简体中文**

扫描一次代理生成的二维码，就能让多个控制服务器共用一台郊狼。例如，音乐程序控制 A 通道，游戏控制 B 通道。代理会把每条请求的响应送回发起方。

## 快速开始

1. 让手机和运行代理的电脑接入同一局域网。在 DG-LAB App 中连接郊狼，将两个通道的强度都调到零。
2. 启动各个 Socket 4 控制服务器，复制它们给出的配对地址。此时不用手机扫码。
3. 将 [proxy.example.toml](proxy.example.toml) 复制为 `proxy.toml`，把每个 `url` 换成对应服务器的完整配对地址。只用一个服务器时，删除多余的 `[[upstream]]` 配置块。
4. 安装 Rust 和 Cargo 后，在项目根目录运行以下命令。

   ```sh
   cargo run --locked
   ```

5. 在 DG-LAB 4 的「Socket 控制」中扫描终端里的二维码。看到对应的 `connected` 日志后，确认通道分配，再从手机端缓慢调节强度。

按 `Ctrl+C` 退出。代理会尝试清空播放队列。停止时请在手机端确认输出已停止。

## 配置

程序默认读取当前目录的 `proxy.toml`。也可以将配置文件路径作为第一个参数传入，例如 `cargo run --locked -- ./proxy.toml`。

| 字段               | 用途                                                                                                                     |
| ------------------ | ------------------------------------------------------------------------------------------------------------------------ |
| `listen`           | 手机连接代理的监听地址。示例使用 `0.0.0.0:9999`，代理自动选择二维码中的局域网 IP。                                       |
| `upstream.name`    | 日志中显示的服务器名称。                                                                                                 |
| `upstream.url`     | 带非空 `tid` 的 `ws://` 或 `wss://` 地址，也可直接填写 `https://dungeon-lab.cn/s/` 开头且包含 `url` 参数的完整扫码链接。 |
| `upstream.channel` | 可选，填 `"A"` 或 `"B"`，为该服务器独占指定通道。                                                                        |

至少配置一个上游。各上游的配对地址不能重复，同一通道也不能重复预留。配对地址随服务器重启而变化时，更新配置并重启代理。

手机到代理使用明文 WebSocket。请在可信局域网内使用，妥善保管配对地址、二维码和 `proxy.toml`。

## 通道如何分配

- 指定 `channel` 后，该服务器只能向这个通道发送波形。代理不会自动改写通道。使用 `dg-lab-music` 控制 A 通道时，也要在音乐程序中指定 `--channel a`。
- 省略 `channel` 时，服务器可以使用未预留的通道。每台设备的每个通道由先发送有效波形的服务器占用，直到该服务器断开或手机会话结束。清空播放队列不会释放控制权。
- 上游断开后，代理会尝试清空它占用的通道，并在 3 秒后重连。配置中固定预留的通道仍为原服务器保留。

代理支持查询设备、发送波形和清空播放队列。它不混合多个来源的波形，也不转发远程强度调整。收到 `operation_denied` 时，先检查服务器请求的通道、操作类型，以及清空范围是否覆盖其他服务器占用的通道。

## 手机连不上时

检查终端中 `ws://` 地址的 IP 是否能从手机访问。如果电脑有多张网卡，可将 `listen` 中的 `0.0.0.0` 改为电脑在手机所在局域网的 IPv4 地址，保留端口，然后重启代理并重新扫码。确认防火墙允许该端口的局域网入站连接。
