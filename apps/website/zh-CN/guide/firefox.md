# 在 Firefox 中使用 y3p

扩展程序也可以在电脑上的 Firefox 153 或更高版本中使用。本页只说明那里的不同之处，其他内容请参阅[开始使用](./start.md)。在手机上，请使用[网页应用](./web.md)。

## 安装 {#install}

<div v-if="!$frontmatter.firefoxStore">

::: info 扩展程序尚未在 Mozilla 的商店上架
在此之前，请在 Firefox 中使用[网页应用](./web.md#install)。以后你可以将保险库与扩展程序同步。
:::

</div>

1. 打开 <a :href="$frontmatter.firefoxStore">y3p 在 addons.mozilla.org 上的页面</a>。请查看地址：它必须以 `https://addons.mozilla.org/` 开头。
2. 点击**添加到 Firefox**，然后点击**添加**。
3. 点击工具栏中的拼图图标，再点击 y3p 旁边的齿轮，然后选择**固定到工具栏**。
4. 点击工具栏中的 y3p 按钮，然后点击**设置 y3p**，并[创建你的第一个保险库](./start.md#first-run)。

Firefox 会自动更新 y3p。

::: warning 切勿移除 y3p
从 Firefox 中移除扩展程序，会删除你的保险库以及 y3p 在此浏览器中保存的所有其他内容。请先[导出备份](./backup.md#export)。
:::

## Firefox 会询问什么 {#permissions}

- **安装时：** Firefox 会说明 y3p 可以输入数据到剪贴板（复制需要此权限），并且无需收集数据。
- **设置[同步](./sync.md)时：** Firefox 会询问是否允许 y3p 访问你的存储服务的地址，以及是否允许它收集身份验证信息和个人身份信息。使用 Google Drive 和 OneDrive 时，它只问第二个问题。
- **用摄像头扫描时：** Firefox 会询问是否允许 y3p 使用摄像头。

只要数据离开浏览器，即使是发往你自己的服务器，Firefox 也会称之为“收集”。**我们不会收到任何数据。** y3p 发送的是你加密后的保险库，而且只发送到你选择的存储服务。请点击**允许**，否则 y3p 无法同步。

要收回权限，请打开 `about:addons`，选择 y3p，然后选择**权限与数据**。收回后，y3p 会停止同步，直到你再次允许。当你停止同步最后一个保险库时，y3p 会自动交还这些权限。

## 与 Chrome 的不同之处 {#differences}

- **无法使用生物识别或通行密钥解锁。** Firefox 尚未向扩展程序提供此功能，因此你需要输入主密码。[网页应用可以](./start.md#passkey)。
- **无法在隐私窗口中使用。** 如果 Firefox 设置为从不记录历史，y3p 也无法使用。
- **备份会保存到你的下载内容中。** 之后请再次选择该文件，以便 y3p 检查。只有这样，备份才算数。
- **更改填充快捷键：** 打开 `about:addons`，点击齿轮，然后选择**管理扩展快捷键**。
- **y3p 无法填充的页面：** Firefox 自身的页面，以及 Mozilla 的部分页面，例如 addons.mozilla.org。请改用复制。
- **对恶意文件的防护较弱。** 你导入的图片和文件由 y3p 的一个独立部分读取。在 Chrome 中，浏览器会将它与网络和你的保险库隔开。在 Firefox 中，这由 y3p 自己完成，防护较弱。请只导入你信任的文件。
