"""Dota 6.84 SkinChanger — нативный интерфейс на tkinter поверх Rust-ядра dota_core.

Тёмный графит, латунь и киноварь, Georgia как дисплейный шрифт, моно для чисел и слотов.
"""
import os
import queue
import subprocess
import sys
import tempfile
import threading
import tkinter as tk
from tkinter import filedialog

from PIL import Image, ImageTk

import binding

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PREVIEW_EXE = os.path.join(ROOT, "target", "release", "preview.exe")

if getattr(sys, "frozen", False):
    CFG_FILE = os.path.join(os.path.dirname(sys.executable), "dota_path.txt")
else:
    CFG_FILE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "dota_path.txt")

DEFAULT_DOTA_DIR = r"D:\Dota 6.84\dota"


# Тема и язык из settings.json.
import settings as _settings

_CFG = _settings.load()
_t = _settings.make_t(_CFG["lang"])
_TH = _settings.theme(_CFG["theme"])
CANVAS = _TH["CANVAS"]
SURFACE = _TH["SURFACE"]
RAISED = _TH["RAISED"]
INTERACTIVE = _TH["INTERACTIVE"]
HOVER = _TH["HOVER"]
HAIRLINE = _TH["HAIRLINE"]
TEXT = _TH["TEXT"]
STRONG = _TH["STRONG"]
MUTED = _TH["MUTED"]
DIM = _TH["DIM"]
FAINT = _TH["FAINT"]
GOLD = _TH["GOLD"]
GOLD_HOVER = _TH["GOLD_HOVER"]
RED = _TH["RED"]
RED_SOFT = _TH["RED_SOFT"]
GREEN = _TH["GREEN"]
ON_ACCENT = _TH["ON_ACCENT"]

# 3D-сцена всегда тёмная; фон совпадает с краем рендера, чтобы превью не имело рамки.
PREVIEW_BG = "#0c0d0f"
PREVIEW_TEXT = "#8a867d"

ROW_H = 36
PAD = 16

F_DISPLAY = ("Georgia", 20)
F_TITLE = ("Georgia", 13)
F_UI = ("Segoe UI", 10)
F_UI_BIG = ("Segoe UI", 11)
F_MONO = ("Consolas", 9)
F_SMALL = ("Segoe UI", 9)


def _strip_slot(label):
    """Слот уже выведен в моно-колонку справа, из заголовка его убираем."""
    head = label.split(" [")[0]
    return head.strip() or label


def plural_files(n):
    if _CFG["lang"] == "en":
        return "file" if n == 1 else "files"
    if n % 10 == 1 and n % 100 != 11:
        return "файл"
    if 2 <= n % 10 <= 4 and not 12 <= n % 100 <= 14:
        return "файла"
    return "файлов"


class Button(tk.Label):
    """Плоская кнопка: primary — латунь, ghost — нейтральная, danger — киноварь."""

    def __init__(self, parent, text, kind="ghost", command=None, fill=None, compact=False):
        base = parent.cget("bg")
        palette = {
            "primary": (GOLD, ON_ACCENT, GOLD_HOVER),
            "ghost": (base, TEXT, INTERACTIVE),
            "danger": (base, RED, INTERACTIVE),
        }
        bg, fg, hover_bg = palette[kind]
        super().__init__(
            parent, text=text, bg=bg, fg=fg, cursor="hand2",
            font=F_UI_BIG if kind == "primary" else F_UI,
            anchor="center", padx=12 if compact else 16, pady=5 if compact else 8,
            highlightthickness=0 if kind == "primary" else 1,
            highlightbackground=HAIRLINE, bd=0,
        )
        self._bg, self._fg, self._hover_bg, self._kind = bg, fg, hover_bg, kind
        self._command = command
        self._enabled = True
        self.bind("<Button-1>", self._click)
        self.bind("<Enter>", self._enter)
        self.bind("<Leave>", self._leave)
        if fill:
            self.pack(fill=fill)

    def _click(self, _event):
        if self._enabled and self._command:
            self._command()

    def _enter(self, _event):
        if self._enabled:
            self.configure(bg=self._hover_bg)

    def _leave(self, _event):
        if self._enabled:
            self.configure(bg=self._bg)

    def set_enabled(self, enabled):
        self._enabled = enabled
        self.configure(
            fg=self._fg if enabled else FAINT,
            bg=self._bg,
            cursor="hand2" if enabled else "arrow",
        )


