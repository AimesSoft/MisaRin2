# misarin-plugin-mirror 部署说明

`misarin-plugin-mirror` 是 MisaRin2 插件商店的双节点加速同步服务端：

- **日本节点（`upstream`）**：通过 `git ls-remote` + 浅拉取同步 GitHub `AimesSoft/misarin2_plugin`，校验全部 `.msr` SHA-256、构建 `/v1/bootstrap.json`（含内联图标）与 `/v1/manifest.json`，使用 Ed25519 私钥签名并原子切换快照。
- **国内节点（`downstream`）**：轮询日本节点 `/v1/status` 与 `/v1/manifest.json`（严格校验 Ed25519 签名），优先通过本地快照与持久化内容寻址缓存 `data_dir/blobs/<sha256>` 硬链接复用已校验文件；未命中文件按顺序并发尝试 `MISARIN_MIRROR_BLOB_SOURCES` 加速源并兜底日本上游节点，流式校验 SHA-256 原子落盘（失败自动切换下一个源，已下完的大文件不丢失）；若日本节点连续 2 次不可达或冷启动无本地快照，自动兜底直连 GitHub 同步。

## 1. 静态交叉编译（macOS -> Linux x86_64）

```bash
cd server/plugin-mirror
cargo zigbuild --release --target x86_64-unknown-linux-musl
file target/x86_64-unknown-linux-musl/release/misarin-plugin-mirror
```

产物为纯静态 ELF `x86_64` 二进制（零 OpenSSL、零动态 libc 依赖），可直接部署到 Ubuntu 24.04 / 26.04 等任意 x86_64 Linux 发行版（仅需系统已安装 `git`）。

## 2. 服务器目录与权限初始化

```bash
sudo useradd --system --home-dir /var/lib/misarin-plugin-mirror --shell /usr/sbin/nologin misarin-mirror || true
sudo mkdir -p /var/lib/misarin-plugin-mirror /etc/misarin-plugin-mirror
sudo chown -R misarin-mirror:misarin-mirror /var/lib/misarin-plugin-mirror
sudo install -m 0755 misarin-plugin-mirror /usr/local/bin/misarin-plugin-mirror
```

放置 64 位 hex Ed25519 私钥种子（32 字节）：

```bash
sudo install -o misarin-mirror -g misarin-mirror -m 0600 /path/to/signing.key /etc/misarin-plugin-mirror/signing.key
# 校验派生公钥与客户端内置公钥一致：
sudo -u misarin-mirror /usr/local/bin/misarin-plugin-mirror \
  --signing-key-file /etc/misarin-plugin-mirror/signing.key --print-pubkey
```

## 3. 环境变量配置 `/etc/misarin-plugin-mirror.env`

### 日本节点（`upstream`）

```ini
RUST_LOG=misarin_plugin_mirror=info
MISARIN_MIRROR_LISTEN=127.0.0.1:18780
MISARIN_MIRROR_MODE=upstream
MISARIN_MIRROR_NODE=jp
MISARIN_MIRROR_DATA_DIR=/var/lib/misarin-plugin-mirror
MISARIN_MIRROR_REPO_URL=https://github.com/AimesSoft/misarin2_plugin.git
MISARIN_MIRROR_BRANCH=main
MISARIN_MIRROR_SYNC_INTERVAL_SECS=60
MISARIN_MIRROR_SIGNING_KEY_FILE=/etc/misarin-plugin-mirror/signing.key
MISARIN_MIRROR_WEBHOOK_SECRET=<your-github-webhook-secret>
```

### 国内节点（`downstream`）

```ini
RUST_LOG=misarin_plugin_mirror=info
MISARIN_MIRROR_LISTEN=127.0.0.1:18780
MISARIN_MIRROR_MODE=downstream
MISARIN_MIRROR_NODE=cn
MISARIN_MIRROR_DATA_DIR=/var/lib/misarin-plugin-mirror
MISARIN_MIRROR_UPSTREAM_URL=https://plugins.aimes-soft.com
MISARIN_MIRROR_BLOB_SOURCES=https://ghfast.top/https://raw.githubusercontent.com/AimesSoft/misarin2_plugin/{rev}/{path},https://cdn.jsdelivr.net/gh/AimesSoft/misarin2_plugin@{rev}/{path}
MISARIN_MIRROR_REPO_URL=https://github.com/AimesSoft/misarin2_plugin.git
MISARIN_MIRROR_BRANCH=main
MISARIN_MIRROR_SYNC_INTERVAL_SECS=60
MISARIN_MIRROR_SIGNING_KEY_FILE=/etc/misarin-plugin-mirror/signing.key
```

> `MISARIN_MIRROR_BLOB_SOURCES`（对应 CLI `--blob-sources`）为可选的逗号分隔多源加速 URL 模板，支持 `{rev}`（目标提交 SHA）和 `{path}`（URL 编码后的仓库相对路径）占位符。下载前会先通过上游签名清单锁定每个文件的 `sha256` 和 `size`，下载过程逐字节校验哈希；若某个加速源返回错误或被篡改内容，会自动拒绝并按顺序切换下一个加速源，最终兜底回退到 `MISARIN_MIRROR_UPSTREAM_URL`。

## 4. 启动 systemd 与 Nginx

```bash
sudo cp deploy/misarin-plugin-mirror.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now misarin-plugin-mirror
sudo systemctl status misarin-plugin-mirror
```

验证服务接口：

```bash
curl -s http://127.0.0.1:18780/v1/status | jq .
curl -sI http://127.0.0.1:18780/v1/bootstrap.json
```

Nginx 反向代理参考 `deploy/nginx-jp.conf`（日本独立域名）与 `deploy/nginx-cn-snippet.conf`（国内路径片段）。

## 5. GitHub Webhook（可选，推送即秒级同步）

在 `AimesSoft/misarin2_plugin` 仓库 Settings -> Webhooks 新增：

- Payload URL: `https://plugins.aimes-soft.com/v1/webhook/github`
- Content type: `application/json`
- Secret: 与 `MISARIN_MIRROR_WEBHOOK_SECRET` 相同
- Events: Just the `push` event
