"""Dota 6.84 SkinChanger — точка входа: PID-файл и запуск tkinter-приложения."""
import os
import sys
import tkinter as tk

from app import DotaSkinChangerApp

PID_FILE = os.path.join(os.path.dirname(os.path.abspath(__file__)), ".ui.pid")


def _write_pid():
    try:
        with open(PID_FILE, "w", encoding="utf-8") as f:
            f.write(str(os.getpid()))
    except OSError:
        pass


def _clear_pid():
    try:
        if not os.path.exists(PID_FILE):
            return
        with open(PID_FILE, "r", encoding="utf-8") as f:
            if f.read().strip() == str(os.getpid()):
                os.remove(PID_FILE)
    except OSError:
        pass


if __name__ == "__main__":
    _write_pid()
    root = tk.Tk()
    DotaSkinChangerApp(root)
    try:
        root.mainloop()
    finally:
        _clear_pid()
