# MHGU 自由幻化 v1.4.0-Recomp

## 下载

- [v1.4.0-Recomp 安装包](https://github.com/Akumi-xu/MHGU-Free-Transmog/releases/download/v1.4.0-Recomp/MHGU_Free_Transmog_v1.4.0-Recomp.zip)
- [Release 说明](https://github.com/Akumi-xu/MHGU-Free-Transmog/releases/tag/v1.4.0-Recomp)

Windows Recomp 0.17.5（Forge 1.5.1）及 0.18.1（Forge 2.0.0）已验证。解压安装包，把里面的 `MHGU_Free_Transmog` 文件夹放进 `Windows-MHGURecomp/mods/`，重启游戏。

旧版幻化配置可直接沿用。安装包自带插件和本地导入工具。普通外观无需额外配置。若要开启 181 个 MHXX 外观条目，使用自己的 Switch 日版 MHXX 解包目录，在安装后的 MHGU_Free_Transmog 文件夹执行下列命令，然后重启游戏。

    python import_mhxx_models.py PATH_TO_MHXX_ROMFS

参数是包含 nativeNX 的 romfs 目录。工具需要 Python 3，只复制必要的 84 个模型，并在遇到不同内容的同名文件时停止。源码仓库内的工具位于 tools/，从源码运行时请把已安装的 MHGU_Free_Transmog 文件夹作为第二个参数。

1. 打开道具箱或与村庄加工商对话，选择 **自由幻化**。箱子的原版选项有九行时，向右翻到第二页。
2. 直接选择猎人的武器或防具部位，或者进入 **随从猫**，选中已雇用的猫，再选择武器、头部或身体。上下选外观，左右翻页。随从在场时可以预览，未出场的随从会在出现时显示已确认的外观。
3. 外观列表内按游戏的 **X** 键可以输入名称搜索当前部位，支持部分名称、中英文和全角字母。键盘输入后按回车确认，Esc 返回。按游戏的 **Y** 键恢复完整列表，左右键翻页。
4. 确认即应用并保存。返回会撤销尚未确认的预览。选择 **还原装备外观** 可取消该部位的幻化。

从标题菜单选择「继续游戏」时，已保存角色会显示已确认的武器和五个防具部位的幻化。旧版幻化配置可以直接沿用。在外观列表搜不到名称时，可按 X 修改关键词或按 Y 清除筛选。

可选外观无需拥有对应装备，也无需合成、素材、金钱或研究解锁。猎人武器外观按当前武器种类列出，每种武器可独立保存。猎人防具可混用剑士和枪手外观，列表按当前猎人的体型显示。外观按游戏装备顺序排列。GU 原有 8,638 个具名条目，加载全部 MHXX 模型后为 8,819 个。共用模型的不同装备保留各自的名称，例如女性角色的女王X头饰。幻化设置按模型保存，武器强化名称作为搜索别名。独立染色沿用游戏的装备染色功能。

各随从分别保存幻化，跟随出战成员切换。部分随从连体服装在身体列表里选择，头部会随服装一起改变。

道具箱入口适用于猎人使用的自宅、村庄与集会所道具箱。任务营地的补给箱和交纳箱使用独立的任务界面。道具箱和加工店共用外观设置。

外观配置随当前 Recomp 存档目录保存。猎人设置在目录内的角色间共用，随从设置按每只猫的游戏身份区分。幻化作用于本机的猎人和出战随从模型。手动操作猎喵时，游戏显示该猎喵实际装备的外观。卸载时移走 MOD 文件夹，游戏将显示原装备外观。要清除幻化配置，可移走 `save_0` 下的 `free_transmog.a/b`（猎人）和 `palico_transmog.a/b`（随从猫）。

开发使用了 OpenAI Codex，运行依赖 MHGU Recomp 和 Forge。联机和移动平台尚未实测。\n\n## 构建

安装 Rustup、ARM GNU Toolchain（确保 arm-none-eabi-gcc 在 PATH）和 cargo-forge。Rust 工具链、目标配置与依赖版本见仓库内的配置。使用 ASCII 路径检出并在仓库根目录运行：

```powershell
cargo forge build --release
```

生成的 free_transmog.nro 放入 MHGU_Free_Transmog/romfs/nativeNX/plugins/。外观索引已包含在源码内。tools/build_catalog.py 用于从 gumod 工作区的本地 GU 1.4.0 图鉴重建索引。
