# Phase 2A · CachyOS / Plasma Wayland 实机清单

**未实测。** 在仓库根目录、同一 Bash 会话、普通桌面用户下执行，使用合成内容。记录实际结果，不以协议存在或编译成功代替验收。目标取自 Mac `311acdc` 的 `docs/CACHYOS_ARCHITECTURE.md`。

当前原型只画不透明 Frost/Solid，没有 KWin 适配器；「合成回放」只有 3.8 秒且按事件重绘。现在能做环境、输入、读屏与静止基线。未接真模糊时，真模糊和能力丢失后的降级都记 **阻塞**；没有连续 60 秒动态负载时不能判定动态预算达标。

## 1. 环境和启动

```bash
test "$XDG_SESSION_TYPE" = wayland && test -n "$WAYLAND_DISPLAY" || exit 1
git rev-parse HEAD; uname -r; echo "$XDG_CURRENT_DESKTOP"
pacman -Q kwin plasma-workspace mesa wayland-utils fcitx5 fcitx5-chinese-addons at-spi2-core sysstat psmisc mangohud
command -v cargo python ffplay gdbus accerciser orca pidstat pstree
lspci -nn | grep -Ei 'VGA|3D|Display'; kscreen-doctor -o
wayland-info | grep -E 'ext_background_effect_manager_v1|org_kde_kwin_blur_manager|text_input|presentation'
fcitx5-remote -n; fc-match 'sans:lang=zh-cn'
gdbus call --session --dest org.a11y.Bus --object-path /org/a11y/bus --method org.a11y.Bus.GetAddress
export CARGO_TARGET_DIR="$PWD/target"
cargo build --release --locked -p reachy-console || exit 1
bin="$CARGO_TARGET_DIR/release/reachy-console"; out=$(mktemp -d) || exit 1; echo "$out"
kwin=$(pgrep -u "$UID" -xo kwin_wayland) || exit 1
env -u DISPLAY "$bin" & app=$!
```

- [ ] 留存 Git、内核、GPU/驱动、KWin、刷新率、缩放和终端 `wgpu backend`；确认非 XWayland。基准 1080p/60 Hz、100%、1120×760 初始窗。单独计冷启动到首个可操作窗口 **≤1.5 s**（不含编译，不拿进程退出时间代替）。

## 2. 显示、输入、读屏

```bash
# 用 ffplay 生成移动棋盘，置于原型后方；结束按 q。不要使用桌面录制。
ffplay -loglevel error -an -f lavfi "nullsrc=s=1280x900:r=30,geq=lum='235-219*mod(floor((X+N)/12)+floor(Y/12),2)':cb=128:cr=128" &
```

- [ ] **真模糊**：KWin 桌面特效打开 Blur。优先 `ext_background_effect_manager_v1` 且提供 blur 能力，否则查 KDE 旧协议。确认同一 `wl_surface` 设置区域，棋盘运动可见但纹理变糊，前景/字幕锐利。拖动、缩放 100/125/150%、跨屏、最小化恢复、全屏往返无错位，不请求 ScreenCast/截图权限。
- [ ] **降级**：禁用 Blur 或能力消失后立即回退不透明并明确提示不可用；0%/全屏不用真模糊。恢复能力后再验。只有半透明或窗内滤镜不算通过。
- [ ] **Fcitx5**：选择拼音，点「模拟接回」→「文字输入」，键入 `nihao`，检查预编辑、候选定位、翻页、Esc 取消、选词与 Enter 确认。确认不误发、不重复；点「发送文字」只提交一次。试 `你好／繁體／かな／ABC`，缩放后无缺字、裁切或候选错位。
- [ ] **AT-SPI**：开启 Orca，用 Accerciser 查看应用树（`accerciser`）。Tab/Shift+Tab 可往返输入、发送、静音、设置、停止，焦点可见无陷阱；读出名称、角色、选中/禁用状态，空格操作后读出变化。仅总线有响应不算通过。

## 3. 同机对照：CPU、PSS、帧间隔

静止测量前退出棋盘和检查工具。保持进程树稳定，若重启须重取 `app`。以下函数每次采 60 秒，独立记录 App 树和 KWin，结果只写 `$out`：

