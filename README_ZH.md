<div align="center">

<img src="site/mark.svg" alt="" width="72">

# Vibe

[English](README.md) · **简体中文**

**一款开源的数字音频工作站，让 AI 助手和你一起编辑音乐。**

Vibe 支持 Windows、macOS 和 Linux。你可以离线完成录音、编曲、混音与导出，也可以让可选的 AI 助手 Cue 直接修改工程里的音符、片段和效果器。桌面版免费使用。

**[下载 Vibe](https://vibedaw.org/)** · [用户指南](docs/guide.md) · [发行版本](https://github.com/cristonj/VibeDAW/releases) · [参与贡献](CONTRIBUTING.md)

</div>

## 一段提示词完成安装

复制下面整段文字，粘贴到能在你电脑上安装软件的编程助手中。也可以按照[安装指南](docs/guide.md#install)手动安装。

```text
请帮我在这台电脑上安装 Vibe DAW。先检查操作系统、处理器架构和已有的安装，
再到 https://github.com/cristonj/VibeDAW/releases/latest 获取最新稳定版，
选择适合这台电脑的桌面安装包。运行前，用同一版本的 SHA256SUMS.txt 核对
安装包的 SHA-256。若没有匹配的安装包、缺少校验值、校验不符或系统阻止
安装，请停止并说明原因。保留我的工程、设置和系统安全防护。安装后如果可以，
请打开 Vibe，告诉我版本和安装位置，并说明怎样播放示例歌曲。未经我要求，
请勿开启云同步、远程托管或配置 AI 账号。
```

![在 Vibe 中编辑《Last Light》，界面包含音频轨、MIDI 轨、混音器和 Cue 对话](site/studio.webp)

本文介绍主分支上的功能。当前可下载版本的具体功能请查看[最新发行说明](https://github.com/cristonj/VibeDAW/releases/latest)。下方链接的详细文档以英文为主。

## 开始创作

1. 启动 Vibe，按**空格键**播放示例歌曲 *Afterglow*。
2. 打开 **File → New project** 新建工程，录音或在钢琴卷帘中写下音符。
3. 如果想使用 AI，可以[连接 Cue](docs/guide.md#cue-setup)，选择编程助手或本地模型。

想了解一首歌是怎样做成的？先听《Last Light》的[双轨草稿](examples/last-light/sketch.mp3)和[完整混音](examples/last-light/last-light.mp3)，再打开[可编辑工程](examples/last-light/last-light.vibe)逐轨查看。

## Cue 怎样参与创作

可以直接说“让人声再清楚一点”，也可以指定吉他需要衰减的频段。Cue 会读取编曲、分析音量和频谱，再调整工程中的实际参数。你可以边听边改，查看均衡器设置，或一次撤销整条回复带来的修改。

- **控制修改范围。** 只改选中的几小节，让 Cue 解释混音，或比较几种不同的编曲。用 `@` 指定音轨、采样和效果器，组合使用 `$groove`、`$mix` 等技能，也可附上录音、截图或歌词。
- **按对话选择模型。** 支持 Codex、Claude Code、Antigravity 等[客户端](docs/guide.md#more-agents-and-local-models)，也可以通过 Ollama、LM Studio 或 vLLM 使用本地模型。支持音频输入的模型可以试听混音。
- **随时调整。** 可以在对话中补充指令、排列后续任务，或让 Cue 编写脚本批量设置重音和音量。脚本不能访问文件或网络。失败的脚本不会改变工程。
- **管理用量。** 查看[套餐和用量](docs/guide.md#plans-limits-and-usage)，按自定义费率估算费用，或[更新应用与客户端](docs/guide.md#updates)。

## 工作室功能

- **编曲与 MIDI。** 使用钢琴卷帘、和弦标记、步进网格和联动片段。把节奏、重音、和声与回声组合成可保存的[音符处理链](docs/guide.md#notes-and-drums)，也可以从录音中提取律动。支持变拍、变速和转调。
- **续写。** 写好几小节，按 **Alt+P** 试听后续乐句，再用 **Tab** 接受喜欢的部分。通过 **Bars → Build a song from this loop** 试听整首编曲。
- **录音。** 支持 24 位录音、节拍器、预备拍、指定区间录音、循环录音和多次录音拼接。忘了按录音键时，可以用 **Shift+R** 保留最近一次 MIDI 键盘演奏。
- **音频编辑。** 在本机完成时间拉伸、音高与共振峰调整、人声修音、降噪、节拍与调性检测、切片和分轨。还可将乐器或鼓的录音转成可编辑音符，并保留原始音频。
- **混音。** 支持 VST® 3 乐器和效果器、总线、每轨八路发送、侧链、均衡、压缩、噪声门、限幅、响度和真峰值测量。可以绘制自动化，也可以用硬件旋钮录制。
- **乐谱与歌词。** 查看五线谱和吉他六线谱，导出 MusicXML。可在本地把英文人声转成带时间的歌词，逐词校准时间，用全屏提词器排练，或导入导出 LRC、SRT。
- **歌曲版本管理。** 从同一个工程创建分支，在同一拍比较不同混音，按音轨或音符合并改动。历史记录使用开放的 [Music Version Control](https://github.com/cristonj/mvc) 格式，也可[备份到 Git 或在 GitHub 上评审](docs/guide.md#git-and-github)。
- **导入与导出。** 可导入 Ableton Live、REAPER、LMMS 和 DAWproject 的编曲副本，详见[格式限制](docs/guide.md#formats-and-limits)。可导出最高 96 kHz、32 位浮点 WAV、对齐的分轨、DAWproject 和 MIDI。安装 FFmpeg 后还支持 FLAC、AIFF、MP3、AAC、Opus 和 Vorbis。

![音符处理链中的节奏、循环重音与人性化步骤](site/note-chain.webp)

## 在手机和浏览器上控制电脑

在电脑上打开 **Projects → Connect**，启用 **Host on this computer**，选择 **Pair a device**。只在自己信任的设备上配对，因为配对后可以读取和编辑这个曲库中的所有项目。无需注册账号。

- **安卓与浏览器。** 在网站选择 **Open Browser Remote**，扫描二维码或粘贴一次性配对码。支持的浏览器可以把遥控器添加到主屏幕。远程编辑需要电脑在线，已下载的混音可离线播放。详见[浏览器遥控器](docs/browser-remote.md)。
- **iPhone。** [测试中的 iPhone 应用](docs/guide.md#vibe-on-your-phone)支持播放混音、离线播放列表、锁屏切歌，以及给 Cue 添加带时间标记的备注。录制人声请使用原生应用。

## 界面语言

桌面端、网站、浏览器遥控器和 iPhone 应用会优先使用设备支持的语言。第一批译文覆盖部分界面，支持简体中文和西班牙语。没有译文的地方保留英文。可在桌面端 **Settings → General → Language**、网站语言菜单或手机的配对页和歌曲列表底部切换。歌曲名、歌词和个人预设保持原样。

## 隐私

无需联网即可使用桌面工作室。启用 Cue 后，Vibe 会通过所选客户端把提示词、歌曲结构和最近的对话发送给模型提供方。支持音频的模型还可以试听混音，这项权限可以在设置中关闭。对话保存在电脑上，云同步需要单独开启。请阅读[隐私及服务条款说明](docs/guide.md#privacy-and-provider-terms)。

## 开发与贡献

欢迎提交错误报告、建议和拉取请求。请先阅读[贡献指南](CONTRIBUTING.md)和[开发文档](docs/development.md)。安装 Rust 和相应平台的构建依赖后，在仓库根目录运行以下命令。

```sh
cargo run --release --locked
```

更多文档包括[音乐补全](docs/autocomplete.md)、[歌曲版本管理](docs/versions.md)、[采样库及来源](docs/samples.md)和[本地化路线图](docs/localization.md)。

## 许可证

Vibe 采用 [MIT 许可证](LICENSE)。内置的 [Inter 字体](https://github.com/rsms/inter)采用 [SIL 开放字体许可证](src/skin/inter/LICENSE.txt)。界面使用 [egui](https://github.com/emilk/egui) 和 [Shared Icons](https://github.com/cristonj/shared-icons)。其他依赖的许可信息见[第三方声明](legal/third-party.txt)。

VST 是 Steinberg Media Technologies GmbH 的注册商标。Vibe 是独立项目，与 OpenAI、Google、Anthropic 和 Steinberg 无隶属关系。
