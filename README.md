# dg-lab-proxy

[![CI](https://github.com/Sn0wo2/dg-lab-proxy/actions/workflows/ci.yml/badge.svg)](https://github.com/Sn0wo2/dg-lab-proxy/actions/workflows/ci.yml) [![CodeQL](https://github.com/Sn0wo2/dg-lab-proxy/actions/workflows/codeql.yml/badge.svg)](https://github.com/Sn0wo2/dg-lab-proxy/actions/workflows/codeql.yml) [![Release](https://github.com/Sn0wo2/dg-lab-proxy/actions/workflows/release.yml/badge.svg)](https://github.com/Sn0wo2/dg-lab-proxy/actions/workflows/release.yml) [![Ask DeepWiki](https://deepwiki.com/badge.svg)](https://deepwiki.com/Sn0wo2/dg-lab-proxy)

> A DG-LAB Socket proxy that connects one app session to multiple controllers.

**English** | [简体中文](README.zh-CN.md)

Scan one QR code to use multiple controllers with the same Coyote. For example, a music app can control channel A while a game controls channel B. The proxy routes each response back to the controller that sent the request.

## Quick start

1. Connect your phone and the computer running the proxy to the same local network. Pair your Coyote with the DG-LAB app and set both channels to zero intensity.
2. Start each Socket 4 controller and copy its pairing URL. Leave the individual QR codes unscanned.
3. Copy [proxy.example.toml](proxy.example.toml) to `proxy.toml`. Replace each `url` with the full pairing URL from that controller. If you only use one controller, remove the extra `[[upstream]]` block.
4. With Rust and Cargo installed, run the following command from the project root.

   ```sh
   cargo run --locked
   ```

5. Open Socket Control in DG-LAB 4 and scan the QR code in the terminal. Wait for each controller to log `connected`, check the channel assignments, then slowly increase the intensity on your phone.

Press `Ctrl+C` to exit. The proxy attempts to clear the playback queues. Confirm on your phone that output has stopped.

## Configuration

The proxy reads `proxy.toml` from the current directory by default. To specify a different path, pass it as the first argument, for example `cargo run --locked -- ./proxy.toml`.

| Field              | Purpose                                                                                                                                                            |
| ------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `listen`           | Address the proxy listens on for the phone. With `0.0.0.0:9999`, the proxy automatically selects a local IP address for the QR code.                               |
| `upstream.name`    | Controller name shown in the logs.                                                                                                                                 |
| `upstream.url`     | A `ws://` or `wss://` URL with a nonempty `tid`. You can also paste the full QR link starting with `https://dungeon-lab.cn/s/` and containing the `url` parameter. |
| `upstream.channel` | Optional. Set to `"A"` or `"B"` to reserve that channel for this controller.                                                                                       |

Configure at least one controller. Each pairing URL must be unique, and only one controller can reserve each channel. If a controller's pairing URL changes after a restart, update the configuration and restart the proxy.

The phone connects to the proxy over an unencrypted WebSocket. Use a trusted local network and keep pairing URLs, QR codes, and `proxy.toml` private.

## Channel assignment

- With `channel` set, a controller can send waveforms only to its assigned channel. The proxy does not remap channels. For example, to use `dg-lab-music` on channel A, start it with `--channel a`.
- With `channel` omitted, a controller can use any unreserved channel. On each device, the first controller to send a valid waveform to a channel keeps control until it disconnects or the phone session ends. Clearing the playback queue does not release the channel.
- When a controller disconnects, the proxy attempts to clear its channels and retries the connection after 3 seconds. Configured channel reservations remain in effect.

The proxy supports device queries, waveform playback, and queue clearing. It does not mix waveforms or forward remote intensity changes. If you receive `operation_denied`, check the requested channel and operation. For a clear request, check whether it would also affect a channel controlled by another controller.

## If your phone cannot connect

Check that your phone can reach the IP address in the terminal's `ws://` URL. If the computer has multiple network adapters, replace `0.0.0.0` in `listen` with the computer's IPv4 address on the phone's network. Keep the port, restart the proxy, and scan the new QR code. Check that the firewall allows incoming connections from the local network on that port.
