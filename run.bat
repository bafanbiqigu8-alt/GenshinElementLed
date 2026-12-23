@echo off
rem 后台启动原神元素灯效（有托盘图标，无控制台窗口）
cd /d "%~dp0"
if not exist ".venv\Scripts\pythonw.exe" (
  echo [x] 未找到 .venv，请先按 README.md 准备 Python 环境
  pause
  exit /b 1
)
start "" ".venv\Scripts\pythonw.exe" "%~dp0main.py"