class RowList(tk.Frame):
    """Список строк собственной отрисовки: наведение, выбор, золотая линия слева."""

    def __init__(self, parent, on_pick=None, empty_text="", bg=CANVAS):
        super().__init__(parent, bg=bg)
        self.bg = bg
        self.on_pick = on_pick
        self.empty_text = empty_text
        self.items = []
        self.rows = []
        self.selected = -1

        self.canvas = tk.Canvas(self, bg=bg, highlightthickness=0, bd=0)
        self.inner = tk.Frame(self.canvas, bg=bg)
        self._win = self.canvas.create_window(0, 0, window=self.inner, anchor="nw")
        self.canvas.pack(side="left", fill="both", expand=True)

        self._empty = None
        self.canvas.bind("<Configure>", lambda e: self.canvas.itemconfigure(self._win, width=e.width))
        self.inner.bind("<Configure>", lambda e: self.canvas.configure(scrollregion=self.canvas.bbox("all")))
        for widget in (self.canvas, self.inner):
            widget.bind("<MouseWheel>", self._wheel)

    def _wheel(self, event):
        first, last = self.canvas.yview()
        step = -0.07 if event.delta > 0 else 0.07
        self.canvas.yview_moveto(max(0.0, min(1.0, first + step)))

    def _set_empty(self, text):
        if text:
            self._empty = tk.Label(self.inner, text=text, bg=self.bg, fg=DIM, font=F_UI, anchor="w")
            self._empty.pack(fill="x", padx=PAD, pady=12)
        elif self._empty is not None:
            self._empty.destroy()
            self._empty = None

    def set_items(self, items):
        for row in self.rows:
            row["frame"].destroy()
        self.rows = []
        self.items = list(items)
        self.selected = -1
        self.canvas.yview_moveto(0)
        self._set_empty(self.empty_text if not self.items else "")
        for index, item in enumerate(self.items):
            self.rows.append(self._make_row(index, item))

    def _make_row(self, index, item):
        frame = tk.Frame(self.inner, bg=self.bg, height=ROW_H)
        frame.pack(fill="x")
        frame.pack_propagate(False)

        bar = tk.Frame(frame, bg=self.bg, width=2)
        bar.pack(side="left", fill="y")

        tag = item.get("tag")
        tag_label = None
        if tag:
            tag_label = tk.Label(frame, text=tag, bg=self.bg, fg=DIM, font=F_MONO, width=4, anchor="w")
            tag_label.pack(side="left", padx=(PAD - 2, 0))

        meta_label = None
        if item.get("meta"):
            meta_label = tk.Label(frame, text=item["meta"], bg=self.bg, fg=FAINT, font=F_MONO, anchor="e")
            meta_label.pack(side="right", padx=(8, PAD))

        title_label = tk.Label(
            frame, text=item["title"], bg=self.bg, fg=TEXT, font=F_UI, anchor="w",
        )
        title_label.pack(side="left", fill="x", expand=True, padx=(8 if tag else 0, 8))

        parts = [frame, bar, title_label]
        if tag_label:
            parts.append(tag_label)
        if meta_label:
            parts.append(meta_label)

        for widget in parts:
            widget.bind("<Button-1>", lambda e, i=index: self.pick(i))
            widget.bind("<Enter>", lambda e: self._paint_row(index, hover=True))
            widget.bind("<Leave>", lambda e: self._paint_row(index, hover=False))
            widget.bind("<MouseWheel>", self._wheel)

        return {"frame": frame, "bar": bar, "title": title_label, "tag": tag_label, "meta": meta_label}

    def _paint_row(self, index, hover=False):
        row = self.rows[index]
        active = index == self.selected
        bg = RAISED if active else (HOVER if hover else self.bg)
        fg = STRONG if active else TEXT
        row["frame"].configure(bg=bg)
        row["title"].configure(bg=bg, fg=fg)
        row["bar"].configure(bg=GOLD if active else self.bg)
        if row["tag"] is not None:
            row["tag"].configure(bg=bg, fg=GOLD if active else DIM)
        if row["meta"] is not None:
            row["meta"].configure(bg=bg, fg=DIM if active else FAINT)

    def paint_all(self):
        for index in range(len(self.rows)):
            self._paint_row(index)

    def pick(self, index, notify=True):
        if not (0 <= index < len(self.items)):
            return
        self.selected = index
        self.paint_all()
        if notify and self.on_pick:
            self.on_pick(self.items[index], index)

    def current(self):
        if 0 <= self.selected < len(self.items):
            return self.items[self.selected]
        return None

    def move(self, delta):
        if not self.items:
            return
        index = max(0, min(len(self.items) - 1, self.selected + delta))
        self.pick(index)
        self.canvas.yview_moveto(max(0.0, min(1.0, index / max(1, len(self.items)))))


