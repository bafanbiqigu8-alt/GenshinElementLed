@echo off
rem 控制台模式启动（看日志，Ctrl+C 退出）
cd /d "%~dp0"
".venv\Scripts\python.exe" "%~dp0main.py" --console
pause