```bash
app_pids() { pstree -plTc "$app" | grep -oE '\([0-9]+\)' | tr -d '()' | sort -n | paste -sd, -; }
sample() {
  local name=$1 ids meter i pid LC_ALL=C
  local files=()
  ids=$(app_pids)
  test -n "$ids" || return 1
  LC_ALL=C pidstat -u -p "$ids,$kwin" 1 60 > "$out/$name.cpu" & meter=$!
  for pid in ${ids//,/ }; do files+=("/proc/$pid/smaps_rollup"); done
  for i in {1..12}; do
    [[ $(app_pids) == "$ids" ]] || break
    awk '$1=="Pss:" && $2~/^[0-9]+$/ {k+=$2; n++} END {if(n!=ARGC-1) exit 1; print k/1024}' "${files[@]}" || break
    sleep 5
  done > "$out/$name.pss"
  wait "$meter" && [[ $(app_pids) == "$ids" && $(wc -l < "$out/$name.pss") -eq 12 ]] || return 1
  awk -v ids="$ids" -v k="$kwin" '
    BEGIN {n=split(ids,p,",")}
    $1=="Average:" && $3=="PID" {for(i=4;i<=NF;i++) if($i=="%CPU") c=i}
    $1=="Average:" && c && $c~/^[0-9.]+$/ {cpu[$3]=$c}
    END {if(!(k in cpu)) exit 1
      for(i=1;i<=n;i++) {if(!(p[i] in cpu)) exit 1; sum+=cpu[p[i]]}
      printf "App %.2f%%, KWin %.2f%%, total %.2f%%\n",sum,cpu[k],sum+cpu[k]
    }' "$out/$name.cpu" || return 1
  echo "App peak PSS (MiB): $(sort -nr "$out/$name.pss" | head -1)"
}
sample idle || echo '采样不完整，请检查进程树、权限和 pidstat 输出后重测'
```

- [ ] **静止**：60 s `Average: %CPU` 按单核 100% 求和，App 全树 **≤2%**，PSS 采样峰值 **≤120 MiB**。隐藏后不持续逐帧重绘。子进程变化或采集失败需重测，不能漏算。
- [ ] **动态**：同一动态背景和连续 60 秒语音、节拍、字幕负载，仅切换真模糊，分别运行 `sample off`、`sample on`，舞台保持可见。App 全树平均 **≤15%**；`(App + KWin)on − (App + KWin)off ≤5 个百分点`。另记 GPU busy、10 分钟浸泡趋势和最小化后的 `sample hidden`。CPU/PSS 正式数据不用性能叠层。

**帧间隔单独测**：退出原型，Vulkan 后端用 MangoHud 逐帧记录，10 s 内开始持续动态回放，记录结束后关闭窗口。off/on 各重复下面一组，不能用静止间隔、平均 FPS 或汇总 CSV 代替逐帧数据。

```bash
frames=$(mktemp -d "$out/frames.XXXXXX")
env -u DISPLAY MANGOHUD=1 MANGOHUD_CONFIG="no_display,permit_upload=0,log_interval=0,autostart_log=10,log_duration=60,output_folder=$frames" "$bin"
python - "$frames" <<'PY'
import csv, math, pathlib, sys
paths = [p for p in pathlib.Path(sys.argv[1]).glob('*.csv') if 'summary' not in p.name]
if len(paths) != 1: sys.exit('缺少唯一逐帧 CSV')
with paths[0].open() as f:
    rows = csv.reader(f)
    header = next((h for h in rows if 'frametime' in h), None)
    if not header: sys.exit('找不到 frametime 列')
    column = header.index('frametime')
    t = sorted(float(r[column]) for r in rows if r)
if not all(math.isfinite(x) and x > 0 for x in t) or not 59000 <= sum(t) <= 61000:
    sys.exit('检查采样时长、逐帧模式与毫秒单位')
p95 = t[math.ceil(.95*len(t))-1]; slow = sum(x > 33 for x in t)/len(t)
print(len(t), 'frames; P95 ms:', p95, '>33 ms:', format(slow,'.2%'))
sys.exit(0 if p95 <= 18 and slow < .01 else 1)
PY
```

- [ ] **帧预算**：P95 **≤18 ms**、超过 33 ms 的帧 **<1%**；记录样本数。非 Vulkan 或日志缺失时用等价逐帧探针，缺证据不放行。
- [ ] 结果按「版本 / 场景 / 测值 / 通过、失败或阻塞 / 复现步骤」回填，仅分享脱敏统计。任一硬条件未过则先修适配或做针对性替代栈对照。
