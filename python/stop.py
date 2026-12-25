"""Безопасная остановка UI SkinChanger.

Убивает ТОЛЬКО процесс, записанный в .ui.pid, и только если это действительно
наш UI (сверяем командную строку). Никогда не убивает все python-процессы —
именно поэтому раннее «stop process» задевало и скрипт агента.

Запуск:  python python/stop.py   (или stop.bat из корня проекта)
"""
import os
import subprocess

HERE = os.path.dirname(os.path.abspath(__file__))
PID_FILE = os.path.join(HERE, ".ui.pid")
# Маркер нашего UI в командной строке.
MARKER = "ui.py"


def read_pid():
    if not os.path.exists(PID_FILE):
        return None
    try:
        with open(PID_FILE, "r", encoding="utf-8") as f:
            return int(f.read().strip())
    except (ValueError, OSError):
        return None


def remove_pid():
    try:
        if os.path.exists(PID_FILE):
            os.remove(PID_FILE)
    except OSError:
        pass


def process_cmdline(pid):
    """Командная строка процесса или None. PowerShell надёжнее wmic на новых Windows."""
    try:
        out = subprocess.run(
            ["powershell", "-NoProfile", "-Command",
             f"(Get-CimInstance Win32_Process -Filter 'ProcessId = {pid}').CommandLine"],
            capture_output=True, text=True, timeout=10,
        )
        line = (out.stdout or "").strip()
        return line if line else None
    except (OSError, subprocess.SubprocessError):
        return None


def is_our_ui(pid):
    """True только если PID жив и в его командной строке есть наш ui.py."""
    cmd = process_cmdline(pid)
    if not cmd:
        return False
    return MARKER.lower() in cmd.lower()


def kill(pid):
    subprocess.run(["taskkill", "/PID", str(pid), "/F"], capture_output=True)


def main():
    pid = read_pid()
    if pid is None:
        print("UI не запущен (нет .ui.pid) — ничего не трогаю.")
        return 0
    if not is_our_ui(pid):
        # PID пустой или занят чужим процессом — чистим труп файла, ничего не убиваем.
        remove_pid()
        print(f"PID {pid} не принадлежит нашему UI — не трогаю (защита от смены PID).")
        return 1
    kill(pid)
    remove_pid()
    print(f"UI (PID {pid}) остановлен.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())