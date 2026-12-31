# 网页应用

[web.y3p.app](https://web.y3p.app) 可在 Chrome 157、Firefox 151、Safari 26 或更高版本中使用，也支持离线使用。它能与[扩展程序](./start.md#choose-an-app)同步。只有扩展程序能填充网站或用[通行密钥](./passkeys.md)登录网站，保险库在那里被浏览器删除的可能性也更小。[谁能更改这个应用？](../security.md#who-can-change-the-app)说明了其他不同之处。

## 安装 y3p {#install}

::: warning 在 iPhone、iPad 或 Mac 上的 Safari 中，请先安装再创建保险库
在浏览器中，如果 7 天没有访问，你的保险库可能会被删除。安装后的应用没有这个限制，但一开始是空的。
:::

打开 [web.y3p.app](https://web.y3p.app)，然后：

| 位置 | 方法 |
|---|---|
| **iPhone 或 iPad** | 选择**分享 → 添加到主屏幕** |
| **Mac 上的 Safari** | 选择**文件 → 添加到程序坞** |
| **其他浏览器** | 在首页点击**安装为 PWA**，或在浏览器菜单中查找“安装”或“添加到主屏幕” |

现在从新图标打开 y3p，并[创建你的第一个保险库](./start.md#first-run)。如果已经有保险库，请[恢复备份](./backup.md#restore)，或加入已同步的保险库（[通过另一台设备](./sync.md#another-device)或[没有其他设备时](./sync.md#no-device-left)）。

如果你的浏览器无法安装，y3p 也能在标签页中运行。那时备份就更重要了。

## 保管好你的保险库 {#keep-your-vault}

你的浏览器可能会删除网站保存的所有内容，例如在空间不足或清除浏览数据时。只靠主密码无法找回保险库。

因此，在以下任一条件满足之前，y3p 会显示**此浏览器可能会删除此保险库**：

- 你已保存恢复套件，并且 y3p 已检查过你的[备份](./backup.md#export)。在 Firefox 和 Safari 中，请再次选择下载的文件，以便 y3p 检查。
- 你启用了[同步](./sync.md)，并且 y3p 确认你保存的套件能打开已同步的副本，或者另一台设备也有该保险库。

**你的保险库不见了吗？** 在首页选择[**恢复备份**](./backup.md#restore)。如果你启用了同步，请选择**加入已同步的保险库**（[通过另一台设备](./sync.md#another-device)或[没有其他设备时](./sync.md#no-device-left)）。

## 使用期间 {#while-you-work}

- 每个标签页都要单独解锁。
- 重新加载标签页会将其锁定。
- 只有你复制时所在的标签页保持打开，y3p 才能清除剪贴板，而且通常要等你回到该标签页时才会清除。
- 有新版本准备就绪时，点击**更新**会将打开的表单保存为草稿，并锁定你的保险库。

## 同步 {#sync}

[同步](./sync.md)的使用方式与扩展程序相同，但有以下区别：

- **y3p 服务器**默认允许网页应用访问。如果你改过 `--origins`，请把 `https://web.y3p.app` 加进去。
- **Google Drive 和 OneDrive** 大约每小时会要求你重新登录一次，并各自打开一个独立窗口。在你登录之前，更改会留在这台设备上。在 iPhone 上，从主屏幕应用登录可能会失败。在那里，y3p 服务器或 S3 无需打开这个窗口即可使用。
- **S3 兼容存储**需要在存储桶上添加以下 CORS 规则。你仍然需要你的密钥。

```json
[
  {
    "AllowedOrigins": ["https://web.y3p.app"],
    "AllowedMethods": ["GET", "PUT", "DELETE"],
    "AllowedHeaders": ["authorization", "content-type", "if-match", "if-none-match", "x-amz-content-sha256", "x-amz-date"],
    "ExposeHeaders": ["ETag"],
    "MaxAgeSeconds": 3600
  }
]
```