class SearchField(tk.Frame):
    """Поиск с плейсхолдером и моно-счётчиком найденного."""

    def __init__(self, parent, placeholder, on_change=None, width=None):
        super().__init__(parent, bg=SURFACE, highlightbackground=HAIRLINE, highlightcolor=GOLD, highlightthickness=1)
        self.placeholder = placeholder
        self.on_change = on_change
        self._showing = True
        self.var = tk.StringVar(value=placeholder)
        self.entry = tk.Entry(
            self, textvariable=self.var, bg=SURFACE, fg=FAINT, insertbackground=GOLD,
            relief="flat", bd=0, font=F_UI, highlightthickness=0,
        )
        self.entry.pack(side="left", fill="x", expand=True, padx=(12, 8), ipady=6)
        self.count = tk.Label(self, text="", bg=SURFACE, fg=FAINT, font=F_MONO)
        self.count.pack(side="right", padx=(0, 12))
        self.entry.bind("<FocusIn>", self._focus_in)
        self.entry.bind("<FocusOut>", self._focus_out)
        self.entry.bind("<KeyRelease>", self._changed)

    def _focus_in(self, _event):
        if self._showing:
            self._showing = False
            self.var.set("")
            self.entry.configure(fg=TEXT)

    def _focus_out(self, _event):
        if not self.var.get().strip():
            self._showing = True
            self.var.set(self.placeholder)
            self.entry.configure(fg=FAINT)

    def get(self):
        if self._showing:
            return ""
        return self.var.get().strip()

    def _changed(self, event):
        if self._showing:
            return
        if event.keysym in ("Shift_L", "Control_L", "Alt_L", "Return", "Escape", "Tab"):
            return
        if self.on_change:
            self.on_change()

    def set_count(self, text):
        self.count.configure(text=text)


class StatusDot(tk.Canvas):
    def __init__(self, parent, color):
        super().__init__(parent, width=8, height=8, bg=parent["bg"], highlightthickness=0, bd=0)
        self.set(color)

    def set(self, color):
        self.delete("all")
        self.create_oval(1, 1, 7, 7, fill=color, outline="")


class Modal(tk.Toplevel):
    """Тёмный диалог вместо messagebox; возвращает значение выбранного действия."""

    def __init__(self, root, title, lines, actions):
        super().__init__(root)
        self.result = None
        self.overrideredirect(True)
        self.configure(bg=RAISED, highlightbackground=HAIRLINE, highlightthickness=1)

        tk.Label(self, text=title, bg=RAISED, fg=STRONG, font=F_TITLE, anchor="w").pack(
            fill="x", padx=20, pady=(18, 8)
        )
        for line in lines:
            tk.Label(self, text=line, bg=RAISED, fg=MUTED, font=F_UI, anchor="w", justify="left").pack(
                fill="x", padx=20
            )

        row = tk.Frame(self, bg=RAISED)
        row.pack(anchor="e", padx=20, pady=(18, 18))
        for label, kind, value in reversed(actions):
            Button(row, label, kind=kind, command=lambda v=value: self._done(v)).pack(side="left", padx=(8, 0))

        self.update_idletasks()
        width = max(self.winfo_reqwidth(), 400)
        x = root.winfo_rootx() + (root.winfo_width() - width) // 2
        y = root.winfo_rooty() + max(0, (root.winfo_height() - self.winfo_reqheight()) // 2)
        self.geometry(f"{width}x{self.winfo_reqheight()}+{x}+{y}")
        self.grab_set()
        self.bind("<Escape>", lambda e: self._done(None))

    def _done(self, value):
        self.result = value
        self.destroy()

    def ask(self):
        self.root.wait_window(self)
        return self.result


