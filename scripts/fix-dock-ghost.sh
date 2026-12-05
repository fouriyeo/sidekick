#!/usr/bin/env bash
# 清掉 Dock「最近使用」区里的幽灵条目：宽 0、只剩底下那个运行小圆点、图标全无。
# 成因与判据见 docs/engineering/pitfalls.md §25；根治靠 Info.plist 的 LSUIElement。
# 只重启 Dock 进程：Sidekick 等服务、窗口、菜单栏图标都不受影响。
# 需要辅助功能权限（系统设置 → 隐私与安全性 → 辅助功能）才能读 Dock 的条目列表；
# 没权限也能跑，只是打印现状那一步会失败，killall Dock 照旧生效。
# 用法：scripts/fix-dock-ghost.sh [--dry-run]
set -euo pipefail

dry=0
if [ "${1:-}" = "--dry-run" ]; then dry=1; fi

dump_items() {
  osascript <<'AS' 2>/dev/null || echo "（读不到 Dock 条目：先给终端辅助功能权限）"
tell application "System Events"
  tell process "Dock"
    set out to ""
    set n to count of UI elements of UI element 1
    repeat with i from 1 to n
      try
        set e to UI element i of UI element 1
        set nm to ""
        try
          set nm to (value of attribute "AXTitle" of e) as string
        end try
        set sz to ""
        try
          set sz to (size of e) as string
        end try
        set out to out & i & ". [" & nm & "] size=" & sz & linefeed
      end try
    end repeat
    return out
  end tell
end tell
AS
}

echo "== Dock 条目（size 前两位是宽/高，0 宽就是幽灵条目）=="
dump_items

if [ "$dry" = "1" ]; then
  echo "== --dry-run：不重启 Dock =="
  exit 0
fi

echo "== 重启 Dock =="
killall Dock
sleep 3
echo "== 重启后 =="
dump_items
